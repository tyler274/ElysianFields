use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use ef_asset_pipeline::mesh_rig::{GltfVrmAssetSpec, LodBudget, validate_mesh_rig};
use ef_rig_anim::{
    AnimationClip, AnimationKeyframe, BlendTreeNode, BoneDef, BoneTrack, HumanoidBone,
    HumanoidSkeleton, Quat, RetargetConfig, RigAnimError, TransformPose, Vec3,
    build_stage3d_beat_clip, build_stage3d_beat_clip_from_entry, evaluate_blend_tree,
    extract_cloth_collider_capsules, retarget_clip, sample_clip,
};
use ef_stage3d_core::{BeatEntry, BeatKind, CameraShot, Mood, Pace, StageZone, VocalFx};

const EPS: f32 = 1.0e-4;

fn approx_eq(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

fn identity_4x4() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn sample_beat(mood: Mood, pace: Pace, nv_tags: Vec<String>) -> BeatEntry {
    BeatEntry {
        audio_cue_id: "cue_001".to_owned(),
        chapter_id: "ch_01".to_owned(),
        scene_id: "sc_01".to_owned(),
        speaker: "hero".to_owned(),
        is_frame_narrator: false,
        kind: BeatKind::Dialogue,
        stage_zone: StageZone::Center,
        stereo_pan: 0.0,
        camera_shot: CameraShot::CloseupDialogue,
        lighting_mood: "neutral".to_owned(),
        mood,
        intensity: 2,
        pace,
        pause_ms: 120,
        nv_tags,
        facial_expression: "expressive".to_owned(),
        blendshape_hint: BTreeMap::new(),
        vocal_fx: VocalFx::None,
        text: "Steady now.".to_owned(),
        omnivoice_performance_text: None,
        qwen_performance_text: None,
        qwen_instruct: None,
    }
}

fn walk_clip_for_tall_rig() -> AnimationClip {
    let tall = HumanoidSkeleton::standard_vrm_skeleton(1.80);
    let rest = tall.rest_local_map();
    let hip_rest = rest[&HumanoidBone::Hips].translation;
    let l_thigh_rest = rest[&HumanoidBone::LeftUpperLeg].translation;
    let r_arm_rest = rest[&HumanoidBone::RightUpperArm].translation;

    // Deliberately slightly unnormalized quaternions verify retargeter normalization.
    let q_yaw_mid = Quat::from_axis_angle(Vec3::UNIT_Y, FRAC_PI_4 * 0.5);
    let q_yaw_end = Quat::new(
        0.0,
        (FRAC_PI_4 * 0.5).sin() * 1.15,
        0.0,
        (FRAC_PI_4 * 0.5).cos() * 1.15,
    );

    AnimationClip {
        name: "tall_walk_forward".to_owned(),
        duration_secs: 2.0,
        looping: true,
        tracks: vec![
            BoneTrack {
                bone: HumanoidBone::Hips,
                keyframes: vec![
                    AnimationKeyframe {
                        time_secs: 0.0,
                        local_pose: TransformPose::new(hip_rest, Quat::IDENTITY, Vec3::ONE),
                    },
                    AnimationKeyframe {
                        time_secs: 1.0,
                        local_pose: TransformPose::new(
                            hip_rest.add(Vec3::new(0.0, 0.04, 1.2)),
                            q_yaw_mid,
                            Vec3::ONE,
                        ),
                    },
                    AnimationKeyframe {
                        time_secs: 2.0,
                        local_pose: TransformPose::new(
                            hip_rest.add(Vec3::new(0.2, 0.0, 2.0)),
                            q_yaw_end,
                            Vec3::ONE,
                        ),
                    },
                ],
            },
            BoneTrack {
                bone: HumanoidBone::LeftUpperLeg,
                keyframes: vec![
                    AnimationKeyframe {
                        time_secs: 0.0,
                        local_pose: TransformPose::new(
                            l_thigh_rest,
                            Quat::from_axis_angle(Vec3::UNIT_X, -0.35),
                            Vec3::ONE,
                        ),
                    },
                    AnimationKeyframe {
                        time_secs: 1.0,
                        local_pose: TransformPose::new(
                            l_thigh_rest,
                            Quat::from_axis_angle(Vec3::UNIT_X, 0.35),
                            Vec3::ONE,
                        ),
                    },
                    AnimationKeyframe {
                        time_secs: 2.0,
                        local_pose: TransformPose::new(
                            l_thigh_rest,
                            Quat::from_axis_angle(Vec3::UNIT_X, -0.35),
                            Vec3::ONE,
                        ),
                    },
                ],
            },
            BoneTrack {
                bone: HumanoidBone::RightUpperArm,
                keyframes: vec![
                    AnimationKeyframe {
                        time_secs: 0.0,
                        local_pose: TransformPose::new(r_arm_rest, Quat::IDENTITY, Vec3::ONE),
                    },
                    AnimationKeyframe {
                        time_secs: 2.0,
                        local_pose: TransformPose::new(
                            r_arm_rest,
                            Quat::from_axis_angle(Vec3::UNIT_X, 0.5),
                            Vec3::ONE,
                        ),
                    },
                ],
            },
        ],
    }
}

#[test]
fn skeleton_19_bone_fk_and_asset_bridge() {
    let skel = HumanoidSkeleton::standard_vrm_skeleton(1.80);
    assert_eq!(skel.bones.len(), 19);
    skel.validate()
        .expect("standard 19-bone skeleton must be valid");

    let props = skel.proportions();
    assert!(approx_eq(props.total_height, 1.80, 1.0e-3));
    assert!(props.hip_height > 0.8 && props.hip_height < 1.1);
    assert!(props.leg_length > 0.7 && props.leg_length < 1.0);
    assert!(props.shoulder_width > 0.3 && props.shoulder_width < 0.5);

    // Ensure bone names and humanoid slot mapping bridge cleanly into ef-asset-pipeline.
    let asset_bones = skel.to_asset_bone_defs();
    assert_eq!(asset_bones.len(), 19);
    assert_eq!(
        asset_bones
            .iter()
            .find(|b| b.name == "left_upper_leg")
            .and_then(|b| b.humanoid_slot),
        Some(ef_asset_pipeline::mesh_rig::HumanoidSlot::LeftUpperLeg)
    );
    let ibms = vec![identity_4x4(); asset_bones.len()];
    let report = validate_mesh_rig(
        &GltfVrmAssetSpec {
            asset_id: "rig_smoke".to_owned(),
            meshes: Vec::new(),
            vertex_count: 100,
            triangle_count: 50,
            bones: asset_bones,
            skin_samples: Vec::new(),
            inverse_bind_matrices: ibms,
            material_refs: Vec::new(),
            morph_targets: Vec::new(),
        },
        &LodBudget::default(),
    );
    assert!(report.passed, "unexpected rig issues: {:?}", report.issues);

    // Rotate LeftUpperArm +90 deg around Z and confirm LeftHand swings upward along +Y.
    let rest_world = skel
        .compute_world_poses(&BTreeMap::new())
        .expect("rest FK should succeed");
    let mut locals = BTreeMap::new();
    let arm_rest = skel.rest_local_map()[&HumanoidBone::LeftUpperArm];
    locals.insert(
        HumanoidBone::LeftUpperArm,
        TransformPose::new(
            arm_rest.translation,
            Quat::from_axis_angle(Vec3::UNIT_Z, FRAC_PI_2),
            Vec3::ONE,
        ),
    );
    let posed_world = skel
        .compute_world_poses(&locals)
        .expect("posed FK should succeed");

    let rest_arm_len = rest_world[&HumanoidBone::LeftHand].translation.x
        - rest_world[&HumanoidBone::LeftUpperArm].translation.x;
    let hand_delta = posed_world[&HumanoidBone::LeftHand]
        .translation
        .sub(posed_world[&HumanoidBone::LeftUpperArm].translation);
    assert!(approx_eq(hand_delta.x, 0.0, EPS));
    assert!(approx_eq(hand_delta.y, rest_arm_len, EPS));
    assert!(approx_eq(hand_delta.z, 0.0, EPS));
}

#[test]
fn skeleton_validation_rejects_cycles_duplicates_and_unknown_parents() {
    let empty = HumanoidSkeleton {
        name: "empty".to_owned(),
        bones: Vec::new(),
    };
    assert_eq!(empty.validate(), Err(RigAnimError::EmptySkeleton));

    let dup = HumanoidSkeleton {
        name: "dup".to_owned(),
        bones: vec![
            BoneDef {
                slot: HumanoidBone::Hips,
                parent: None,
                rest_local_pose: TransformPose::IDENTITY,
            },
            BoneDef {
                slot: HumanoidBone::Hips,
                parent: None,
                rest_local_pose: TransformPose::IDENTITY,
            },
        ],
    };
    assert_eq!(
        dup.validate(),
        Err(RigAnimError::DuplicateBone(HumanoidBone::Hips))
    );

    let unknown = HumanoidSkeleton {
        name: "unknown".to_owned(),
        bones: vec![BoneDef {
            slot: HumanoidBone::Spine,
            parent: Some(HumanoidBone::Hips),
            rest_local_pose: TransformPose::IDENTITY,
        }],
    };
    assert_eq!(
        unknown.validate(),
        Err(RigAnimError::UnknownParent {
            bone: HumanoidBone::Spine,
            parent: HumanoidBone::Hips,
        })
    );

    let cycle = HumanoidSkeleton {
        name: "cycle".to_owned(),
        bones: vec![
            BoneDef {
                slot: HumanoidBone::Hips,
                parent: Some(HumanoidBone::Chest),
                rest_local_pose: TransformPose::IDENTITY,
            },
            BoneDef {
                slot: HumanoidBone::Spine,
                parent: Some(HumanoidBone::Hips),
                rest_local_pose: TransformPose::IDENTITY,
            },
            BoneDef {
                slot: HumanoidBone::Chest,
                parent: Some(HumanoidBone::Spine),
                rest_local_pose: TransformPose::IDENTITY,
            },
        ],
    };
    assert!(matches!(
        cycle.validate(),
        Err(RigAnimError::CycleDetected(_))
    ));
}

#[test]
fn retarget_tall_to_petite_scales_hips_preserves_unit_quats_and_extracts_root_motion() {
    let tall = HumanoidSkeleton::standard_vrm_skeleton(1.80);
    let petite = HumanoidSkeleton::standard_vrm_skeleton(1.52);
    let clip = walk_clip_for_tall_rig();

    let result = retarget_clip(
        &tall,
        &petite,
        &clip,
        &RetargetConfig {
            extract_root_motion: true,
            clamp_floor_y: true,
        },
    )
    .expect("retarget must succeed");

    let expected_ratio = petite.proportions().hip_height / tall.proportions().hip_height;
    assert!(approx_eq(expected_ratio, 1.52 / 1.80, 1.0e-5));
    assert!(approx_eq(result.hip_scale_ratio, expected_ratio, 1.0e-6));
    assert!(
        result.max_quat_norm_err < EPS,
        "max_quat_norm_err={}",
        result.max_quat_norm_err
    );

    // Every emitted quaternion across all tracks must remain unit-length.
    for track in &result.clip.tracks {
        for kf in &track.keyframes {
            assert!((kf.local_pose.rotation.norm() - 1.0).abs() < EPS);
        }
    }

    // Root motion reflects tall->petite scaled horizontal displacement and yaw.
    assert!(approx_eq(
        result.root_motion.total_translation.x,
        0.2 * expected_ratio,
        EPS
    ));
    assert!(approx_eq(
        result.root_motion.total_translation.z,
        2.0 * expected_ratio,
        EPS
    ));
    assert!(approx_eq(result.root_motion.yaw_radians, FRAC_PI_4, 1.0e-3));
    assert!(result.root_motion.max_speed_mps > 0.9);

    // With extract_root_motion=true, output Hips XZ stays pinned to keyframe 0.
    let hips = result
        .clip
        .tracks
        .iter()
        .find(|t| t.bone == HumanoidBone::Hips)
        .expect("hips track missing");
    let first_x = hips.keyframes[0].local_pose.translation.x;
    let first_z = hips.keyframes[0].local_pose.translation.z;
    for kf in &hips.keyframes {
        assert!(approx_eq(kf.local_pose.translation.x, first_x, EPS));
        assert!(approx_eq(kf.local_pose.translation.z, first_z, EPS));
    }

    // Non-root bone translation matches petite rest offset exactly.
    let l_thigh = result
        .clip
        .tracks
        .iter()
        .find(|t| t.bone == HumanoidBone::LeftUpperLeg)
        .expect("left upper leg track missing");
    let petite_thigh_rest = petite.rest_local_map()[&HumanoidBone::LeftUpperLeg].translation;
    for kf in &l_thigh.keyframes {
        assert!(
            kf.local_pose.translation.sub(petite_thigh_rest).length() < EPS,
            "limb offset drifted during retarget"
        );
    }
}

#[test]
fn retarget_floor_clamp_prevents_below_floor_feet() {
    let rig = HumanoidSkeleton::standard_vrm_skeleton(1.65);
    let hip_rest = rig.rest_local_map()[&HumanoidBone::Hips].translation;
    let clip = AnimationClip {
        name: "crouch_through_floor".to_owned(),
        duration_secs: 1.0,
        looping: false,
        tracks: vec![BoneTrack {
            bone: HumanoidBone::Hips,
            keyframes: vec![AnimationKeyframe {
                time_secs: 0.0,
                local_pose: TransformPose::new(
                    hip_rest.sub(Vec3::new(0.0, 0.30, 0.0)),
                    Quat::IDENTITY,
                    Vec3::ONE,
                ),
            }],
        }],
    };

    let out = retarget_clip(
        &rig,
        &rig,
        &clip,
        &RetargetConfig {
            extract_root_motion: false,
            clamp_floor_y: true,
        },
    )
    .expect("floor clamp retarget should succeed");
    let frame = sample_clip(&out.clip, 0.0);
    let world = rig
        .compute_world_poses(&frame.poses)
        .expect("FK should succeed");
    assert!(world[&HumanoidBone::LeftFoot].translation.y >= -EPS);
    assert!(world[&HumanoidBone::RightFoot].translation.y >= -EPS);
}

#[test]
fn blend_tree_lerp_and_upper_body_mask_are_deterministic() {
    let walk = walk_clip_for_tall_rig();
    let wave = build_stage3d_beat_clip("wave");
    let nod = build_stage3d_beat_clip("nod");

    let tree = BlendTreeNode::UpperBodyMask {
        base: Box::new(BlendTreeNode::Lerp1D {
            a: Box::new(BlendTreeNode::ClipSample {
                clip: walk.clone(),
                time_secs: 0.0,
            }),
            b: Box::new(BlendTreeNode::ClipSample {
                clip: walk.clone(),
                time_secs: 1.0,
            }),
            alpha: 0.5,
        }),
        overlay: Box::new(BlendTreeNode::Lerp1D {
            a: Box::new(BlendTreeNode::ClipSample {
                clip: wave,
                time_secs: 0.35,
            }),
            b: Box::new(BlendTreeNode::ClipSample {
                clip: nod,
                time_secs: 0.35,
            }),
            alpha: 0.25,
        }),
        weight: 1.0,
    };

    let f1 = evaluate_blend_tree(&tree);
    let f2 = evaluate_blend_tree(&tree);
    assert_eq!(f1, f2, "blend tree evaluation must be deterministic");

    // Lower body matches base Lerp1D exactly.
    let base_only = evaluate_blend_tree(&BlendTreeNode::Lerp1D {
        a: Box::new(BlendTreeNode::ClipSample {
            clip: walk.clone(),
            time_secs: 0.0,
        }),
        b: Box::new(BlendTreeNode::ClipSample {
            clip: walk,
            time_secs: 1.0,
        }),
        alpha: 0.5,
    });
    assert_eq!(
        f1.get(HumanoidBone::Hips),
        base_only.get(HumanoidBone::Hips)
    );
    assert_eq!(
        f1.get(HumanoidBone::LeftUpperLeg),
        base_only.get(HumanoidBone::LeftUpperLeg)
    );
    // Upper-body bone receives overlay rotation while remaining unit-length.
    assert_ne!(
        f1.get(HumanoidBone::RightUpperArm).rotation,
        base_only.get(HumanoidBone::RightUpperArm).rotation
    );
    for pose in f1.poses.values() {
        assert!((pose.rotation.norm() - 1.0).abs() < EPS);
    }
}

#[test]
fn cloth_collider_capsules_export_valid_sim_capsules() {
    let skel = HumanoidSkeleton::standard_vrm_skeleton(1.70);
    let world = skel
        .compute_world_poses(&BTreeMap::new())
        .expect("FK should succeed");
    let capsules = extract_cloth_collider_capsules(&skel, &world);
    assert_eq!(capsules.len(), 8);

    let bones: Vec<HumanoidBone> = capsules.iter().map(|c| c.bone).collect();
    for expected in [
        HumanoidBone::Hips,
        HumanoidBone::Spine,
        HumanoidBone::Chest,
        HumanoidBone::Head,
        HumanoidBone::LeftUpperLeg,
        HumanoidBone::LeftLowerLeg,
        HumanoidBone::RightUpperLeg,
        HumanoidBone::RightLowerLeg,
    ] {
        assert!(
            bones.contains(&expected),
            "missing capsule for {expected:?}"
        );
    }

    for cap in capsules {
        assert!(cap.radius > 0.0 && cap.radius.is_finite());
        cap.to_sim_capsule()
            .validate()
            .expect("exported capsule must satisfy ef-cloth-hair-sim validation");
    }
}

#[test]
fn stage3d_beat_clip_builder_and_typed_adapter() {
    for gesture in [
        "idle",
        "nod",
        "shake_head",
        "wave",
        "point",
        "bow",
        "shrug",
        "think",
        "gasp",
        "cheer",
        "unknown_cue",
    ] {
        let clip = build_stage3d_beat_clip(gesture);
        assert!(clip.duration_secs > 0.0);
        assert!(!clip.tracks.is_empty());
        for track in &clip.tracks {
            for kf in &track.keyframes {
                assert!(kf.local_pose.is_finite());
                assert!((kf.local_pose.rotation.norm() - 1.0).abs() < EPS);
            }
        }
    }

    let beat = sample_beat(Mood::Joy, Pace::Fast, vec!["[laugh]".to_owned()]);
    let typed_clip = build_stage3d_beat_clip_from_entry(&beat);
    assert_eq!(typed_clip.name, "stage3d_cheer");
    assert!(approx_eq(typed_clip.duration_secs, 0.65, EPS));
    assert!(
        typed_clip
            .tracks
            .iter()
            .any(|t| t.bone == HumanoidBone::Head),
        "typed Stage3D adapter should inject Head posture track"
    );
}

#[test]
fn serde_json_round_trip() {
    let tall = HumanoidSkeleton::standard_vrm_skeleton(1.80);
    let petite = HumanoidSkeleton::standard_vrm_skeleton(1.52);
    let clip = walk_clip_for_tall_rig();
    let result = retarget_clip(&tall, &petite, &clip, &RetargetConfig::default())
        .expect("retarget should succeed");
    let world = petite
        .compute_world_poses(&BTreeMap::new())
        .expect("FK should succeed");
    let capsules = extract_cloth_collider_capsules(&petite, &world);
    let tree = BlendTreeNode::UpperBodyMask {
        base: Box::new(BlendTreeNode::ClipSample {
            clip: result.clip.clone(),
            time_secs: 0.25,
        }),
        overlay: Box::new(BlendTreeNode::ClipSample {
            clip: build_stage3d_beat_clip("nod"),
            time_secs: 0.35,
        }),
        weight: 0.75,
    };

    let skel_json = serde_json::to_string(&petite).expect("serialize skeleton");
    assert_eq!(
        serde_json::from_str::<HumanoidSkeleton>(&skel_json).expect("deserialize skeleton"),
        petite
    );

    let res_json = serde_json::to_string(&result).expect("serialize retarget result");
    assert_eq!(
        serde_json::from_str::<ef_rig_anim::RetargetedClipResult>(&res_json)
            .expect("deserialize retarget result"),
        result
    );

    let tree_json = serde_json::to_string(&tree).expect("serialize blend tree");
    assert_eq!(
        serde_json::from_str::<BlendTreeNode>(&tree_json).expect("deserialize blend tree"),
        tree
    );

    let caps_json = serde_json::to_string(&capsules).expect("serialize capsules");
    assert_eq!(
        serde_json::from_str::<Vec<ef_rig_anim::BodyColliderCapsule>>(&caps_json)
            .expect("deserialize capsules"),
        capsules
    );
}
