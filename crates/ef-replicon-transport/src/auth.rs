//! Server-authoritative handshake token validation and seat binding table.

use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasher, Hasher};

use bevy::prelude::*;
use bevy_replicon::shared::backend::connected_client::NetworkId;
use ef_commander_tcp_net::fnv1a_64;
use serde::{Deserialize, Serialize};

use crate::error::AuthError;

/// Maximum permitted length in bytes for an auth or reconnect token.
pub const MAX_TOKEN_BYTES: usize = 128;

/// Maximum permitted length in bytes for a sanitized handshake client label.
pub const MAX_CLIENT_LABEL_BYTES: usize = 128;

/// Sanitizes an untrusted handshake `client_label`: strips ASCII control,
/// soft-hyphen, invisible formatting, zero-width, BOM, and BiDi override/isolate
/// characters, trims whitespace, and truncates cleanly at a UTF-8 char boundary
/// within [`MAX_CLIENT_LABEL_BYTES`].
#[must_use]
pub fn sanitize_client_label(raw: &str) -> String {
    let filtered = ef_core::spoiler_norm::strip_control_and_invisible(raw);
    let trimmed = filtered.trim();
    if trimmed.len() <= MAX_CLIENT_LABEL_BYTES {
        return trimmed.to_owned();
    }
    let mut out = String::new();
    for ch in trimmed.chars() {
        if out.len().saturating_add(ch.len_utf8()) > MAX_CLIENT_LABEL_BYTES {
            break;
        }
        out.push(ch);
    }
    out
}

/// Validated non-empty session token (used for both handshake auth and reconnect tokens).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SessionToken(String);

