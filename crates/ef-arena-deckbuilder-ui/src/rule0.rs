//! Lobby Admin Rule-0 override editor state, presets, and typed lobby commands.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::format::{FormatId, normalize_card_key};

/// Role determining whether the local client may modify Lobby Admin Rule-0 settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LobbyRole {
    /// Standard pod player (Rule-0 panel is read-only).
    #[default]
    Player,
    /// Lobby host/admin permitted to edit and broadcast Rule-0 overrides.
    Admin,
}

impl LobbyRole {
    /// Returns `true` when the role grants Lobby Admin permissions.
    #[must_use]
    pub const fn is_lobby_admin(self) -> bool {
        matches!(self, Self::Admin)
    }
}

/// Banlist enforcement mode under Rule-0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BanlistPolicy {
    /// Apply the format banlist (minus explicit `unbanned_cards`).
    #[default]
    Enforced,
    /// Ignore the format banlist globally (`disable_banlist = true`).
    Disabled,
}

/// Color identity enforcement mode under Rule-0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorIdentityPolicy {
    /// Reject cards whose identity falls outside the combined commander identity.
    #[default]
    Enforced,
    /// Ignore color identity restrictions (`enforce_color_identity = false`).
    Ignored,
}

/// Hybrid mana color identity interpretation under Rule-0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HybridManaPolicy {
    /// Hybrid symbols count as both colors (standard CR 903.4).
    #[default]
    BothColors,
    /// Hybrid symbols count as either color (`hybrid_counts_as_either_color = true`).
    EitherColor,
}

/// Whether planeswalkers may serve as commanders under Rule-0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaneswalkerCommanderPolicy {
    /// Only planeswalkers with explicit commander eligibility may sit in the command zone.
    #[default]
    Restricted,
    /// Any planeswalker may serve as a commander (`allow_planeswalker_commander = true`).
    Allowed,
}

/// Whether non-legendary creatures may serve as commanders under Rule-0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreatureCommanderPolicy {
    /// Only legendary/eligible creatures may serve as commanders.
    #[default]
    LegendaryOnly,
    /// Any creature card may serve as a commander (`allow_any_creature_commander = true`).
    AnyCreature,
}

/// Command Zone casting tax rule under Rule-0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderTaxPolicy {
    /// Add `+2` generic mana per previous cast from the command zone.
    #[default]
    StandardPlusTwo,
    /// Waive the command zone tax (`free_commander_tax = true`).
    Free,
}

/// Enumerates every boolean Rule-0 toggle exposed by the Lobby Admin panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule0Toggle {
    /// Disable the format's official banlist globally.
    DisableBanlist,
    /// Enforce commander color identity on all cards in the deck.
    EnforceColorIdentity,
    /// Treat hybrid mana symbols as either color for identity checks.
    HybridCountsAsEitherColor,
    /// Allow any planeswalker card to sit in the commander slot.
    AllowPlaneswalkerCommander,
    /// Allow any creature card (even non-legendary) to sit in the commander slot.
    AllowAnyCreatureCommander,
    /// Waive the `+2` command zone tax on recasts.
    FreeCommanderTax,
}

impl Rule0Toggle {
    /// Canonical snake_case toggle key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DisableBanlist => "disable_banlist",
            Self::EnforceColorIdentity => "enforce_color_identity",
            Self::HybridCountsAsEitherColor => "hybrid_counts_as_either_color",
            Self::AllowPlaneswalkerCommander => "allow_planeswalker_commander",
            Self::AllowAnyCreatureCommander => "allow_any_creature_commander",
            Self::FreeCommanderTax => "free_commander_tax",
        }
    }
}

/// One-click Rule-0 preset buttons available to Lobby Admins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule0Preset {
    /// Standard 100-card singleton Commander with 40 life and strict color identity.
    StandardCommander,
    /// Commander with the banlist completely disabled.
    NoBanlistChaos,
    /// Commander with color identity completely disabled.
    NoColorIdentityChaos,
    /// 50-card singleton Tiny Leaders with MV cap 3 and 25 starting life.
    TinyLeaders,
    /// Reset all Rule-0 knobs back to the currently selected format's baseline defaults.
    ResetToFormatDefault,
}

impl Rule0Preset {
    /// All preset buttons in display order.
    pub const ALL: [Self; 5] = [
        Self::StandardCommander,
        Self::NoBanlistChaos,
        Self::NoColorIdentityChaos,
        Self::TinyLeaders,
        Self::ResetToFormatDefault,
    ];

