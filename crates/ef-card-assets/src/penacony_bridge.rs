//! Bridge from the 246-card (247-face) Penacony Allied-Pair Commander Draft Set
//! (`ef_hsr_sets::penacony_full`) into `ef-card-assets` [`CardAssetInput`] records.

use ef_hsr_sets::CardRarity;
use ef_hsr_sets::penacony_full::{PenaconyCardRecord, Summon3dArchetype, penacony_full_set};

use crate::types::{CardAssetInput, SummonProxyKind};

/// Canonical non-cloned narrator fallback voice identifier used on cloned character
/// voice cues from the Penacony descriptor table.
///
/// Under `DistributionProfile::Commercial`, `ef_asset_pipeline::audio_graph::validate_audio_graph`
/// requires `fallback_voice_id` to resolve to an existing non-cloned, commercially-cleared stem
/// inside the validated stem graph. Because `ef_card_assets::gen_audio::build_audio_graph` emits
/// cloned voice stems without synthesizing a separate fallback stem, Penacony cards carrying
/// `voice_actor_cue_id` fail closed under `Commercial` until a cleared fallback stem is wired,
/// while passing cleanly under `NonCommercial`.
pub const DEFAULT_FALLBACK_VOICE_ID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Maps a Penacony [`Summon3dArchetype`] to the corresponding [`SummonProxyKind`].
#[must_use]
pub const fn map_summon_archetype(arch: Summon3dArchetype) -> SummonProxyKind {
    match arch {
        Summon3dArchetype::CardSlabOnly => SummonProxyKind::SlabOnly,
        Summon3dArchetype::HumanoidHologram => SummonProxyKind::HumanoidHologram,
        Summon3dArchetype::BossAvatar => SummonProxyKind::BossAvatar,
        Summon3dArchetype::RelicProp => SummonProxyKind::RelicProp,
        Summon3dArchetype::DreamscapeVfx => SummonProxyKind::DreamscapeVfx,
    }
}

/// Converts a single [`PenaconyCardRecord`] into a [`CardAssetInput`], preserving all
/// authored 2D/3D/audio descriptor fields and marking authored character voice cues as
/// cloned voices with [`DEFAULT_FALLBACK_VOICE_ID`].
#[must_use]
pub fn penacony_record_to_asset_input(record: &PenaconyCardRecord) -> CardAssetInput {
    let has_voice_cue = record
        .assets
        .voice_actor_cue_id
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());

    CardAssetInput {
        spec: record.spec.clone(),
        collector_number: record.assets.collector_number.clone(),
        palette_rgb: record.assets.art_palette_hex,
        back_face_name: record.assets.back_face_name.clone(),
        summon_kind: map_summon_archetype(record.assets.summon_3d_archetype),
        hosiery_preset_key: record.assets.hosiery_preset_key.clone(),
        vfx_preset_key: record.assets.vfx_preset_key.clone(),
        audio_sfx_profile: record.assets.audio_sfx_profile.clone(),
        voice_cue_id: record.assets.voice_actor_cue_id.clone(),
        cloned_voice: has_voice_cue,
        fallback_voice_id: has_voice_cue.then(|| DEFAULT_FALLBACK_VOICE_ID.to_owned()),
        ost_stem_id: record.assets.ost_stem_id.clone(),
    }
}

/// Returns [`CardAssetInput`] records for all 246 unique cards in the Penacony (`PEN`) set.
#[must_use]
pub fn penacony_asset_inputs() -> Vec<CardAssetInput> {
    penacony_full_set()
        .iter()
        .map(penacony_record_to_asset_input)
        .collect()
}

/// Returns [`CardAssetInput`] records for the 16 Mythic cards in the Penacony (`PEN`) set.
#[must_use]
pub fn penacony_mythic_asset_inputs() -> Vec<CardAssetInput> {
    penacony_full_set()
        .iter()
        .filter(|record| record.spec.rarity == CardRarity::Mythic)
        .map(penacony_record_to_asset_input)
        .collect()
}

