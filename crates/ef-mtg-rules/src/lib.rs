//! Headless clean-room Magic: The Gathering and Commander core rules domain kernel.
//!
//! Covers core identifiers, mana symbols and pools (CR 202.3, CR 500.4), game zones
//! excluding Ante (CR 400.1), turn phases and steps (CR 500-514), APNAP priority
//! passing (CR 117), the LIFO stack (CR 405), Commander deck legality, tax, and
//! lethal combat damage tracking (CR 903.3-903.10a), and deterministic state-based
//! action evaluation (CR 704.5).

pub mod actions;
pub mod autopass_and_token_scale_guards;
pub mod combat;
pub mod commander;
pub mod dfc;
pub mod extended_mechanics;
pub mod g150_battle_blitz_plane;
pub mod g150_blink_emblem_coin;
pub mod g151_apnap_and_choices;
pub mod g155_attachments_daynight_xspells;
pub mod g157_layers_flashback_sagas;
pub mod g158_morph_mutate_classes_split;
pub mod g159_mutate_copy_mana_combat;
pub mod g160_suspect_dfc_tokens_evasion;
pub mod g161_planeswalkers_triggers_mana_crew;
pub mod g162_battles_storm_evasion_turns;
pub mod g163_monarch_emblems_companion_kicker;
pub mod g166_banding_splice_delirium_counters;
pub mod g167_devotion_dredge_cycling_regen;
pub mod g168_mutate_daynight_dungeons_costs;
pub mod g169_facedown_exile_phasing_politics;
pub mod g171_counters_exile_saga_commander;
pub mod g172_vehicles_time_layers_split;
pub mod g173_triggers_copies_casting_sba;
pub mod g174_replacement_copy_mana_multiplayer;
pub mod g175_combat_artifacts_graveyard_zones;
pub mod g176_targets_layers67_protection_planeswalker;
pub mod g177_ring_counterspell_mutate_freeze;
pub mod g178_incubate_offspring_clash_duel;
pub mod g179_aliases_targets_decks_triggers;
pub mod g180_combat_dice_types_effects;
pub mod g181_factories_combos_state_lifecycle;
pub mod g182_remaining_ledger_mechanics_aa;
pub mod g183_facedown_zcc_partners_views;
pub mod ids;
pub mod layers;
pub mod mana;
pub mod planeswalker;
pub mod random_and_choices;
pub mod saga;
pub mod stack;
pub mod state;
pub mod triggers;
pub mod turn;
pub mod zones;

