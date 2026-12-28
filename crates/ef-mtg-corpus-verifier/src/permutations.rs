//! Deterministic 4-player Commander pod seat rotations and pairwise format matchups
//! across `(DecklistVisibility, BanlistPolicyKind)` policy combinations.

use std::collections::BTreeSet;

use ef_decklist_import::ImportedDecklist;
use ef_mtg_deckbuilder::{
    BanlistPolicy, CardCatalogSnapshot, DeckEntry, DeckList, DecklistVisibility,
    Rule0DiagnosticConfig, validate_deck_with_rule0,
};
use serde::{Deserialize, Serialize};

use crate::corpus::{CorpusFixture, CorpusFormat};
use crate::coverage::{fnv1a_64, sha256_hex, write_len_prefixed};

/// Policy profiles crossed with `DecklistVisibility::{Closed, Open}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BanlistPolicyKind {
    StrictStandard,
    UnbanWithHouseOverride,
    BanlistDisabledWithHouseBan,
}

impl BanlistPolicyKind {
    /// All banlist policy profiles tested in the permutation matrix.
    pub const ALL: &'static [Self] = &[
        Self::StrictStandard,
        Self::UnbanWithHouseOverride,
        Self::BanlistDisabledWithHouseBan,
    ];

    /// Stable snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StrictStandard => "strict_standard",
            Self::UnbanWithHouseOverride => "unban_with_house_override",
            Self::BanlistDisabledWithHouseBan => "banlist_disabled_with_house_ban",
        }
    }

    /// Builds a [`BanlistPolicy`] for the given format base banlist.
    #[must_use]
    pub fn build_policy(self, base_banned: &BTreeSet<String>) -> BanlistPolicy {
        match self {
            Self::StrictStandard => BanlistPolicy {
                standard_banned_cards: base_banned.clone(),
                disable_banlist: false,
                unbanned_cards: BTreeSet::new(),
                house_banned_cards: BTreeSet::new(),
            },
            Self::UnbanWithHouseOverride => {
                let mut unbanned = BTreeSet::new();
                unbanned.insert("Mana Crypt".to_owned());
                let mut house_banned = BTreeSet::new();
                house_banned.insert("Mana Crypt".to_owned());
                BanlistPolicy {
                    standard_banned_cards: base_banned.clone(),
                    disable_banlist: false,
                    unbanned_cards: unbanned,
                    house_banned_cards: house_banned,
                }
            }
            Self::BanlistDisabledWithHouseBan => {
                let mut house_banned = BTreeSet::new();
                house_banned.insert("Black Lotus".to_owned());
                BanlistPolicy {
                    standard_banned_cards: base_banned.clone(),
                    disable_banlist: true,
                    unbanned_cards: BTreeSet::new(),
                    house_banned_cards: house_banned,
                }
            }
        }
    }
}

/// Peer/spectator-visible projection of a validated decklist enforcing zero hidden-zone leakage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedDeckView {
    pub seat: usize,
    pub format: String,
    pub visibility: DecklistVisibility,
    pub is_legal: bool,
    pub library_order_hidden: bool,
    pub deck_name_exposed: Option<String>,
    pub mainboard_exposed: Vec<String>,
    pub sideboard_exposed: Vec<String>,
    pub companion_exposed: Vec<String>,
}

impl RedactedDeckView {
    /// Projects a decklist according to `visibility`, strictly redacting private zones when `Closed`.
    #[must_use]
    pub fn project(
        seat: usize,
        format: CorpusFormat,
        visibility: DecklistVisibility,
        is_legal: bool,
        deck: &DeckList,
    ) -> Self {
        match visibility {
            DecklistVisibility::Closed => Self {
                seat,
                format: format.slug().to_owned(),
                visibility,
                is_legal,
                library_order_hidden: true,
                deck_name_exposed: None,
                mainboard_exposed: Vec::new(),
                sideboard_exposed: Vec::new(),
                companion_exposed: Vec::new(),
            },
            DecklistVisibility::Open => {
                let mut mainboard: Vec<String> = deck.deck.iter().map(|e| e.name.clone()).collect();
                let mut sideboard: Vec<String> =
                    deck.sideboard.iter().map(|e| e.name.clone()).collect();
                let mut companion: Vec<String> =
                    deck.companion.iter().map(|e| e.name.clone()).collect();
                mainboard.sort();
                mainboard.dedup();
                sideboard.sort();
                sideboard.dedup();
                companion.sort();
                companion.dedup();
                Self {
                    seat,
                    format: format.slug().to_owned(),
                    visibility,
                    is_legal,
                    library_order_hidden: true,
                    deck_name_exposed: deck.name.clone(),
                    mainboard_exposed: mainboard,
                    sideboard_exposed: sideboard,
                    companion_exposed: companion,
                }
            }
        }
    }

