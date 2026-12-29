//! Indoor/outdoor weather rain-muffling coupling bridging `bevy_weather_core::WeatherDirector`,
//! `bevy_raytraced_audio::RoomAcoustics`, `bevy_binaural_dsp::SpatialDspParams`, and
//! `ef_audio_playback_bridge::WeatherAudioParams`.

use bevy::ecs::resource::Resource;
use bevy_binaural_dsp::SpatialDspParams;
use bevy_raytraced_audio::{MAX_MUFFLE_CUTOFF_HZ, MIN_MUFFLE_CUTOFF_HZ, RoomAcoustics};
use bevy_weather_core::WeatherParameters;
use ef_audio_playback_bridge::{
    AudioPlaybackError, RenderedWeatherAudio, WeatherAudioParams, synthesize_rain_bed_pcm,
};
use serde::{Deserialize, Serialize};

/// Open-air rain low-pass cutoff baseline (Hz) when fog density is negligible.
const OPEN_RAIN_CUTOFF_CLEAR_HZ: f32 = 18_000.0;
/// Open-air rain low-pass cutoff baseline (Hz) under maximum dense fog.
const OPEN_RAIN_CUTOFF_FOG_HZ: f32 = 4_500.0;
/// Enclosed roof-muffled rain low-pass cutoff (Hz) when fog density is negligible.
const INDOOR_RAIN_CUTOFF_CLEAR_HZ: f32 = 750.0;
/// Enclosed roof-muffled rain low-pass cutoff (Hz) under maximum dense fog.
const INDOOR_RAIN_CUTOFF_FOG_HZ: f32 = 320.0;
/// Residual indoor rain gain multiplier at `outdoor_factor == 0.0`.
const INDOOR_RAIN_GAIN_FLOOR: f32 = 0.28;
/// Residual indoor wind gain multiplier at `outdoor_factor == 0.0`.
const INDOOR_WIND_GAIN_FLOOR: f32 = 0.20;
/// Fog density mapped to `fog_muffle == 1.0`.
const FOG_DENSITY_SATURATION: f32 = 0.05;
/// Wind speed (m/s) mapped to `wind_strength == 1.0`.
const WIND_SPEED_SATURATION_MPS: f32 = 18.0;

/// Coupled weather-acoustics state updated each tick from `WeatherDirector` and `RoomAcoustics`.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WeatherAudioCouplingState {
    /// Skybox open-air ratio from the latest raytraced room probe (`1.0` = open sky, `0.0` = enclosed).
    pub outdoor_factor: f32,
    /// Raw rainfall intensity from `WeatherDirector` (`[0.0, 1.0]`).
    pub rain_intensity: f32,
    /// Raw snow intensity from `WeatherDirector` (`[0.0, 1.0]`).
    pub snow_intensity: f32,
    /// Raw ashfall intensity from `WeatherDirector` (`[0.0, 1.0]`).
    pub ash_intensity: f32,
    /// Normalized wind speed derived from `WeatherParameters::wind_vec` (`[0.0, 1.0]`).
    pub wind_strength: f32,
    /// Atmospheric fog density coefficient copied from `WeatherParameters::fog_density`.
    pub fog_density: f32,
    /// Normalized atmospheric fog damping (`[0.0, 1.0]`).
    pub fog_muffle: f32,
    /// Combined fog + roof-enclosure muffling passed to `WeatherAudioParams` (`[0.0, 1.0]`).
    pub effective_fog_muffle: f32,
    /// Effective low-pass cutoff (Hz) applied to outdoor rain/weather emitters.
    pub rain_muffle_cutoff_hz: f32,
    /// Linear gain scalar applied to rain beds after indoor roof attenuation (`[0.0, 1.0]`).
    pub rain_gain: f32,
    /// Linear gain scalar applied to wind beds after indoor attenuation (`[0.0, 1.0]`).
    pub wind_gain: f32,
    /// Ray-traced room reverberation times `[low, mid, high]` in seconds.
    pub reverb_rt60_s: [f32; 3],
    /// Ray-traced room volume in cubic meters.
    pub room_volume_m3: f32,
    /// `true` when `WeatherDirector` was present on the latest tick.
    pub weather_source_connected: bool,
}

impl Default for WeatherAudioCouplingState {
    fn default() -> Self {
        Self {
            outdoor_factor: 1.0,
            rain_intensity: 0.0,
            snow_intensity: 0.0,
            ash_intensity: 0.0,
            wind_strength: 0.0,
            fog_density: 0.0,
            fog_muffle: 0.0,
            effective_fog_muffle: 0.0,
            rain_muffle_cutoff_hz: OPEN_RAIN_CUTOFF_CLEAR_HZ,
            rain_gain: 0.0,
            wind_gain: 0.0,
            reverb_rt60_s: [0.05, 0.05, 0.05],
            room_volume_m3: 0.0,
            weather_source_connected: false,
        }
    }
}

impl WeatherAudioCouplingState {
    /// Converts the coupled state into a validated [`ef_audio_playback_bridge::WeatherAudioParams`].
    #[must_use]
    pub fn to_weather_audio_params(&self, reduced_motion: bool, pan: f32) -> WeatherAudioParams {
        WeatherAudioParams::new(
            self.rain_gain,
            self.wind_gain,
            self.effective_fog_muffle,
            reduced_motion,
            pan,
        )
    }

    /// Synthesizes a coupled 24 kHz stereo rain bed directly through `ef-audio-playback-bridge`.
    pub fn synthesize_coupled_rain_pcm(
        &self,
        duration_ms: u32,
        reduced_motion: bool,
        pan: f32,
        seed: u64,
    ) -> Result<RenderedWeatherAudio, AudioPlaybackError> {
        let params = self.to_weather_audio_params(reduced_motion, pan);
        synthesize_rain_bed_pcm(&params, duration_ms, seed)
    }
}