pub use actions::{
    AbilityEffectKind, ActionLegality, ActionRecord, ActionResult, ActionTarget,
    ActivatedAbilityDef, CardKind, CheckpointStack, GameAction, GameEngine, IllegalityReason,
    LegalActionOption, ObjectMetadata, SimulationState, SpellStackPayload, SpellTiming,
    TargetRequirement,
};
pub use autopass_and_token_scale_guards::{
    AutoPassVerdict, MAX_DISTINCT_TOKEN_BUCKETS, MAX_TOKENS_PER_BUCKET, MAX_TOTAL_TOKENS,
    TokenScaleError, TokenStackLedger, decide_autopass_priority, destroy_token_count_pure,
    split_token_count_pure,
};
pub use combat::{
    AttackValidationError, AttackerDeclaration, BlockValidationError, BlockerDeclaration,
    CombatCreature, CombatDamageEvent, CombatDamageStep, CombatResolutionSummary, CommanderStatus,
    KeywordAbility, SummoningSickness, resolve_combat_damage, validate_attackers,
    validate_blockers,
};
pub use commander::{
    COMMANDER_DECK_SIZE, COMMANDER_TAX_PER_CAST, CardDef, CommanderDeckSpec, CommanderLegality,
    CommanderTracker, DeckValidationError, LETHAL_COMMANDER_DAMAGE, validate_commander_deck,
};
pub use dfc::{DfcFace, DfcFaceSpec, DfcState, TransformOutcome, transform_permanent};
pub use extended_mechanics::{BattleCardState, BlinkOutcome, BlitzedMarker, ExiledCounterMap};
pub use g150_battle_blitz_plane::{
    BatchedRollbackScope, BattleFlipCastOutcome, BattleLifecycleError, BattleRegistry,
    BlitzDeathOutcome, BlitzEndStepOutcome, BlitzError, BlitzTracker, BlitzedEntry,
    LibraryOrderMismatch, MAX_SPEED, MIN_SPEED, OrderedLibraryHarness, PlanarDeckState,
    PlanarDieFace, PlanarError, PlanarRollOutcome, PlanarWalkOutcome, PlaneCardSpec, RollbackError,
    SiegeBattleEntry, SpeedError, SpeedTracker, SpeedUpdateOutcome,
};
pub use g150_blink_emblem_coin::{
    BlinkClearedMarkers, BlinkError, BlinkEventOutcome, BlinkLkiSnapshot, BlinkResolution,
    BlinkScheduler, BlinkTiming, CoinFace, CoinFlipOutcome, CoinFlipQueue, CoinFlipTrigger,
    CoinFlipTriggerKind, EmblemEffectDescriptor, EmblemEffectError, EmblemEffectKind,
    EmblemEffectRegistry, EmblemTriggerEvent, EmblemTriggerMatch, ExiledCardCounterKind,
    ExiledCardCounterLedger, ExiledCardEntry, MANIFEST_FACE_DOWN_DEF, MAX_COIN_FLIP_TRIGGERS,
    MAX_EMBLEM_EFFECTS, MAX_PENDING_BLINKS, ManifestBlinkOutcome, ManifestCardKind,
    ManifestCardSpec, ManifestError, ManifestedPermanent, PendingDelayedBlink,
    SuspendFreeCastTrigger, SuspendTickOutcome, TargetBlink, execute_target_blink, manifest_card,
    run_manifest_then_blink,
};
pub use g158_morph_mutate_classes_split::{
    ClassEnchantment, DebtVerdict, FaceDownCardKind, FaceDownError, FaceDownMethod,
    FaceDownPermanentState, HexproofFilter, LevelBand, LevelError, LevelUpPermanent, PhasingState,
    PhasingTransitionOutcome, ProtectionDomain, RoomState, SplitCardKind, SplitCastChoice,
    SplitCastError, SplitCastOutcome, SplitHalf, TurnFaceUpOutcome, UndercityBranch, WardOutcome,
    WaveFGoadTracker, WaveFInitiativeState, WaveFMonarchState, WaveFUndercityRoom, cast_split_card,
    evaluate_protection_debt, hexproof_blocks_targeting, resolve_ward, split_mana_value_off_stack,
    undercity_next_room,
};
pub use g159_mutate_copy_mana_combat::{
    AdvancedSpellCostResult, AdvancedSpellCostSpec, CombatStrikeSummary, CopiableObject,
    CopiedPermanentOutcome, CopiedStackSpell, CopyException, DamageSourceKind,
    DefenderDamageReplacement, DestructionEventKind, MergedPermanent, MutateComponent, MutateError,
    MutatePlacement, MutateResolution, StackSpellToCopy, WaveGAttacker, WaveGBlocker,
    WaveGDieRollQueue, apply_defender_damage_replacements, attacker_strikes_in_step,
    compute_advanced_spell_cost, copy_permanent_via_layer1, copy_spell_on_stack,
    indestructible_survives, overload_rewrite_text, resolve_wave_g_strike,
};
pub use g160_suspect_dfc_tokens_evasion::{
    AttackDenialReason, AttackRestrictionKind, AttackTaxCheck, AttackerProfile, BlockerCapability,
    EvasionBlockerProfile, EvasionKind, ExiledPlanCard, ExiledPlanError, ExiledPlanKind,
    ImpendingState, MdfcCardSpec, MdfcChoice, MdfcError, MeldPairState, PredefinedTokenCost,
    PredefinedTokenEffect, PredefinedTokenKind, RoleAuraRegistry, SuspectState, TdfcTransformError,
    cast_or_play_mdfc, check_may_attack_defender, evasion_allows_block, predefined_token_cost,
    predefined_token_effect, try_transform_tdfc,
};
pub use g161_planeswalkers_triggers_mana_crew::{
    ApnapResolutionOutcome, AttachmentSbaSnapshot, ChainVeilPlaneswalker, CrewCandidate, CrewError,
    ExtendedManaPool, InterveningIfTriggerSpec, LandDropError, LandDropTracker,
    LkiPermanentSnapshot, LkiTriggerEvent, LkiTriggerKind, LondonMulliganState, ManaBucketEntry,
    ManaBucketKey, ManaPersistence, ManaSpendRestriction, MountState, MulliganError,
    PlaneswalkerDamageOutcome, SpellCategory, VehicleState, WaveIAttachmentSbaOutcome,
    build_lki_trigger, check_single_planeswalker_sba, evaluate_wave_i_attachment_sbas,
    resolve_next_apnap_trigger, resolve_planeswalker_combat_damage, stack_intervening_if_apnap,
};
pub use g162_battles_storm_evasion_turns::{
    BattleSbaOutcome, CascadeCard, CascadeOutcome, DamagePreventionOutcome, DamagePreventionShield,
    ExtraTurnScheduler, FlankingPenalty, MiracleDrawOutcome, MiracleTracker, NextTurnResolution,
    NinjutsuError, NinjutsuSwapOutcome, PreventionShieldLedger, ProtectorReassignOutcome,
    ReboundEntry, ReboundTracker, RuleOfLawError, RuleOfLawTracker, ShieldTarget, SiegeCoordinator,
    StormOutcome, SuspendHasteOutcome, TurnSpellCastTracker, WaveJCombatCreature,
    activate_ninjutsu, can_block_wave_j_evasion, check_battle_permanent_assertion,
    evaluate_bushido_bonus, evaluate_flanking_triggers, resolve_cascade, tick_suspend_with_haste,
};
pub use g163_monarch_emblems_companion_kicker::{
    AdditionalCostChoice, AdditionalCostError, AdditionalCostResolution, AdditionalCostSpec,
    COMPANION_SPECIAL_ACTION_COST, CompanionError, CompanionLocation, CompanionSideboardState,
    CrownDepartureOutcome, CrownTransferOutcome, EmblemWipeSurvivalOutcome, GoadAttackRequirement,
    Layer6Layer7Trace, MultiplayerPoliticsState, PairedCommanderSession,
    evaluate_layer6_layer7_ordered, fire_emblem_triggers, grant_wave_k_emblem,
    resolve_additional_costs, survive_board_wipe_with_emblems,
};
pub use g166_banding_splice_delirium_counters::{
    BandingError, CORRUPTED_POISON_THRESHOLD, CardTypeKind, CipherEncodedSpell, ConspireError,
    ConspireOutcome, CounterLedgerError, DELIRIUM_TYPE_THRESHOLD, DESCEND_4_THRESHOLD,
    DESCEND_8_THRESHOLD, GraveyardCardRecord, LureError, METALCRAFT_ARTIFACT_THRESHOLD,
    PermanentCounterLedger, PlayerCounterLedger, ProliferateOutcome, RadUpkeepOutcome,
    SoulbondPair, SpliceError, SpliceOutcome, StunUntapOutcome, THRESHOLD_CARD_COUNT,
    WaveLCombatCreature, ZonePredicateKind, ZonePredicateReport, apply_provoke,
    apply_toxic_combat_damage, distribute_band_damage, evaluate_rampage_bonus,
    evaluate_zone_predicates, proliferate_subset, resolve_conspire, splice_onto_spell,
    validate_attacking_band, validate_blocking_band, validate_lure_blocks,
};
pub use g167_devotion_dredge_cycling_regen::{
    AlternateHandError, BasicLandType, BlockerDamageSlot, ConniveOutcome, CyclingOutcome,
    DamageAssignmentError, DashOutcome, DestructionCause, DredgeError, DredgeOutcome,
    DurabilityState, ExploreOutcome, ForecastTracker, GraveyardBlitzKind, GraveyardBlitzState,
    ManifestDreadOutcome, SurveilOutcome, SurvivalOutcome, TransmuteOutcome, activate_cycling,
    activate_dash, activate_transmute, affinity_generic_cost, apply_dredge_draw_replacement,
    converge_colors_spent, devotion_to, domain_count, evaluate_durability, resolve_connive,
    resolve_explore, resolve_manifest_dread, resolve_surveil,
    validate_multiblocker_damage_assignment,
};
pub use g168_mutate_daynight_dungeons_costs::{
    AssistError, AssistOutcome, BestowMode, BestowState, CaseEnchantment, CaseError,
    ClassicDungeon, CraftError, CraftMaterial, CraftOutcome, DisturbError, DisturbPermanent,
    DungeonBranch, DungeonProgressState, EmergeOutcome, ImproviseError, ImproviseOutcome,
    LivingEquipmentKind, LivingEquipmentOutcome, MutateMergeOutcome, PhyrexianChoice,
    PhyrexianPaymentError, PhyrexianPaymentOutcome, ReconfigureContext, ReconfigureError,
    ReconfigureState, RingTemptsState, SplitSecondActionKind, SplitSecondError, VentureOutcome,
    advance_class_safely, check_action_under_split_second, claim_initiative_room,
    compute_emerge_cost, compute_improvise_cost, compute_undaunted_cost,
    enter_daybound_or_nightbound, living_equipment_token_survives_detach, pay_cost_with_phyrexian,
    resolve_assist_cost, resolve_craft_ability, resolve_living_equipment_etb, resolve_mutate_merge,
    single_color_pool, venture_undercity_branch,
};
pub use g169_facedown_exile_phasing_politics::{
    BanishTargetLocation, EscapeError, EscapeOutcome, ExileBanishKind, ExileBanishState,
    FaceDownRevealOutcome, FaceUpPaymentError, IndirectPhasingOutcome, MadnessError, MadnessState,
    MadnessStatus, OutcomeLockKind, OutcomeVerdict, PlannedExileCastError, PodCrownTransfer,
    PodOutcomeRules, PodPoliticsCoordinator, cast_planned_from_exile_with_mana, cast_with_escape,
    face_down_ward_tax, phase_in_with_attachments, phase_out_with_attachments,
    reveal_face_down_on_leave, turn_face_up_with_cost,
};
pub use g171_counters_exile_saga_commander::{
    BattleCombatOutcome, CommanderMoveKind, CommanderMoveOutcome, CounterCreatureState,
    CounterStatusFlag, DiscoverCardSpec, DiscoverOutcome, ExileCastGateError, HideawayState,
    ImpulsiveExileCard, OutlastError, PrototypeCastMode, PrototypeOutcome, PrototypeSpec,
    SupportError, activate_adapt, activate_monstrosity, activate_outlast, advance_level_up_and_tag,
    apply_bolster, apply_support, cast_adventure_step, enter_saga_read_ahead,
    evaluate_battle_combat_status, identity_from_colors, prototype_off_battlefield_mv,
    record_single_commander_hit, resolve_commander_move, resolve_discover, resolve_prototype_cast,
    trigger_renown, validate_pair_and_identity,
};
pub use g172_vehicles_time_layers_split::{
    CumulativeUpkeepState, EchoState, FadingState, ModalCastError, ModalCastOutcome,
    ModalSpellSpec, OmenCastChoice, OmenCastOutcome, StationError, StationState, UpkeepSurvival,
    VanishingState, blood_moon_effect, cast_wave_q_split, crew_vehicle,
    dryad_all_basic_types_effects, evaluate_layer4_layer5, painters_servant_effect,
    resolve_omen_cast, saddle_mount, urborg_swamp_effect, validate_modal_cast,
    wave_q_room_battlefield_mv, wave_q_split_off_stack_mv,
};
pub use g173_triggers_copies_casting_sba::{
    CastTimingKind, CastingRuleError, CreatureSbaVerdict, DelayedTrigger, InterveningIfVerdict,
    LegendRuleError, PlayerLossCheckInput, ReflexiveTriggerVerdict, ReplicateOutcome,
    apply_trigger_doublers, assign_trample_deathtouch_damage, cascade_from_library,
    compute_cr601_2f_total_generic, compute_gravestorm_copies, evaluate_creature_sba,
    evaluate_intervening_if, evaluate_simultaneous_losses, fire_delayed_triggers,
    lifo_spell_resolution_order, record_cast_and_storm_count, resolve_free_cast_x,
    resolve_legend_rule_multi_copy, resolve_reflexive_trigger, resolve_replicate_stack,
    validate_alternative_cost_count, validate_cast_timing,
};
pub use g174_replacement_copy_mana_multiplayer::{
    AlternateCostPayment, CloneLegendVerdict, DamageModifierEffect, DamageModifierError,
    DamageModifierKind, ManaAbilityCandidateKind, ManaAbilityTimingVerdict, ManaSpendRecord,
    OrderedDamageOutcome, PermanentControlRecord, PlayerLeaveCleanupOutcome, RangeDirection,
    TrackedManaPool, TrackedSpellCost, TransformCopyOutcome, WaveSManaPaymentError,
    apply_shielded_replaced_damage, check_mana_ability_cr605, cleanup_player_leave_cr800_4a,
    clone_of_clone_preserves_chain, copy_merged_permanent, copy_transforming_dfc,
    evaluate_clone_legend_rule, legal_attack_defenders, phased_out_blocks_action,
    resolve_damage_replacements_cr616, resolve_mana_ability_under_split_second,
};
pub use g175_combat_artifacts_graveyard_zones::{
    AuraSbaVerdict, BlockerTrait, CollectEvidenceError, DelayedReturnEntry, EquipError,
    EquipmentState, GraveyardCastMechanic, MustAttackVerdict, ReplacementVsTriggerOutcome,
    SiegeFlipOutcome, StrikeStepSummary, WaveTCombatKeyword, ZoneTransitionRecord,
    apply_combat_durability, attacker_taps_on_attack, blitz_graveyard_leave_zone, can_block_wave_t,
    detach_equipment_on_animate, embalm_or_eternalize_token_stats, evaluate_aura_attachment_sba,
    evaluate_must_attack_goad, evaluate_replacement_vs_trigger, evaluate_siege_zero_defense,
    flush_delayed_end_step_returns, graveyard_cast_leave_replacement, inspect_predefined_token,
    recheck_graveyard_predicates, resolve_strike_exchange, schedule_delayed_blink_entry,
    transition_object_cr400_7, try_equip, validate_collect_evidence, validate_menace_blocker_count,
};
pub use g176_targets_layers67_protection_planeswalker::{
    CombatRedirectOutcome, EmblemInteractionVerdict, IndestructibleRemovalKind,
    IndestructibleVerdict, LoyaltyActivationOutcome, ModalTargetLegality, SagaBloodMoonVerdict,
    ShroudVerdict, TargetRedirectError, TargetResolutionVerdict, activate_pw_loyalty_ability,
    apply_layer7c_counters, apply_layer7d_switch, check_hexproof_wave_u,
    check_protection_debt_wave_u, check_ward_wave_u, emblem_survives_board_wipe,
    evaluate_indestructible_removal, evaluate_saga_under_blood_moon, evaluate_wave_u_layers67,
    redirect_combat_damage_to_pw, redirect_single_target_cr115_7, resolve_spell_targets_cr608_2b,
    shroud_blocks_targeting, validate_modal_targets,
};
pub use g177_ring_counterspell_mutate_freeze::{
    CounterspellOutcome, CounterspellTargetKind, FreezeAndStunState, MutateComponentRecord,
    MutateLtbContext, MutateLtbEffectKind, MutateLtbReturnOutcome, RingTierSnapshot,
    TriggeredAnimationState, WaveVRingTracker, check_counterspell_ward_interaction,
    evaluate_counterspell_cr701_5, is_counterspell_target_valid, resolve_mutate_ltb_cr727_3c,
    validate_choose_two_mode_cast, validate_multi_mode_cast, validate_single_mode_cast,
};
pub use g178_incubate_offspring_clash_duel::{
    BelloAnimationOutcome, BelloPermanentSpec, ClashChoice, ClashOutcome, ClashPlayerInput,
    ControlRecord, DuelCommanderConfig, IncubateError, IncubatorTokenState, LifeLossHint,
    MutateNightmareShepherdOutcome, OffspringError, OffspringOutcome, RainbowLandState,
    TopCardVisibility, check_exiled_card_subtype, check_top_card_revealed, compute_life_loss_hint,
    count_ability_instances_triggered, duel_commander_config, evaluate_bello_effect, has_supertype,
    is_under_control, resolve_clash_cr701_23, resolve_mutate_god_eternal_tuck,
    resolve_mutate_nightmare_shepherd, resolve_offspring_cast, select_one_random_mode,
    sort_hand_deterministic, suggest_land_count, transfer_control,
};
pub use g179_aliases_targets_decks_triggers::{
    ChoiceAliasMap, DeckPrepError, DeckValidationSummary, DelayedDiesReturn,
    DelayedDiesReturnQueue, SourceIdentityVerdict, StepCheckpoint, TargetDefinitionMark,
    TargetValidationVerdict, TokenBatchError, TokenBatchKind, TokenBatchOutcome,
    UnconstrainedBounds, UnconstrainedParseError, activate_token_batch, auto_select_targets,
    filter_remaining_choices, find_card_in_deck, parse_unconstrained_value,
    prepare_and_validate_deck, remove_current_targets, validate_target_definition_marks,
    verify_ability_source_identity, verify_step_checkpoints, visible_name_matches_predicate,
};
pub use g180_combat_dice_types_effects::{
    AiControlHandover, CombatAttackerSpec, CombatCounterState, CombatModifierKind,
    CombatModifierOutcome, FaridehRollOutcome, InjectedEffectRegistry, PaymentFinalization,
    ReturnToHandOutcome, RuleTagSet, TurnProgressionStep, TypalCountOutcome,
    advance_to_postcombat_main, choose_ai_resolve_option, collect_legal_attackers, daxos_boost_pt,
    enumerate_target_combinations, evaluate_creature_type_count, evaluate_farideh_die_roll,
    finalize_spell_payment, resolve_combat_modifier, return_from_any_zone_to_hand,
    set_fully_includes,
};
pub use g181_factories_combos_state_lifecycle::{
    CustomCardSpec, ErrorAbilityGuard, ErrorAbilityVerdict, FactorySetupState, ImageNumberRecord,
    LifecycleError, LifecyclePhase, LoadedDeckConfig, ScenarioLifecycleHarness, StateCheckSnapshot,
    evaluate_ruffian_smasher_combat, resolve_daxos_and_vampire_gain, resolve_dragon_tribal_count,
    resolve_goblin_combo_count, resolve_pain_then_shock, resolve_triplets_lock,
    resolve_witness_recursion, run_lifecycle_batch, verify_image_number, verify_state_snapshot,
};
pub use g182_remaining_ledger_mechanics_aa::{
    BroodCastOutcome, CustomSpellSpec, EnergyError, ExpectedFailVerdict, PlayerEnergyRadState,
    RadTriggerResult, RunnerDiagnosticSummary, SpreeBounceOutcome, TokenContractPrep,
    TokenContractVerdict, WaveAAPlayerCounterKind, WhirlwindReductionOutcome,
    assert_possible_sets_equal, assert_token_contract, check_pair_equal, compute_whirlwind_cost,
    create_custom_spell_in_hand, prepare_token_contract, resolve_this_town_bounce,
    run_brood_of_cockroaches_contract, summarize_runner_results, verify_expected_failure,
};
pub use g183_facedown_zcc_partners_views::{
    CardViewProjection, CaseyCastMode, CaseyCastOutcome, CaseyCastSpec, DrawUntapComboState,
    DrawUntapOutcome, FaceDownCharacteristicsSummary, GameViewSnapshot, ManifestStateSummary,
    OriginalCardData, PartnerBoostOutcome, PartnerPairSpec, PlayableAbilityEntry,
    PlayableAbilityFilter, PreparedCardBatch, PsychatogActivationError, PsychatogState,
    TournamentMatchResult, TournamentStanding, ViewerPerspective, ZccObjectRecord,
    assert_face_down_characteristics, assert_face_down_manifest,
    assert_face_down_morph_image_number, assert_not_equals, assert_original_data,
    assert_playable_abilities, assert_psychatog_valid, assert_public_only_for_other_viewer,
    assert_token_or_card_image_number_from_list, cast_casey, check_game_view,
    check_one_partner_boost, inspect_face_down_characteristics, prepare_cards,
    prepare_zone_and_zcc, project_card_view, simulate_tournament,
};
pub use ids::{AbilityId, CardDefId, ObjectId, PlayerId, ZoneId};
pub use layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, EffectiveCharacteristics, Layer,
    PtSublayer, evaluate_layers,
};
pub use mana::{
    Color, ColorIdentity, ManaAutoPaymentPolicy, ManaCost, ManaError, ManaPool, ManaSymbol,
    ManaUnit,
};
pub use planeswalker::{
    EmblemDescriptor, EmblemRegistry, LoyaltyAbilitySpec, LoyaltyActivationContext,
    LoyaltyActivationError, LoyaltyChangeOutcome, PlaneswalkerState, PlaneswalkerZeroLoyaltySba,
    RULE_PLANESWALKER_ZERO_LOYALTY, apply_planeswalker_zero_loyalty_sbas,
    check_planeswalker_zero_loyalty_sbas,
};
pub use random_and_choices::{
    ChoiceAmountQueue, DEFAULT_DIE_ROLL_SEED, DayNightState, DieRollQueue, MAX_QUEUED_OVERRIDES,
};
pub use saga::{
    RULE_SAGA_SACRIFICE, SagaChapterTrigger, SagaSacrificeSba, SagaState,
    apply_saga_sacrifice_sbas, check_saga_sacrifice_sbas,
};
pub use stack::{Stack, StackItem, StackItemKind};
pub use state::{
    CounterKind, DestroyReason, FormatRules, GameState, LETHAL_POISON_COUNTERS, LegendEntry,
    LegendRuleSba, LibraryDrawState, LossReason, PermanentState, PlayerState, PlayerStatus,
    SbaAction, TapState, TokenCeaseSba,
};
pub use triggers::{
    PendingTrigger, ReplacementEffect, ReplacementEvent, ReplacementKind, ReplacementOutcome,
    ReplacementState, TriggerTiming, TriggeredEntry, apply_commander_hand_or_library_replacement,
    apply_replacement, push_triggers_apnap, queue_triggers_apnap,
};
pub use turn::{
    BeginningStep, CombatStep, EndingStep, Phase, PriorityOutcome, PriorityState, StepOrPhase,
    TurnOrder, TurnOrderError,
};
pub use zones::{ZoneContents, ZoneKind};
