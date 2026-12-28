//! Deterministic MTG Commander deck revision diff changelog, pillar-ratio audit,
//! color-identity-safe upgrade advisor, and mana-base color balance checker.
//!
//! Works identically on native desktop targets and `wasm32-unknown-unknown`.

#![forbid(unsafe_code)]

pub mod diff;
pub mod digest;
pub mod lapidary_and_ante_advisor;
pub mod mana_base;
pub mod mana_curve_and_gem_upgrade_bounds;
pub mod pillars;
pub mod showcase;
pub mod types;

use ef_commander_deck_compiler::CardCatalogResolver;
use ef_decklist_import::{DecklistFormat, ImportedDecklist, import_decklist};
use ef_format_ruleset_engine::{EffectiveRuleset, FormatId, builtin_ruleset};

pub use diff::{diff_decklists, diff_decklists_with_resolver};
pub use digest::{Fnv1a64, fnv1a_64_bytes};
pub use lapidary_and_ante_advisor::{
    ADVISOR_BPS_SCALE, AnteRiskAssessment, AnteRiskReport, CardSlotAsset, ColorPipDemand,
    FixingStatus, GemCutTier, IntaglioVariant, LAPIDARY_ANTE_ADVISOR_KANI_HARNESS_COUNT,
    LapidaryAndAnteReport, LapidaryUpgradeSuggestion, MANA_DEFICIT_WARN_BPS, MANA_EXCESS_WARN_BPS,
    ManaBaseFixingReport, ManaFixingDiagnostic, ProtectionClass, RISK_FLAG_ANTE_ENABLED,
    RISK_FLAG_WAGERED, advise_lapidary_and_ante, assess_slot_ante_risk, evaluate_mana_base_fixing,
    learned_design_loss_risk_bps, recommend_lapidary_upgrades, starter_backup_loss_risk_bps,
};
pub use mana_base::{audit_mana_base, audit_mana_base_with_resolver};
pub use mana_curve_and_gem_upgrade_bounds::{
    CURVE_BUCKET_COUNT, CurveBucketAudit, DEFAULT_COMMANDER_CURVE_TARGETS, GemUpgradeCandidate,
    MANA_CURVE_GEM_BOUNDS_KANI_HARNESS_COUNT, MAX_CURVE_CARD_COUNT, ManaCurveGapReport,
    PipSourceRatioEntry, RankedGemUpgrade, audit_pip_to_source_ratios, bucket_mana_values,
    curve_bucket_index_pure, curve_gap_deficit_pure, evaluate_mana_curve_gaps,
    gem_upgrade_priority_bps_pure, pip_to_source_ratio_bps_pure, rank_gem_upgrade_priorities,
    score_curve_health_bps_pure,
};
pub use pillars::{
    audit_commander_ratios, audit_commander_ratios_with_context, classify_card_pillars,
};
pub use showcase::{showcase_deck_upgrade_advisor, showcase_deck_upgrade_advisor_json};
pub use types::{
    AdvisorError, CardDiffEntry, ColorBalanceEntry, ColorIdentityDelta, DeckDiff, DeckPillar,
    DeckUpgradeReport, ManaBaseAuditReport, ManaBaseFinding, PillarAudit, PillarTargetBand,
    QuantityChangeEntry, RatioAuditReport, RatioFinding, RevisionAdviceReport, Severity,
    UpgradeAdvisorShowcase, UpgradeRecommendation,
};

/// High-level facade bundling an offline catalog resolver and effective format ruleset.
#[derive(Debug, Clone)]
pub struct DeckUpgradeAdvisor {
    resolver: CardCatalogResolver,
    ruleset: EffectiveRuleset,
}

impl Default for DeckUpgradeAdvisor {
    fn default() -> Self {
        Self::default_commander()
    }
}

impl DeckUpgradeAdvisor {
    /// Creates an advisor from an explicit offline catalog resolver and effective ruleset.
    #[must_use]
    pub const fn new(resolver: CardCatalogResolver, ruleset: EffectiveRuleset) -> Self {
        Self { resolver, ruleset }
    }

    /// Creates an advisor using the default offline catalog and standard Commander rules.
    #[must_use]
    pub fn default_commander() -> Self {
        Self::with_format(FormatId::Commander)
    }

