//! Multi-tier offline MTG Commander card catalog resolver and playable deck compiler.
//!
//! Bridges parsed deck inputs into validated, playable [`CompiledPlayableDeck`] and
//! [`CompiledDeckPayload`] structures compatible with `ef-commander-live-session`,
//! honoring `ef-format-ruleset-engine` formats and Lobby Admin Rule-0 overrides.

#![forbid(unsafe_code)]

pub mod compiler;
pub mod partner_ci_and_basic_land_bounds;
pub mod precons;
pub mod resolver;
pub mod staples;
pub mod types;

pub use compiler::{
    MAX_CARD_QUANTITY_PER_LINE, MAX_TOTAL_COMPILED_CARDS, analyze_partner_compatibility,
    build_deck_analytics, compile_commander_deck, compile_from_imported_decklist,
    compile_from_imported_decklist_with_resolver, compute_deck_digest, import_and_compile_decklist,
    imported_to_compiler_input, load_payload_into_session, mana_source_colors,
    showcase_deck_compiler, showcase_deck_compiler_json,
};
pub use ef_decklist_import::{DecklistFormat, ImportedDecklist};
pub use partner_ci_and_basic_land_bounds::{
    CompilationConservationSummary, CompiledSlotEntry, PARTNER_CI_BASIC_KANI_HARNESS_COUNT,
    PartnerCiValidationError, conservation_total_valid_pure, is_copy_count_legal_pure,
    partner_ci_union_pure, partner_pair_allowed, validate_partner_compilation_conservation,
};
pub use precons::{ArchetypePreconSpec, commander_archetype_precons};
pub use resolver::{
    CardCatalogResolver, ResolvedCard, fold_accents, levenshtein_distance, lookup_candidates,
    normalize_lookup_name, synthesize_unknown_card,
};
pub use staples::{StapleCardRecord, expanded_commander_staples, parse_mana_cost_str};
pub use types::{
    CardEffectTag, CompiledCardSpec, CompiledDeckPayload, CompiledPlayableDeck, CompilerDeckInput,
    CompilerDiagnostic, CompilerError, CompilerOptions, DeckAnalyticsSummary, DeckCardInput,
    DeckCompilerShowcase, DiagnosticSeverity, PartnerCompatibility, PartnerKind, ResolutionTier,
    UnknownCardPolicy, parse_basic_lines,
};