/// Computes indoor/outdoor rain-muffling coupling parameters from weather state and room probe.
#[must_use]
pub fn compute_weather_audio_coupling(
    weather: &WeatherParameters,
    room: &RoomAcoustics,
) -> WeatherAudioCouplingState {
    let outdoor = clamp_unit(room.outdoor_factor);
    // On an open ground plane, the lower hemisphere hits terrain while the upper
    // hemisphere sees unobstructed sky (outdoor_factor ~= 0.50). Map >= 0.45 to full
    // open-sky exposure so standing outdoors never muffles overhead rain like a roof.
    let sky_open = clamp_unit(outdoor / 0.45);
    let indoor = 1.0 - sky_open;

    let rain = clamp_unit(weather.rain_intensity);
    let snow = clamp_unit(weather.snow_intensity);
    let ash = clamp_unit(weather.ash_intensity);

    let wx = sanitize_finite(weather.wind_vec[0]);
    let wy = sanitize_finite(weather.wind_vec[1]);
    let wz = sanitize_finite(weather.wind_vec[2]);
    let wind_speed = (wx * wx + wy * wy + wz * wz).sqrt();
    let wind_strength = clamp_unit(wind_speed / WIND_SPEED_SATURATION_MPS);

    let fog_density = sanitize_finite(weather.fog_density).max(0.0);
    let fog_muffle = clamp_unit(fog_density / FOG_DENSITY_SATURATION);
    let effective_fog_muffle = clamp_unit(fog_muffle.max(indoor * 0.85));

    // Perceptually smooth log-frequency crossfade between enclosed roof and open sky.
    let open_cutoff = lerp(
        OPEN_RAIN_CUTOFF_CLEAR_HZ,
        OPEN_RAIN_CUTOFF_FOG_HZ,
        fog_muffle,
    );
    let indoor_cutoff = lerp(
        INDOOR_RAIN_CUTOFF_CLEAR_HZ,
        INDOOR_RAIN_CUTOFF_FOG_HZ,
        fog_muffle,
    );
    let log_cutoff = indoor_cutoff * (open_cutoff / indoor_cutoff).powf(sky_open);
    let rain_muffle_cutoff_hz = log_cutoff.clamp(MIN_MUFFLE_CUTOFF_HZ, MAX_MUFFLE_CUTOFF_HZ);

    let rain_gain = clamp_unit(rain * lerp(INDOOR_RAIN_GAIN_FLOOR, 1.0, sky_open));
    let wind_gain = clamp_unit(wind_strength * lerp(INDOOR_WIND_GAIN_FLOOR, 1.0, sky_open));

    WeatherAudioCouplingState {
        outdoor_factor: outdoor,
        rain_intensity: rain,
        snow_intensity: snow,
        ash_intensity: ash,
        wind_strength,
        fog_density,
        fog_muffle,
        effective_fog_muffle,
        rain_muffle_cutoff_hz,
        rain_gain,
        wind_gain,
        reverb_rt60_s: [
            sanitize_finite(room.rt60_s.low).max(0.0),
            sanitize_finite(room.rt60_s.mid).max(0.0),
            sanitize_finite(room.rt60_s.high).max(0.0),
        ],
        room_volume_m3: sanitize_finite(room.room_volume_m3).max(0.0),
        weather_source_connected: true,
    }
}

/// Applies indoor/outdoor weather rain-muffling onto an outdoor weather emitter's [`SpatialDspParams`].
pub fn apply_weather_coupling_to_params(
    params: &mut SpatialDspParams,
    coupling: &WeatherAudioCouplingState,
) {
    if !coupling.weather_source_connected {
        return;
    }
    let safe_cutoff = if coupling.rain_muffle_cutoff_hz.is_finite() {
        coupling
            .rain_muffle_cutoff_hz
            .clamp(MIN_MUFFLE_CUTOFF_HZ, MAX_MUFFLE_CUTOFF_HZ)
    } else {
        OPEN_RAIN_CUTOFF_CLEAR_HZ
    };
    params.muffle_cutoff_hz = if params.muffle_cutoff_hz.is_finite() {
        params.muffle_cutoff_hz.min(safe_cutoff)
    } else {
        safe_cutoff
    };
    let sky_open = clamp_unit(coupling.outdoor_factor / 0.45);
    let gain_scale = if coupling.rain_intensity > 1.0e-4 {
        lerp(INDOOR_RAIN_GAIN_FLOOR, 1.0, sky_open)
    } else {
        lerp(INDOOR_WIND_GAIN_FLOOR, 1.0, sky_open)
    };
    params.direct_gain[0] = (sanitize_finite(params.direct_gain[0]) * gain_scale).clamp(0.0, 4.0);
    params.direct_gain[1] = (sanitize_finite(params.direct_gain[1]) * gain_scale).clamp(0.0, 4.0);
    params.direct_gain[2] = (sanitize_finite(params.direct_gain[2]) * gain_scale).clamp(0.0, 4.0);
    params.rt60_s = [
        sanitize_finite(coupling.reverb_rt60_s[0]).max(0.0),
        sanitize_finite(coupling.reverb_rt60_s[1]).max(0.0),
        sanitize_finite(coupling.reverb_rt60_s[2]).max(0.0),
    ];
    params.room_volume_m3 = sanitize_finite(coupling.room_volume_m3).max(0.0);
    params.outdoor_factor = clamp_unit(coupling.outdoor_factor);
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * clamp_unit(t)
}

#[inline]
fn sanitize_finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

#[inline]
fn clamp_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
