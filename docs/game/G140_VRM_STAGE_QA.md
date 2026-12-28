# G140 3D VRM Stage Lighting, Camera Choreography & Rig Safety QA

Integration QA summary for `crates/ef-vrm-stage/tests/g140_vrm_stage_qa_tests.rs`.

## Verified Scenarios

1. **Camera choreography & framing bounds** (`stage_camera_choreography_and_bounds_stay_finite_and_clamped`):
   - Every `CameraShot` variant produces finite position, look-at, and FOV values inside `MIN_STAGE_CAMERA_DISTANCE_MM..=MAX_STAGE_CAMERA_DISTANCE_MM` and `MIN_STAGE_CAMERA_FOV_DDEG..=MAX_STAGE_CAMERA_FOV_DDEG`.
   - `clamp_stage_camera_params_pure` is idempotent across extreme `0` and `u32::MAX` inputs.
2. **Stage light pool saturation & underflow safety** (`stage_light_pool_acquisition_release_and_saturation_safety`):
   - Verifies `clamp_stage_light_cap_pure` (`1..=MAX_STAGE_LIGHTS`), full acquisition to cap, fail-closed `StageLightCapExceeded`, clean release to `0`, and fail-closed `StageLightReleaseUnderflow`.
3. **Rig blocking zones, loopback endpoints & commercial voice gate** (`stage_actor_rig_zones_and_loopback_voicebox_safety`):
   - All `StageZone` coordinates are finite and pairwise distinct; `StageActorRig` initializes `Idle` with `VocalFx::None`.
   - `VoiceboxEndpoint::parse_loopback` accepts plain HTTP loopback only (`127.0.0.1`, `localhost`, `[::1]`) and rejects HTTPS, remote hosts, spoofed suffixes, userinfo, backslashes, and port `0`.
   - `build_voicebox_cue_request` allows cleared voices and fails closed (`CommercialVoiceBlocked`) on `non_commercial_only` cast voices under `DistributionProfile::Commercial`.