#[cfg(test)]
mod tests {
    use ef_asset_pipeline::{DistributionProfile, validate_audio_graph};
    use ef_hsr_sets::penacony_full::{PENACONY_SET_SIZE, Summon3dArchetype, penacony_full_set};

    use super::{
        DEFAULT_FALLBACK_VOICE_ID, map_summon_archetype, penacony_asset_inputs,
        penacony_mythic_asset_inputs, penacony_record_to_asset_input,
    };
    use crate::gen_audio::build_audio_graph;
    use crate::types::SummonProxyKind;

    #[test]
    fn maps_all_summon_archetypes_one_to_one() {
        assert_eq!(
            map_summon_archetype(Summon3dArchetype::CardSlabOnly),
            SummonProxyKind::SlabOnly
        );
        assert_eq!(
            map_summon_archetype(Summon3dArchetype::HumanoidHologram),
            SummonProxyKind::HumanoidHologram
        );
        assert_eq!(
            map_summon_archetype(Summon3dArchetype::BossAvatar),
            SummonProxyKind::BossAvatar
        );
        assert_eq!(
            map_summon_archetype(Summon3dArchetype::RelicProp),
            SummonProxyKind::RelicProp
        );
        assert_eq!(
            map_summon_archetype(Summon3dArchetype::DreamscapeVfx),
            SummonProxyKind::DreamscapeVfx
        );
    }

    #[test]
    fn penacony_inputs_preserve_counts_and_descriptor_fields() {
        let all_inputs = penacony_asset_inputs();
        assert_eq!(all_inputs.len(), PENACONY_SET_SIZE);

        let mythics = penacony_mythic_asset_inputs();
        assert_eq!(mythics.len(), 16);

        let full = penacony_full_set();
        let firefly_rec = full
            .iter()
            .find(|r| r.spec.name == "Stellaron Hunter Firefly")
            .expect("Firefly DFC present");
        let firefly = penacony_record_to_asset_input(firefly_rec);

        assert_eq!(
            firefly.collector_number,
            firefly_rec.assets.collector_number
        );
        assert_eq!(firefly.palette_rgb, firefly_rec.assets.art_palette_hex);
        assert_eq!(
            firefly.back_face_name.as_deref(),
            Some("Stellaron Hunter SAM")
        );
        assert_eq!(
            firefly.summon_kind,
            map_summon_archetype(firefly_rec.assets.summon_3d_archetype)
        );
        assert_eq!(
            firefly.hosiery_preset_key,
            firefly_rec.assets.hosiery_preset_key
        );
        assert_eq!(firefly.vfx_preset_key, firefly_rec.assets.vfx_preset_key);
        assert_eq!(
            firefly.audio_sfx_profile,
            firefly_rec.assets.audio_sfx_profile
        );
        assert_eq!(firefly.voice_cue_id, firefly_rec.assets.voice_actor_cue_id);
        assert!(firefly.cloned_voice);
        assert_eq!(
            firefly.fallback_voice_id.as_deref(),
            Some(DEFAULT_FALLBACK_VOICE_ID)
        );
        assert_eq!(firefly.ost_stem_id, firefly_rec.assets.ost_stem_id);
    }

    #[test]
    fn penacony_cloned_voices_pass_non_commercial_and_fail_closed_commercial() {
        let mythics = penacony_mythic_asset_inputs();
        let (stems, edges) = build_audio_graph("pen", &mythics, 24_000, 250);

        let non_comm = validate_audio_graph(&stems, &edges, DistributionProfile::NonCommercial);
        assert!(
            non_comm.passed,
            "expected NonCommercial audio validation pass: {:?}",
            non_comm.issues
        );

        let comm = validate_audio_graph(&stems, &edges, DistributionProfile::Commercial);
        assert!(
            !comm.passed,
            "expected Commercial audio gate to fail closed without emitted fallback stems"
        );
        assert!(!comm.blocked_commercial_stems.is_empty());
    }
}