    /// Button label rendered in the Lobby Admin Rule-0 editor.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::StandardCommander => "Standard Commander",
            Self::NoBanlistChaos => "No-Banlist Chaos",
            Self::NoColorIdentityChaos => "No Color-Identity Chaos",
            Self::TinyLeaders => "Tiny Leaders",
            Self::ResetToFormatDefault => "Reset to Format Default",
        }
    }
}

/// Serializable Rule-0 override configuration emitted to the lobby server and ruleset engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0OverridePayload {
    /// Whether the format banlist is enforced or disabled globally.
    pub banlist_policy: BanlistPolicy,
    /// Whether commander color identity checks are enforced or ignored.
    pub color_identity_policy: ColorIdentityPolicy,
    /// How hybrid mana symbols contribute to color identity checks.
    pub hybrid_mana_policy: HybridManaPolicy,
    /// Whether any planeswalker may sit in the commander slot.
    pub planeswalker_commander_policy: PlaneswalkerCommanderPolicy,
    /// Whether any creature may sit in the commander slot.
    pub creature_commander_policy: CreatureCommanderPolicy,
    /// Whether command zone casting tax applies.
    pub commander_tax_policy: CommanderTaxPolicy,
    /// Cards explicitly unbanned by the lobby admin (stored trimmed lowercase).
    #[serde(default)]
    pub unbanned_cards: BTreeSet<String>,
    /// Cards explicitly banned by the lobby admin (stored trimmed lowercase).
    #[serde(default)]
    pub house_banned_cards: BTreeSet<String>,
    /// Cards explicitly restricted to 1 copy by the lobby admin (stored trimmed lowercase).
    #[serde(default)]
    pub house_restricted_cards: BTreeSet<String>,
    /// Override copy limit for non-basic cards (`None` = unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_limit: Option<u32>,
    /// Minimum total deck size.
    pub min_deck_size: u32,
    /// Optional maximum total deck size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_deck_size: Option<u32>,
    /// Starting life total.
    pub starting_life: u32,
    /// Optional maximum allowed mana value per card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_mana_value: Option<u32>,
}

impl Rule0OverridePayload {
    /// Constructs the baseline Rule-0 override matching `format`'s official defaults.
    #[must_use]
    pub fn from_format_defaults(format: FormatId) -> Self {
        let d = format.default_rules();
        Self {
            banlist_policy: match format {
                FormatId::Sandbox => BanlistPolicy::Disabled,
                _ => BanlistPolicy::Enforced,
            },
            color_identity_policy: if d.color_identity_required {
                ColorIdentityPolicy::Enforced
            } else {
                ColorIdentityPolicy::Ignored
            },
            hybrid_mana_policy: HybridManaPolicy::BothColors,
            planeswalker_commander_policy: if d.planeswalker_commander_default {
                PlaneswalkerCommanderPolicy::Allowed
            } else {
                PlaneswalkerCommanderPolicy::Restricted
            },
            creature_commander_policy: CreatureCommanderPolicy::LegendaryOnly,
            commander_tax_policy: CommanderTaxPolicy::StandardPlusTwo,
            unbanned_cards: BTreeSet::new(),
            house_banned_cards: BTreeSet::new(),
            house_restricted_cards: BTreeSet::new(),
            copy_limit: d.copy_limit,
            min_deck_size: d.min_deck_size,
            max_deck_size: d.max_deck_size,
            starting_life: d.starting_life,
            max_mana_value: d.max_mana_value,
        }
    }

    /// Reads the current boolean value of a [`Rule0Toggle`].
    #[must_use]
    pub const fn toggle_value(&self, toggle: Rule0Toggle) -> bool {
        match toggle {
            Rule0Toggle::DisableBanlist => matches!(self.banlist_policy, BanlistPolicy::Disabled),
            Rule0Toggle::EnforceColorIdentity => {
                matches!(self.color_identity_policy, ColorIdentityPolicy::Enforced)
            }
            Rule0Toggle::HybridCountsAsEitherColor => {
                matches!(self.hybrid_mana_policy, HybridManaPolicy::EitherColor)
            }
            Rule0Toggle::AllowPlaneswalkerCommander => {
                matches!(
                    self.planeswalker_commander_policy,
                    PlaneswalkerCommanderPolicy::Allowed
                )
            }
            Rule0Toggle::AllowAnyCreatureCommander => {
                matches!(
                    self.creature_commander_policy,
                    CreatureCommanderPolicy::AnyCreature
                )
            }
            Rule0Toggle::FreeCommanderTax => {
                matches!(self.commander_tax_policy, CommanderTaxPolicy::Free)
            }
        }
    }