impl SessionToken {
    /// Parses and validates a raw token string.
    pub fn parse(raw: &str) -> Result<Self, AuthError> {
        if raw.is_empty() {
            return Err(AuthError::InvalidTokenFormat {
                reason: "token must not be empty".to_owned(),
            });
        }
        if raw.len() > MAX_TOKEN_BYTES {
            return Err(AuthError::InvalidTokenFormat {
                reason: format!("token length {} exceeds max {MAX_TOKEN_BYTES}", raw.len()),
            });
        }
        if raw.bytes().any(|b| b <= 0x20 || b >= 0x7f) {
            return Err(AuthError::InvalidTokenFormat {
                reason: "token must contain only printable non-whitespace ASCII bytes".to_owned(),
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// Returns the validated token string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Constant-time comparison against another token.
    #[must_use]
    pub fn ct_eq(&self, other: &Self) -> bool {
        ct_eq_bytes(self.0.as_bytes(), other.0.as_bytes())
    }
}

fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Server policy governing which initial handshake tokens are accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AuthPolicy {
    /// Accept any well-formed unique token not currently bound to another seat.
    #[default]
    OpenUnique,
    /// Accept only tokens explicitly present in the configured allowlist.
    PreShared(BTreeSet<String>),
}

impl AuthPolicy {
    /// Constructs a [`Self::PreShared`] allowlist from an iterator of token strings.
    pub fn pre_shared<I, S>(tokens: I) -> Result<Self, AuthError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut set = BTreeSet::new();
        for raw in tokens {
            let token = SessionToken::parse(raw.as_ref())?;
            let _inserted = set.insert(token.into_inner());
        }
        Ok(Self::PreShared(set))
    }

    fn allows(&self, candidate: &SessionToken) -> bool {
        match self {
            Self::OpenUnique => true,
            Self::PreShared(allowed) => {
                let mut matched = false;
                for entry in allowed {
                    if ct_eq_bytes(entry.as_bytes(), candidate.as_str().as_bytes()) {
                        matched = true;
                    }
                }
                matched
            }
        }
    }
}

impl SessionToken {
    /// Consumes the newtype and returns the inner validated string.
    #[must_use]
    pub fn into_inner(self) -> String {
        self.0
    }
}

/// Server-authoritative binding between a seat, persistent `NetworkId`, auth token, and ECS entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatBinding {
    /// Assigned pod seat index (`0..max_seats`).
    pub seat: u8,
    /// Persistent `bevy_replicon` identifier preserved across reconnects.
    pub network_id: NetworkId,
    /// Live ECS entity carrying `ConnectedClient`, or `None` while disconnected.
    pub client_entity: Option<Entity>,
    /// Original handshake auth token bound to this seat.
    pub token: SessionToken,
    /// Secret reconnect token used to reclaim this seat after disconnect.
    pub reconnect_token: SessionToken,
    /// Human-readable client label submitted during handshake.
    pub label: String,
    /// Connection lifecycle flag (`true` iff `client_entity` is currently active).
    pub connected: bool,
}

/// Bevy resource enforcing server-authoritative token -> `ClientId` / `SeatBinding` invariants.
#[derive(Resource, Debug, Clone)]
pub struct AuthTable {
    max_seats: u8,
    policy: AuthPolicy,
    seats: Vec<Option<SeatBinding>>,
    token_to_seat: BTreeMap<String, u8>,
    reconnect_to_seat: BTreeMap<String, u8>,
    entity_to_seat: HashMap<Entity, u8>,
    network_id_to_seat: HashMap<NetworkId, u8>,
    next_network_id: u64,
    token_counter: u64,
    entropy_seed: u64,
}

impl AuthTable {
    /// Creates a new [`AuthTable`] with `max_seats` slots and the given [`AuthPolicy`].
    #[must_use]
    pub fn new(max_seats: u8, policy: AuthPolicy) -> Self {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u8(max_seats);
        let entropy_seed = hasher.finish();
        Self {
            max_seats,
            policy,
            seats: vec![None; usize::from(max_seats)],
            token_to_seat: BTreeMap::new(),
            reconnect_to_seat: BTreeMap::new(),
            entity_to_seat: HashMap::new(),
            network_id_to_seat: HashMap::new(),
            next_network_id: 1,
            token_counter: 1,
            entropy_seed,
        }
    }

    /// Returns the configured seat ceiling.
    #[must_use]
    pub const fn max_seats(&self) -> u8 {
        self.max_seats
    }

    /// Returns the number of currently active authenticated entities.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.entity_to_seat.len()
    }

    /// Looks up the active seat binding for an ECS client entity.
    #[must_use]
    pub fn binding_by_entity(&self, entity: Entity) -> Option<&SeatBinding> {
        let &seat = self.entity_to_seat.get(&entity)?;
        self.seats.get(usize::from(seat))?.as_ref()
    }

    /// Looks up a seat binding by seat index (`0..max_seats`).
    #[must_use]
    pub fn binding_by_seat(&self, seat: u8) -> Option<&SeatBinding> {
        self.seats.get(usize::from(seat))?.as_ref()
    }

    /// Looks up a seat binding by persistent `NetworkId`.
    #[must_use]
    pub fn binding_by_network_id(&self, network_id: NetworkId) -> Option<&SeatBinding> {
        let &seat = self.network_id_to_seat.get(&network_id)?;
        self.seats.get(usize::from(seat))?.as_ref()
    }

    /// Validates an initial handshake token and binds `client_entity` to a seat.
    pub fn bind_client(
        &mut self,
        raw_token: &str,
        requested_seat: Option<u8>,
        label: String,
        client_entity: Entity,
    ) -> Result<SeatBinding, AuthError> {
        let token = SessionToken::parse(raw_token)?;
        if !self.policy.allows(&token) {
            return Err(AuthError::UnknownToken);
        }
        if let Some(&existing_seat) = self.token_to_seat.get(token.as_str()) {
            return Err(AuthError::DuplicateActiveToken {
                seat: existing_seat,
            });
        }

        let seat = self.allocate_seat(requested_seat)?;
        let network_id = NetworkId::new(self.next_network_id);
        self.next_network_id = self.next_network_id.saturating_add(1);

        let reconnect_token = self.mint_reconnect_token(seat, network_id);
        let safe_label = sanitize_client_label(&label);
        let binding = SeatBinding {
            seat,
            network_id,
            client_entity: Some(client_entity),
            token: token.clone(),
            reconnect_token: reconnect_token.clone(),
            label: safe_label,
            connected: true,
        };

        self.seats[usize::from(seat)] = Some(binding.clone());
        let _old_tok = self.token_to_seat.insert(token.into_inner(), seat);
        let _old_rec = self
            .reconnect_to_seat
            .insert(reconnect_token.into_inner(), seat);
        let _old_ent = self.entity_to_seat.insert(client_entity, seat);
        let _old_net = self.network_id_to_seat.insert(network_id, seat);
        Ok(binding)
    }

    /// Reclaims a previously disconnected seat using its secret reconnect token.
    pub fn reconnect_client(
        &mut self,
        raw_reconnect_token: &str,
        new_entity: Entity,
    ) -> Result<SeatBinding, AuthError> {
        let token = SessionToken::parse(raw_reconnect_token)?;
        let seat = self.lookup_reconnect_seat(&token)?;

        let binding = self.seats[usize::from(seat)]
            .as_mut()
            .ok_or(AuthError::UnknownReconnectToken)?;
        if binding.connected {
            return Err(AuthError::SeatStillConnected { seat });
        }
        if !binding.reconnect_token.ct_eq(&token) {
            return Err(AuthError::UnknownReconnectToken);
        }

        if let Some(old_entity) = binding.client_entity.replace(new_entity) {
            let _removed = self.entity_to_seat.remove(&old_entity);
        }
        binding.connected = true;
        let _old = self.entity_to_seat.insert(new_entity, seat);
        Ok(binding.clone())
    }

    /// Marks the seat bound to `entity` as disconnected while preserving its reconnect token.
    pub fn disconnect_entity(&mut self, entity: Entity) -> Option<SeatBinding> {
        let seat = self.entity_to_seat.remove(&entity)?;
        let binding = self.seats.get_mut(usize::from(seat))?.as_mut()?;
        if binding.client_entity == Some(entity) {
            binding.client_entity = None;
            binding.connected = false;
        }
        Some(binding.clone())
    }

    /// Fully purges a seat binding and invalidates its auth and reconnect tokens.
    pub fn revoke_seat(&mut self, seat: u8) -> Option<SeatBinding> {
        let slot = self.seats.get_mut(usize::from(seat))?;
        let binding = slot.take()?;
        let _tok = self.token_to_seat.remove(binding.token.as_str());
        let _rec = self
            .reconnect_to_seat
            .remove(binding.reconnect_token.as_str());
        let _net = self.network_id_to_seat.remove(&binding.network_id);
        if let Some(entity) = binding.client_entity {
            let _ent = self.entity_to_seat.remove(&entity);
        }
        Some(binding)
    }

    /// Verifies that `claimed_seat` matches the server-authoritative binding for `entity`.
    #[must_use]
    pub fn verify_sender_seat(&self, entity: Entity, claimed_seat: u8) -> Option<u8> {
        let &bound_seat = self.entity_to_seat.get(&entity)?;
        if bound_seat == claimed_seat {
            Some(bound_seat)
        } else {
            None
        }
    }

    /// Allocates the next available `NetworkId` for spawning a fresh client binding.
    ///
    /// Returns the ID without consuming it; actual consumption happens inside [`Self::bind_client`].
    #[must_use]
    pub const fn peek_next_network_id(&self) -> NetworkId {
        NetworkId::new(self.next_network_id)
    }

    fn allocate_seat(&self, requested: Option<u8>) -> Result<u8, AuthError> {
        if let Some(seat) = requested {
            if seat >= self.max_seats {
                return Err(AuthError::InvalidSeat {
                    seat,
                    max_seats: self.max_seats,
                });
            }
            if self.seats[usize::from(seat)].is_some() {
                return Err(AuthError::SeatOccupied { seat });
            }
            return Ok(seat);
        }
        for (idx, slot) in self.seats.iter().enumerate() {
            if slot.is_none() {
                let seat = u8::try_from(idx).map_err(|_overflow| AuthError::PodFull {
                    max_seats: self.max_seats,
                })?;
                return Ok(seat);
            }
        }
        Err(AuthError::PodFull {
            max_seats: self.max_seats,
        })
    }

    fn lookup_reconnect_seat(&self, candidate: &SessionToken) -> Result<u8, AuthError> {
        let mut matched: Option<u8> = None;
        for (stored, &seat) in &self.reconnect_to_seat {
            if ct_eq_bytes(stored.as_bytes(), candidate.as_str().as_bytes()) {
                matched = Some(seat);
            }
        }
        matched.ok_or(AuthError::UnknownReconnectToken)
    }

    fn mint_reconnect_token(&mut self, seat: u8, network_id: NetworkId) -> SessionToken {
        let counter = self.token_counter;
        self.token_counter = self.token_counter.saturating_add(1);
        let mut material = [0u8; 25];
        material[0..8].copy_from_slice(&self.entropy_seed.to_le_bytes());
        material[8..16].copy_from_slice(&network_id.get().to_le_bytes());
        material[16..24].copy_from_slice(&counter.to_le_bytes());
        material[24] = seat;
        let digest = fnv1a_64(&material);
        let second = fnv1a_64(&digest.to_be_bytes());
        SessionToken(format!("rt_{seat}_{digest:016x}{second:016x}"))
    }
}