    /// Returns `true` if no hidden-zone invariants are violated.
    #[must_use]
    pub fn check_no_leak(&self) -> bool {
        if !self.library_order_hidden {
            return false;
        }
        match self.visibility {
            DecklistVisibility::Closed => {
                self.deck_name_exposed.is_none()
                    && self.mainboard_exposed.is_empty()
                    && self.sideboard_exposed.is_empty()
                    && self.companion_exposed.is_empty()
            }
            DecklistVisibility::Open => true,
        }
    }
}

/// Outcome of a single 4-player Commander pod cyclic seat rotation under a policy pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodRotationResult {
    pub rotation_index: usize,
    pub seat_fixture_ids: Vec<String>,
    pub visibility: DecklistVisibility,
    pub banlist_policy: BanlistPolicyKind,
    pub all_seats_legal: bool,
    pub color_identity_ok: bool,
    pub hidden_zone_ok: bool,
    pub rotation_digest: u64,
}

/// Outcome of a pairwise matchup permutation across two fixtures and a policy pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchupPermutationResult {
    pub left_fixture_id: String,
    pub left_format: CorpusFormat,
    pub right_fixture_id: String,
    pub right_format: CorpusFormat,
    pub visibility: DecklistVisibility,
    pub banlist_policy: BanlistPolicyKind,
    pub both_legal: bool,
    pub color_identity_ok: bool,
    pub hidden_zone_ok: bool,
    pub matchup_digest: u64,
}

/// Aggregated deterministic permutation matrix summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermutationMatrix {
    pub pod_rotations: Vec<PodRotationResult>,
    pub pairwise_matchups: Vec<MatchupPermutationResult>,
    pub total_permutations: usize,
    pub hidden_zone_leaks: usize,
    pub color_identity_failures: usize,
    pub all_invariants_passed: bool,
    pub fnv1a_digest: u64,
    pub sha256_digest: String,
}

/// Converts an [`ImportedDecklist`] into an `ef_mtg_deckbuilder::DeckList`.
#[must_use]
pub fn to_deckbuilder_list(imported: &ImportedDecklist) -> DeckList {
    let convert = |entries: &[ef_decklist_import::DeckEntry]| -> Vec<DeckEntry> {
        entries
            .iter()
            .map(|e| {
                DeckEntry::with_printing(
                    e.quantity,
                    e.normalized_name.clone(),
                    e.set_code.clone(),
                    e.collector_number.clone(),
                )
            })
            .collect()
    };
    DeckList {
        name: imported.deck_name.clone(),
        commander: convert(&imported.commanders),
        companion: convert(&imported.companions),
        deck: convert(&imported.mainboard),
        sideboard: convert(&imported.sideboard),
        maybeboard: convert(&imported.maybeboard),
    }
}

