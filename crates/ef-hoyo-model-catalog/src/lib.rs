#![forbid(unsafe_code)]
//! Pure-Rust PMX 2.0/2.1 binary parser, offline Phoshco HoYoverse model
//! catalog indexer, CJK/EN material and rig semantic classifier, and pure-data
//! Bevy `SkinnedMesh` / `avian3d` rig blueprint converter.

pub mod bevy_bridge;
pub mod catalog;
pub mod classifier;
pub mod pmx;

pub use bevy_bridge::{
    AvianColliderBlueprint, AvianPhysicsBlueprint, AvianSpringJointBlueprint, BevyRigBlueprint,
    BlueprintError, BlueprintOptions, BoneBlueprint, ColliderShapeBlueprint, CoordinateSpace,
    SdefVertexParams, SkeletonBlueprint, SkinnedMeshBlueprint, SubmeshSlot, build_rig_blueprint,
    build_rig_blueprint_with_options,
};
pub use catalog::{
    BENCHMARK_SEMANTIC_TAGS, CatalogEntry, CatalogError, CatalogIndexOptions, CatalogSummary,
    CrossGameBenchmarkReport, CrossGameBenchmarkTotals, DEFAULT_MIRROR_ROOT, FranchiseBenchmark,
    FranchiseMirrorStatus, GameId, HoyoverseCatalogIndex, RawPhoshcoCharacter, ResolvedAsset,
    SemanticTagStats, benchmark_mirror, benchmark_mirror_with_limit, index_mirror,
    normalize_viewer_slug, parse_catalog_json, relaxed_search_key, semantic_tag_key, sha256_bytes,
    sha256_file,
};
pub use classifier::{
    ClassifiedBone, ClassifiedMaterial, ClassifiedRigidBody, ColliderProxy, GarterStrapAttachment,
    JiggleBoneGroup, JiggleSide, RigPhysicsExtraction, SemanticTag, SkindentationZone, SpringChain,
    classify_bone, classify_material, classify_rigid_body, extract_rig_physics,
};
pub use pmx::{
    AngleLimits, BoneFlags, BoneIk, BoneInherit, BoneTail, DisplayFrame, DisplayFrameItem,
    DrawFlags, IkLink, Joint, JointKind, LocalAxis, Material, MaterialMorphOffset, Morph,
    MorphOffset, MorphPanel, PmxError, PmxGlobals, PmxHeader, PmxLimits, PmxModel, PmxSummary,
    RigidBody, RigidBodyMode, RigidBodyShape, SphereMode, TextEncoding, ToonMode, Vertex,
    WeightDeform, parse_pmx, parse_pmx_with_limits,
};
