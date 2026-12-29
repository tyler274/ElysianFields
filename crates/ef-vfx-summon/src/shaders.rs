//! Embedded WGSL shader catalog and structural validation.

use bevy::prelude::Resource;
use thiserror::Error;

/// Embedded WGSL source for the rotating arcane summon circle.
pub const SUMMON_CIRCLE_WGSL: &str = include_str!("../assets/shaders/summon_circle.wgsl");

/// Embedded WGSL source for the Fresnel scanline hologram avatar dissolve.
pub const HOLOGRAM_AVATAR_WGSL: &str = include_str!("../assets/shaders/hologram_avatar.wgsl");

/// Embedded WGSL source for the elemental Weakness Break shatter flash.
pub const WEAKNESS_BREAK_FLASH_WGSL: &str =
    include_str!("../assets/shaders/weakness_break_flash.wgsl");

/// Validation failures emitted by [`ShaderAssetCatalog::validate_catalog`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ShaderValidationError {
    /// A shader source string was empty or whitespace-only.
    #[error("shader `{name}` source is empty")]
    EmptySource {
        /// Logical shader identifier.
        name: &'static str,
    },
    /// A required WGSL token or entry point was missing.
    #[error("shader `{name}` is missing required token `{token}`")]
    MissingToken {
        /// Logical shader identifier.
        name: &'static str,
        /// Missing WGSL attribute or entry-point identifier.
        token: &'static str,
    },
    /// Curly braces in a WGSL shader were unbalanced.
    #[error("shader `{name}` has unbalanced braces")]
    UnbalancedBraces {
        /// Logical shader identifier.
        name: &'static str,
    },
}

/// Catalog of all WGSL shaders bundled with `ef-vfx-summon`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Resource)]
pub struct ShaderAssetCatalog {
    /// Path-colored rotating arcane ring and radial pulse shader.
    pub summon_circle: &'static str,
    /// Scanline hologram, Fresnel rim, and rise-dissolve shader.
    pub hologram_avatar: &'static str,
    /// Elemental shatter flash shader triggered on Weakness Break.
    pub weakness_break_flash: &'static str,
}

impl Default for ShaderAssetCatalog {
    fn default() -> Self {
        Self::embedded()
    }
}

impl ShaderAssetCatalog {
    /// Returns the catalog populated with compile-time embedded WGSL sources.
    #[must_use]
    pub const fn embedded() -> Self {
        Self {
            summon_circle: SUMMON_CIRCLE_WGSL,
            hologram_avatar: HOLOGRAM_AVATAR_WGSL,
            weakness_break_flash: WEAKNESS_BREAK_FLASH_WGSL,
        }
    }

    /// Returns `(logical_name, wgsl_source)` pairs for every shader in the catalog.
    #[must_use]
    pub const fn entries(&self) -> [(&'static str, &'static str); 3] {
        [
            ("summon_circle.wgsl", self.summon_circle),
            ("hologram_avatar.wgsl", self.hologram_avatar),
            ("weakness_break_flash.wgsl", self.weakness_break_flash),
        ]
    }

    /// Verifies every shader is non-empty, has balanced braces, and declares
    /// both `@vertex` / `vs_main` and `@fragment` / `fs_main` entry points.
    pub fn validate_catalog(&self) -> Result<(), ShaderValidationError> {
        for (name, source) in self.entries() {
            validate_wgsl_entry(name, source)?;
        }
        Ok(())
    }
}

fn validate_wgsl_entry(name: &'static str, source: &str) -> Result<(), ShaderValidationError> {
    if source.trim().is_empty() {
        return Err(ShaderValidationError::EmptySource { name });
    }

    for token in ["@vertex", "vs_main", "@fragment", "fs_main"] {
        if !source.contains(token) {
            return Err(ShaderValidationError::MissingToken { name, token });
        }
    }

    let mut depth: usize = 0;
    for ch in source.chars() {
        match ch {
            '{' => {
                depth = depth
                    .checked_add(1)
                    .ok_or(ShaderValidationError::UnbalancedBraces { name })?;
            }
            '}' => {
                depth = depth
                    .checked_sub(1)
                    .ok_or(ShaderValidationError::UnbalancedBraces { name })?;
            }
            _ => {}
        }
    }

    if depth != 0 {
        return Err(ShaderValidationError::UnbalancedBraces { name });
    }

    Ok(())
}