/// Executes deterministic 4-player Commander pod rotations and pairwise format matchups.
#[must_use]
pub fn evaluate_permutation_matrix(
    parsed_fixtures: &[(&CorpusFixture, DeckList)],
    catalog: &CardCatalogSnapshot,
) -> PermutationMatrix {
    let visibilities = [DecklistVisibility::Closed, DecklistVisibility::Open];
    let policies = BanlistPolicyKind::ALL;

    let cmd_fixtures: Vec<&(&CorpusFixture, DeckList)> = parsed_fixtures
        .iter()
        .filter(|(f, _)| f.format == CorpusFormat::Commander && !f.is_negative())
        .collect();

    let mut pod_rotations = Vec::new();
    let mut hidden_zone_leaks = 0usize;
    let mut color_identity_failures = 0usize;

    if cmd_fixtures.len() >= 4 {
        let pod_slice = [
            cmd_fixtures[0],
            cmd_fixtures[1],
            cmd_fixtures[2],
            cmd_fixtures[3],
        ];
        let base_banned =
            ef_format_ruleset_engine::builtin_ruleset(CorpusFormat::Commander.to_format_id())
                .banned_cards;

        for &visibility in &visibilities {
            for &policy_kind in policies {
                let policy = policy_kind.build_policy(&base_banned);
                for rot in 0..4 {
                    let mut seat_ids = Vec::with_capacity(4);
                    let mut all_legal = true;
                    let mut ci_ok = true;
                    let mut hz_ok = true;
                    let mut rot_bytes = Vec::new();
                    write_len_prefixed(&mut rot_bytes, policy_kind.as_str());
                    rot_bytes.push(u8::from(matches!(visibility, DecklistVisibility::Open)));
                    rot_bytes.extend_from_slice(&(rot as u64).to_le_bytes());

                    for offset in 0..4 {
                        let (fixture, deck) = pod_slice[(rot + offset) % 4];
                        let cfg = Rule0DiagnosticConfig {
                            banlist: policy.clone(),
                            decklist_visibility: visibility,
                            ..Rule0DiagnosticConfig::default()
                        };
                        let report = validate_deck_with_rule0(
                            deck,
                            CorpusFormat::Commander.to_deck_format(),
                            catalog,
                            &cfg,
                        );
                        if !report.is_legal {
                            all_legal = false;
                        }
                        let has_ci_error = report.diagnostics.iter().any(|d| {
                            d.severity == ef_mtg_deckbuilder::Rule0DiagnosticSeverity::Error
                                && matches!(
                                    d.code,
                                    ef_mtg_deckbuilder::Rule0DiagnosticCode::MultiCommanderColorIdentityUnion
                                        | ef_mtg_deckbuilder::Rule0DiagnosticCode::BaseLegalityIssue
                                )
                                && d.message.to_ascii_lowercase().contains("color identity")
                        });
                        if has_ci_error {
                            ci_ok = false;
                            color_identity_failures += 1;
                        }
                        let view = RedactedDeckView::project(
                            offset,
                            fixture.format,
                            visibility,
                            report.is_legal,
                            deck,
                        );
                        if !view.check_no_leak() {
                            hz_ok = false;
                            hidden_zone_leaks += 1;
                        }
                        seat_ids.push(fixture.id.clone());
                        write_len_prefixed(&mut rot_bytes, &fixture.id);
                        rot_bytes.push(u8::from(report.is_legal));
                        rot_bytes.push(u8::from(view.check_no_leak()));
                    }

                    pod_rotations.push(PodRotationResult {
                        rotation_index: rot,
                        seat_fixture_ids: seat_ids,
                        visibility,
                        banlist_policy: policy_kind,
                        all_seats_legal: all_legal,
                        color_identity_ok: ci_ok,
                        hidden_zone_ok: hz_ok,
                        rotation_digest: fnv1a_64(&rot_bytes),
                    });
                }
            }
        }
    }

    // Pick one representative positive fixture per format present for pairwise matchups.
    let mut reps: Vec<&(&CorpusFixture, DeckList)> = Vec::new();
    for fmt in CorpusFormat::ALL {
        if let Some(found) = parsed_fixtures
            .iter()
            .find(|(f, _)| f.format == *fmt && !f.is_negative())
        {
            reps.push(found);
        }
    }

    let mut pairwise_matchups = Vec::new();
    for &visibility in &visibilities {
        for &policy_kind in policies {
            for i in 0..reps.len() {
                for j in i..reps.len() {
                    let (lf, ld) = reps[i];
                    let (rf, rd) = reps[j];

                    let l_base =
                        ef_format_ruleset_engine::builtin_ruleset(lf.format.to_format_id())
                            .banned_cards;
                    let r_base =
                        ef_format_ruleset_engine::builtin_ruleset(rf.format.to_format_id())
                            .banned_cards;
                    let l_cfg = Rule0DiagnosticConfig {
                        banlist: policy_kind.build_policy(&l_base),
                        decklist_visibility: visibility,
                        ..Rule0DiagnosticConfig::default()
                    };
                    let r_cfg = Rule0DiagnosticConfig {
                        banlist: policy_kind.build_policy(&r_base),
                        decklist_visibility: visibility,
                        ..Rule0DiagnosticConfig::default()
                    };
                    let l_rep =
                        validate_deck_with_rule0(ld, lf.format.to_deck_format(), catalog, &l_cfg);
                    let r_rep =
                        validate_deck_with_rule0(rd, rf.format.to_deck_format(), catalog, &r_cfg);

                    let lv =
                        RedactedDeckView::project(0, lf.format, visibility, l_rep.is_legal, ld);
                    let rv =
                        RedactedDeckView::project(1, rf.format, visibility, r_rep.is_legal, rd);

                    let hz_ok = lv.check_no_leak() && rv.check_no_leak();
                    if !hz_ok {
                        hidden_zone_leaks += 1;
                    }
                    let ci_ok = !l_rep.diagnostics.iter().chain(&r_rep.diagnostics).any(|d| {
                        d.severity == ef_mtg_deckbuilder::Rule0DiagnosticSeverity::Error
                            && d.message.to_ascii_lowercase().contains("color identity")
                    });
                    if !ci_ok {
                        color_identity_failures += 1;
                    }

                    let mut m_bytes = Vec::new();
                    write_len_prefixed(&mut m_bytes, &lf.id);
                    write_len_prefixed(&mut m_bytes, &rf.id);
                    write_len_prefixed(&mut m_bytes, policy_kind.as_str());
                    m_bytes.push(u8::from(matches!(visibility, DecklistVisibility::Open)));
                    m_bytes.push(u8::from(l_rep.is_legal));
                    m_bytes.push(u8::from(r_rep.is_legal));
                    m_bytes.push(u8::from(hz_ok));

                    pairwise_matchups.push(MatchupPermutationResult {
                        left_fixture_id: lf.id.clone(),
                        left_format: lf.format,
                        right_fixture_id: rf.id.clone(),
                        right_format: rf.format,
                        visibility,
                        banlist_policy: policy_kind,
                        both_legal: l_rep.is_legal && r_rep.is_legal,
                        color_identity_ok: ci_ok,
                        hidden_zone_ok: hz_ok,
                        matchup_digest: fnv1a_64(&m_bytes),
                    });
                }
            }
        }
    }

    let total_permutations = pod_rotations.len().saturating_add(pairwise_matchups.len());
    let all_invariants_passed = total_permutations > 0
        && hidden_zone_leaks == 0
        && color_identity_failures == 0
        && pod_rotations.iter().all(|r| r.all_seats_legal)
        && pairwise_matchups.iter().all(|m| m.both_legal);

    let mut canonical = Vec::new();
    canonical.extend_from_slice(b"ef-mtg-corpus-permutations-v1\n");
    canonical.extend_from_slice(&(pod_rotations.len() as u64).to_le_bytes());
    for r in &pod_rotations {
        canonical.extend_from_slice(&r.rotation_digest.to_le_bytes());
    }
    canonical.extend_from_slice(&(pairwise_matchups.len() as u64).to_le_bytes());
    for m in &pairwise_matchups {
        canonical.extend_from_slice(&m.matchup_digest.to_le_bytes());
    }
    let fnv1a_digest = fnv1a_64(&canonical);
    let sha256_digest = sha256_hex(&canonical);

    PermutationMatrix {
        pod_rotations,
        pairwise_matchups,
        total_permutations,
        hidden_zone_leaks,
        color_identity_failures,
        all_invariants_passed,
        fnv1a_digest,
        sha256_digest,
    }
}
