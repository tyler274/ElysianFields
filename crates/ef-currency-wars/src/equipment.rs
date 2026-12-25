//! Symmetric two-component equipment synthesis and slot limits.

use serde::{Deserialize, Serialize};

/// Maximum number of synthesized equipment items any single unit may hold.
pub const MAX_EQUIPMENT_SLOTS: usize = 3;

/// Base crafting components combined in unordered pairs to forge equipment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EquipmentComponent {
    /// Offensive star-power amplifier.
    StarlightCore,
    /// Defensive plating shard.
    AmberPlate,
    /// Speed and pursuit quill.
    HuntFeather,
    /// Disruption and shred focus crystal.
    VoidPrism,
    /// High-variance fortune die.
    ElationDie,
    /// Energy and cadence resonator.
    HarmonicTuningFork,
}

impl EquipmentComponent {
    /// Canonical list of all six base components.
    pub const ALL: [Self; 6] = [
        Self::StarlightCore,
        Self::AmberPlate,
        Self::HuntFeather,
        Self::VoidPrism,
        Self::ElationDie,
        Self::HarmonicTuningFork,
    ];
}

/// Completed gear forged from exactly two base components.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynthesizedEquipment {
    /// Stable recipe identifier.
    pub id: String,
    /// Display name of the synthesized item.
    pub name: String,
    /// Canonicalized pair of source components (`components[0] <= components[1]`).
    pub components: [EquipmentComponent; 2],
    /// Concise combat rule summary for UI and ledger display.
    pub effect_summary: String,
}

/// Combines any two [`EquipmentComponent`]s using a strictly symmetric recipe table.
///
/// For all pairs `(a, b)`, `synthesize(a, b) == synthesize(b, a)`.
#[must_use]
pub fn synthesize(a: EquipmentComponent, b: EquipmentComponent) -> SynthesizedEquipment {
    use EquipmentComponent::{
        AmberPlate, ElationDie, HarmonicTuningFork, HuntFeather, StarlightCore, VoidPrism,
    };

    let (first, second) = if a <= b { (a, b) } else { (b, a) };

    let (id, name, effect_summary) = match (first, second) {
        (StarlightCore, StarlightCore) => (
            "supernova_catalyst",
            "Supernova Catalyst",
            "Greatly amplifies attack scaling and burst crit output.",
        ),
        (StarlightCore, AmberPlate) => (
            "radiant_aegis",
            "Radiant Aegis",
            "Grants an opening barrier proportional to offensive power.",
        ),
        (StarlightCore, HuntFeather) => (
            "comet_lance",
            "Comet Lance",
            "Accelerates action gauge and boosts single-target strike damage.",
        ),
        (StarlightCore, VoidPrism) => (
            "event_horizon_lens",
            "Event Horizon Lens",
            "Converts bonus attack power into defense-shredding blasts.",
        ),
        (StarlightCore, ElationDie) => (
            "starborn_gambit",
            "Starborn Gambit",
            "Triggers high-variance bonus strikes on critical hits.",
        ),
        (StarlightCore, HarmonicTuningFork) => (
            "astral_crescendo",
            "Astral Crescendo",
            "Restores energy on skill cast while raising skill potency.",
        ),
        (AmberPlate, AmberPlate) => (
            "citadel_bulwark",
            "Citadel Bulwark",
            "Substantially raises maximum health and reduces incoming damage.",
        ),
        (AmberPlate, HuntFeather) => (
            "vanguard_pinion",
            "Vanguard Pinion",
            "Grants early turn priority alongside durable guarding stats.",
        ),
        (AmberPlate, VoidPrism) => (
            "null_bastion",
            "Null Bastion",
            "Reflects disruption back onto attackers when shields absorb hits.",
        ),
        (AmberPlate, ElationDie) => (
            "gilded_carapace",
            "Gilded Carapace",
            "Periodically generates bonus shields or stray gold on hit.",
        ),
        (AmberPlate, HarmonicTuningFork) => (
            "sanctuary_chime",
            "Sanctuary Chime",
            "Emits a restorative pulse whenever the wearer takes heavy damage.",
        ),
        (HuntFeather, HuntFeather) => (
            "gale_reaver",
            "Gale Reaver",
            "Stacks escalating speed and follow-up strike frequency.",
        ),
        (HuntFeather, VoidPrism) => (
            "rift_arrow",
            "Rift Arrow",
            "Ignores a portion of target toughness on rapid strikes.",
        ),
        (HuntFeather, ElationDie) => (
            "trickshot_quiver",
            "Trickshot Quiver",
            "Launches extra low-cost ricochet shots with random debuffs.",
        ),
        (HuntFeather, HarmonicTuningFork) => (
            "cadence_spur",
            "Cadence Spur",
            "Pulls adjacent allies slightly forward whenever the wearer acts.",
        ),
        (VoidPrism, VoidPrism) => (
            "abyssal_monolith",
            "Abyssal Monolith",
            "Amplifies all damage-over-time and vulnerability stacks on hit.",
        ),
        (VoidPrism, ElationDie) => (
            "paradox_cube",
            "Paradox Cube",
            "Applies a randomized elemental rupture effect each turn.",
        ),
        (VoidPrism, HarmonicTuningFork) => (
            "dissonance_choir",
            "Dissonance Choir",
            "Spreads active debuffs to nearby foes upon ultimate cast.",
        ),
        (ElationDie, ElationDie) => (
            "jackpot_tesseract",
            "Jackpot Tesseract",
            "Dramatically boosts lucky bonus triggers and gold-on-kill odds.",
        ),
        (ElationDie, HarmonicTuningFork) => (
            "jester_metronome",
            "Jester Metronome",
            "Randomizes buff intensity while surging team energy gain.",
        ),
        (HarmonicTuningFork, HarmonicTuningFork) => (
            "symphony_conductor",
            "Symphony Conductor",
            "Accelerates ultimate charge and amplifies squad-wide aura buffs.",
        ),
        // All remaining combinations are unreachable because `(first, second)` is sorted.
        (AmberPlate, StarlightCore)
        | (HuntFeather, StarlightCore | AmberPlate)
        | (VoidPrism, StarlightCore | AmberPlate | HuntFeather)
        | (ElationDie, StarlightCore | AmberPlate | HuntFeather | VoidPrism)
        | (HarmonicTuningFork, StarlightCore | AmberPlate | HuntFeather | VoidPrism | ElationDie) =>
        {
            unreachable!("components are canonicalized with first <= second")
        }
    };

    SynthesizedEquipment {
        id: id.to_owned(),
        name: name.to_owned(),
        components: [first, second],
        effect_summary: effect_summary.to_owned(),
    }
}