    /// Updates a [`Rule0Toggle`] to `enabled`.
    pub fn set_toggle(&mut self, toggle: Rule0Toggle, enabled: bool) {
        match toggle {
            Rule0Toggle::DisableBanlist => {
                self.banlist_policy = if enabled {
                    BanlistPolicy::Disabled
                } else {
                    BanlistPolicy::Enforced
                };
            }
            Rule0Toggle::EnforceColorIdentity => {
                self.color_identity_policy = if enabled {
                    ColorIdentityPolicy::Enforced
                } else {
                    ColorIdentityPolicy::Ignored
                };
            }
            Rule0Toggle::HybridCountsAsEitherColor => {
                self.hybrid_mana_policy = if enabled {
                    HybridManaPolicy::EitherColor
                } else {
                    HybridManaPolicy::BothColors
                };
            }
            Rule0Toggle::AllowPlaneswalkerCommander => {
                self.planeswalker_commander_policy = if enabled {
                    PlaneswalkerCommanderPolicy::Allowed
                } else {
                    PlaneswalkerCommanderPolicy::Restricted
                };
            }
            Rule0Toggle::AllowAnyCreatureCommander => {
                self.creature_commander_policy = if enabled {
                    CreatureCommanderPolicy::AnyCreature
                } else {
                    CreatureCommanderPolicy::LegendaryOnly
                };
            }
            Rule0Toggle::FreeCommanderTax => {
                self.commander_tax_policy = if enabled {
                    CommanderTaxPolicy::Free
                } else {
                    CommanderTaxPolicy::StandardPlusTwo
                };
            }
        }
    }

    /// Returns `true` when the format banlist is disabled globally.
    #[must_use]
    pub const fn disable_banlist(&self) -> bool {
        self.toggle_value(Rule0Toggle::DisableBanlist)
    }

    /// Returns `true` when commander color identity is enforced.
    #[must_use]
    pub const fn enforce_color_identity(&self) -> bool {
        self.toggle_value(Rule0Toggle::EnforceColorIdentity)
    }

    /// Returns `true` when hybrid symbols count as either color.
    #[must_use]
    pub const fn hybrid_counts_as_either_color(&self) -> bool {
        self.toggle_value(Rule0Toggle::HybridCountsAsEitherColor)
    }

    /// Returns `true` when any planeswalker may be a commander.
    #[must_use]
    pub const fn allow_planeswalker_commander(&self) -> bool {
        self.toggle_value(Rule0Toggle::AllowPlaneswalkerCommander)
    }

    /// Returns `true` when any creature may be a commander.
    #[must_use]
    pub const fn allow_any_creature_commander(&self) -> bool {
        self.toggle_value(Rule0Toggle::AllowAnyCreatureCommander)
    }

    /// Returns `true` when command zone tax is waived.
    #[must_use]
    pub const fn free_commander_tax(&self) -> bool {
        self.toggle_value(Rule0Toggle::FreeCommanderTax)
    }

    /// Adds `card_name` to `unbanned_cards` and removes it from `house_banned_cards`.
    pub fn add_unbanned_card(&mut self, card_name: impl AsRef<str>) {
        let key = normalize_card_key(card_name.as_ref());
        if !key.is_empty() {
            self.house_banned_cards.remove(&key);
            self.unbanned_cards.insert(key);
        }
    }

    /// Removes `card_name` from `unbanned_cards`.
    pub fn remove_unbanned_card(&mut self, card_name: &str) -> bool {
        self.unbanned_cards.remove(&normalize_card_key(card_name))
    }

    /// Adds `card_name` to `house_banned_cards` and removes it from `unbanned_cards`.
    pub fn add_house_banned_card(&mut self, card_name: impl AsRef<str>) {
        let key = normalize_card_key(card_name.as_ref());
        if !key.is_empty() {
            self.unbanned_cards.remove(&key);
            self.house_banned_cards.insert(key);
        }
    }

    /// Removes `card_name` from `house_banned_cards`.
    pub fn remove_house_banned_card(&mut self, card_name: &str) -> bool {
        self.house_banned_cards
            .remove(&normalize_card_key(card_name))
    }

    /// Adds `card_name` to `house_restricted_cards`.
    pub fn add_house_restricted_card(&mut self, card_name: impl AsRef<str>) {
        let key = normalize_card_key(card_name.as_ref());
        if !key.is_empty() {
            self.house_restricted_cards.insert(key);
        }
    }

    /// Removes `card_name` from `house_restricted_cards`.
    pub fn remove_house_restricted_card(&mut self, card_name: &str) -> bool {
        self.house_restricted_cards
            .remove(&normalize_card_key(card_name))
    }