    /// Creates an advisor using the default offline catalog and the specified built-in format.
    #[must_use]
    pub fn with_format(format_id: FormatId) -> Self {
        Self {
            resolver: CardCatalogResolver::default_offline(),
            ruleset: EffectiveRuleset::from_base(builtin_ruleset(format_id)),
        }
    }

    /// Creates an advisor using the default offline catalog and a custom effective ruleset.
    #[must_use]
    pub fn with_ruleset(ruleset: EffectiveRuleset) -> Self {
        Self {
            resolver: CardCatalogResolver::default_offline(),
            ruleset,
        }
    }

    /// Returns a reference to the backing offline card catalog resolver.
    #[must_use]
    pub const fn resolver(&self) -> &CardCatalogResolver {
        &self.resolver
    }

    /// Returns a reference to the effective ruleset used for legality checks.
    #[must_use]
    pub const fn ruleset(&self) -> &EffectiveRuleset {
        &self.ruleset
    }

    /// Computes a deterministic revision diff between `old` and `new`.
    #[must_use]
    pub fn diff_decklists(&self, old: &ImportedDecklist, new: &ImportedDecklist) -> DeckDiff {
        diff_decklists_with_resolver(old, new, &self.resolver)
    }

    /// Parses two raw decklist strings via `ef-decklist-import` and diffs them.
    ///
    /// # Errors
    ///
    /// Returns [`AdvisorError::Import`] if either decklist fails to parse.
    pub fn diff_raw_decklists(
        &self,
        old_raw: &str,
        new_raw: &str,
        hint: Option<DecklistFormat>,
    ) -> Result<DeckDiff, AdvisorError> {
        let old = import_decklist(old_raw, hint)?;
        let new = import_decklist(new_raw, hint)?;
        Ok(self.diff_decklists(&old, &new))
    }

    /// Audits `deck` against Commander template pillar ratios and emits legal staple upgrades.
    #[must_use]
    pub fn audit_commander_ratios(&self, deck: &ImportedDecklist) -> RatioAuditReport {
        audit_commander_ratios_with_context(deck, &self.resolver, &self.ruleset)
    }

    /// Audits W/U/B/R/G spell pip share against mana-source share in `deck`.
    #[must_use]
    pub fn audit_mana_base(&self, deck: &ImportedDecklist) -> ManaBaseAuditReport {
        audit_mana_base_with_resolver(deck, &self.resolver)
    }

    /// Runs both the ratio audit and mana-base color balance audit for `deck`.
    #[must_use]
    pub fn advise(&self, deck: &ImportedDecklist) -> DeckUpgradeReport {
        let ratio_audit = self.audit_commander_ratios(deck);
        let mana_base_audit = self.audit_mana_base(deck);
        let mut hasher = Fnv1a64::new();
        hasher.write_str("deck-upgrade-report-v1");
        hasher.write_u64(ratio_audit.digest);
        hasher.write_u64(mana_base_audit.digest);
        DeckUpgradeReport {
            ratio_audit,
            mana_base_audit,
            digest: hasher.finish(),
        }
    }

    /// Diffs `old -> new` and pairs the changelog with before/after finding counts and full
    /// advice for the updated revision.
    #[must_use]
    pub fn compare_and_advise(
        &self,
        old: &ImportedDecklist,
        new: &ImportedDecklist,
    ) -> RevisionAdviceReport {
        let diff = self.diff_decklists(old, new);
        let old_advice = self.advise(old);
        let new_deck_advice = self.advise(new);

        let old_ratio_findings = old_advice.ratio_audit.findings.len();
        let new_ratio_findings = new_deck_advice.ratio_audit.findings.len();
        let old_mana_findings = old_advice.mana_base_audit.findings.len();
        let new_mana_findings = new_deck_advice.mana_base_audit.findings.len();

        let mut hasher = Fnv1a64::new();
        hasher.write_str("revision-advice-v1");
        hasher.write_u64(diff.digest);
        hasher.write_u64(old_advice.digest);
        hasher.write_u64(new_deck_advice.digest);

        RevisionAdviceReport {
            diff,
            new_deck_advice,
            old_ratio_findings,
            new_ratio_findings,
            old_mana_findings,
            new_mana_findings,
            digest: hasher.finish(),
        }
    }
}