    /// Returns `true` if `card_name` is explicitly unbanned via Rule-0.
    #[must_use]
    pub fn is_unbanned(&self, card_name: &str) -> bool {
        self.unbanned_cards.contains(&normalize_card_key(card_name))
    }

    /// Returns `true` if `card_name` is explicitly house-banned via Rule-0.
    #[must_use]
    pub fn is_house_banned(&self, card_name: &str) -> bool {
        self.house_banned_cards
            .contains(&normalize_card_key(card_name))
    }

    /// Returns `true` if `card_name` is explicitly house-restricted via Rule-0.
    #[must_use]
    pub fn is_house_restricted(&self, card_name: &str) -> bool {
        self.house_restricted_cards
            .contains(&normalize_card_key(card_name))
    }

    /// Deterministic FNV-1a 64-bit digest of this override payload.
    #[must_use]
    pub fn digest(&self) -> u64 {
        json_digest(self)
    }
}

/// Typed command payload emitted by the Lobby Admin Rule-0 editor for GUI/TCP integration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum LobbyAdminCommand {
    /// Replaces the lobby's active format and Rule-0 override ruleset.
    ApplyRulesetOverride {
        /// Identifier of the target lobby room.
        lobby_id: String,
        /// Target format slug/identifier.
        format: FormatId,
        /// Complete Rule-0 override configuration.
        override_payload: Rule0OverridePayload,
        /// Deterministic FNV-1a digest of `override_payload`.
        override_digest: u64,
    },
}

/// State backing the Lobby Admin Rule-0 Editor Panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0EditorState {
    /// Target lobby identifier attached to emitted commands.
    pub lobby_id: String,
    /// Role of the local user (`Admin` enables edits; `Player` locks the panel).
    pub role: LobbyRole,
    /// Currently edited Rule-0 override draft.
    pub overrides: Rule0OverridePayload,
    /// Optional name of the most recently applied preset button.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_preset: Option<Rule0Preset>,
    /// True when local edits differ from the last committed lobby command.
    pub has_uncommitted_changes: bool,
    /// Revision counter incremented on each committed override.
    pub committed_revision: u64,
}

impl Rule0EditorState {
    /// Creates a new Rule-0 editor initialized to `format`'s defaults.
    #[must_use]
    pub fn new(lobby_id: impl Into<String>, format: FormatId, role: LobbyRole) -> Self {
        Self {
            lobby_id: lobby_id.into(),
            role,
            overrides: Rule0OverridePayload::from_format_defaults(format),
            active_preset: None,
            has_uncommitted_changes: false,
            committed_revision: 0,
        }
    }

    /// Returns `true` when the local user holds Lobby Admin permissions.
    #[must_use]
    pub const fn is_lobby_admin(&self) -> bool {
        self.role.is_lobby_admin()
    }

    /// Applies one of the built-in Rule-0 presets and returns the resulting target format.
    pub fn apply_preset(&mut self, preset: Rule0Preset, current_format: FormatId) -> FormatId {
        let (target_format, payload) = match preset {
            Rule0Preset::StandardCommander => (
                FormatId::Commander,
                Rule0OverridePayload::from_format_defaults(FormatId::Commander),
            ),
            Rule0Preset::NoBanlistChaos => {
                let mut p = Rule0OverridePayload::from_format_defaults(FormatId::Commander);
                p.set_toggle(Rule0Toggle::DisableBanlist, true);
                (FormatId::Commander, p)
            }
            Rule0Preset::NoColorIdentityChaos => {
                let mut p = Rule0OverridePayload::from_format_defaults(FormatId::Commander);
                p.set_toggle(Rule0Toggle::EnforceColorIdentity, false);
                (FormatId::Commander, p)
            }
            Rule0Preset::TinyLeaders => (
                FormatId::TinyLeaders,
                Rule0OverridePayload::from_format_defaults(FormatId::TinyLeaders),
            ),
            Rule0Preset::ResetToFormatDefault => (
                current_format,
                Rule0OverridePayload::from_format_defaults(current_format),
            ),
        };
        self.overrides = payload;
        self.active_preset = Some(preset);
        self.has_uncommitted_changes = true;
        target_format
    }

    /// Builds a typed [`LobbyAdminCommand::ApplyRulesetOverride`] and advances `committed_revision`.
    pub fn commit(&mut self, format: FormatId) -> LobbyAdminCommand {
        self.has_uncommitted_changes = false;
        self.committed_revision = self.committed_revision.saturating_add(1);
        let override_digest = self.overrides.digest();
        LobbyAdminCommand::ApplyRulesetOverride {
            lobby_id: self.lobby_id.clone(),
            format,
            override_payload: self.overrides.clone(),
            override_digest,
        }
    }
}
