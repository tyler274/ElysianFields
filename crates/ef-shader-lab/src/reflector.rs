//! Real `naga 30.0.2` WGSL parser, validator, resource reflector, and multi-backend
//! cross-compiler (`WGSL`, `SPIR-V`, `MSL`).

use naga::AddressSpace;
use naga::ArraySize;
use naga::Module;
use naga::StorageAccess;
use naga::TypeInner;
use naga::back;
use naga::front::wgsl;
use naga::valid::{Capabilities, ModuleInfo, ValidationFlags, Validator};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Typed errors emitted during WGSL parsing, validation, reflection, or cross-compilation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ShaderLabError {
    /// WGSL syntax or type-resolution failure during parsing.
    #[error("WGSL parse error in '{shader}': {message}")]
    Parse {
        /// Logical shader identifier.
        shader: String,
        /// Rendered parser diagnostic.
        message: String,
    },
    /// Naga IR validation failure (invalid layout, capabilities, or control flow).
    #[error("WGSL validation error in '{shader}': {message}")]
    Validation {
        /// Logical shader identifier.
        shader: String,
        /// Rendered validator diagnostic.
        message: String,
    },
    /// Backend code-generation error when emitting WGSL, SPIR-V, or MSL.
    #[error("shader cross-compile error in '{shader}' for backend '{backend}': {message}")]
    Codegen {
        /// Logical shader identifier.
        shader: String,
        /// Target shading backend label.
        backend: &'static str,
        /// Rendered backend diagnostic.
        message: String,
    },
    /// Requested struct definition was not found in the parsed module.
    #[error("struct '{struct_name}' not found in shader '{shader}'")]
    StructNotFound {
        /// Logical shader identifier.
        shader: String,
        /// Missing struct identifier.
        struct_name: String,
    },
    /// Reflected uniform layout did not match the host Rust ABI contract.
    #[error("uniform layout mismatch in '{shader}' for '{struct_name}': {message}")]
    LayoutMismatch {
        /// Logical shader identifier.
        shader: String,
        /// Struct identifier under verification.
        struct_name: String,
        /// Exact mismatch description.
        message: String,
    },
}

/// Supported cross-compilation output backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShaderTargetBackend {
    /// Canonical WGSL text output.
    Wgsl,
    /// Binary SPIR-V 32-bit word stream.
    Spirv,
    /// Apple Metal Shading Language text output.
    Msl,
}

impl ShaderTargetBackend {
    /// Stable lowercase backend identifier.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Wgsl => "wgsl",
            Self::Spirv => "spirv",
            Self::Msl => "msl",
        }
    }
}

/// Emitted output payload produced by [`cross_compile_wgsl`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompiledShaderArtifact {
    /// Validated WGSL source text.
    Wgsl(String),
    /// Binary SPIR-V module represented as little-endian 32-bit words.
    Spirv(Vec<u32>),
    /// Validated Metal Shading Language source text.
    Msl(String),
}

/// Reflected `@group(g) @binding(b)` resource declaration extracted from a module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReflectedBinding {
    /// Bind-group index (`@group`).
    pub group: u32,
    /// Binding slot index inside the group (`@binding`).
    pub binding: u32,
    /// Variable identifier declared in WGSL.
    pub name: String,
    /// Resource address-space and access classification.
    pub resource_kind: String,
    /// Fixed byte size for struct or constant-array bindings, or `None` for runtime-sized/opaque resources.
    pub struct_byte_size: Option<u32>,
}

/// Reflected byte offset of one struct member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReflectedStructMember {
    /// WGSL field name.
    pub name: String,
    /// Byte offset from the start of the enclosing struct.
    pub offset: u32,
}

/// Reflected struct layout summary used for host-GPU ABI verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReflectedStructLayout {
    /// Struct type name.
    pub name: String,
    /// Total struct span in bytes as computed by naga.
    pub byte_size: u32,
    /// Ordered field offsets.
    pub members: Vec<ReflectedStructMember>,
}

/// Full validation, reflection, and multi-backend emission report for a single shader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderValidationReport {
    /// Logical shader identifier.
    pub shader_name: String,
    /// Entry-point function names declared by the shader (in sorted deterministic order).
    pub entry_points: Vec<String>,
    /// Reflected resource bindings (sorted by `(group, binding)`).
    pub bindings: Vec<ReflectedBinding>,
    /// Byte length of emitted WGSL text.
    pub wgsl_out_bytes: usize,
    /// Number of emitted SPIR-V 32-bit words.
    pub spirv_words: usize,
    /// Byte length of emitted MSL text.
    pub msl_out_bytes: usize,
    /// `true` when parsing, strict validation, and all three backends succeeded.
    pub validation_ok: bool,
    /// Deterministic FNV-1a 64-bit digest covering reflection metadata and emitted code.
    pub digest: u64,
}

/// Parse and strictly validate a WGSL shader against portable capabilities (zero hardware-only extensions).
fn parse_and_validate(name: &str, source: &str) -> Result<(Module, ModuleInfo), ShaderLabError> {
    let module = wgsl::parse_str(source).map_err(|err| ShaderLabError::Parse {
        shader: name.to_string(),
        message: err.emit_to_string(source),
    })?;

    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    let info = validator
        .validate(&module)
        .map_err(|err| ShaderLabError::Validation {
            shader: name.to_string(),
            message: err.emit_to_string(source),
        })?;

    Ok((module, info))
}

fn emit_wgsl(name: &str, module: &Module, info: &ModuleInfo) -> Result<String, ShaderLabError> {
    back::wgsl::write_string(module, info, back::wgsl::WriterFlags::EXPLICIT_TYPES).map_err(|err| {
        ShaderLabError::Codegen {
            shader: name.to_string(),
            backend: ShaderTargetBackend::Wgsl.label(),
            message: err.to_string(),
        }
    })
}

fn emit_spirv(name: &str, module: &Module, info: &ModuleInfo) -> Result<Vec<u32>, ShaderLabError> {
    let options = back::spv::Options {
        lang_version: (1, 0),
        flags: back::spv::WriterFlags::LABEL_VARYINGS | back::spv::WriterFlags::CLAMP_FRAG_DEPTH,
        ..back::spv::Options::default()
    };
    back::spv::write_vec(module, info, &options, None).map_err(|err| ShaderLabError::Codegen {
        shader: name.to_string(),
        backend: ShaderTargetBackend::Spirv.label(),
        message: err.to_string(),
    })
}

fn emit_msl(name: &str, module: &Module, info: &ModuleInfo) -> Result<String, ShaderLabError> {
    let options = back::msl::Options {
        lang_version: (2, 1),
        fake_missing_bindings: true,
        zero_initialize_workgroup_memory: true,
        force_loop_bounding: true,
        ..back::msl::Options::default()
    };
    let pipeline_options = back::msl::PipelineOptions::default();
    let (msl_source, _translation_info) =
        back::msl::write_string(module, info, &options, &pipeline_options).map_err(|err| {
            ShaderLabError::Codegen {
                shader: name.to_string(),
                backend: ShaderTargetBackend::Msl.label(),
                message: err.to_string(),
            }
        })?;
    Ok(msl_source)
}

fn classify_resource_kind(space: AddressSpace, inner: &TypeInner) -> &'static str {
    match space {
        AddressSpace::Uniform => "uniform",
        AddressSpace::Storage { access } => {
            if access.contains(StorageAccess::STORE) && access.contains(StorageAccess::LOAD) {
                "storage_read_write"
            } else if access.contains(StorageAccess::STORE) {
                "storage_write"
            } else {
                "storage_read"
            }
        }
        AddressSpace::Handle => match inner {
            TypeInner::Image { .. } => "texture",
            TypeInner::Sampler { .. } => "sampler",
            TypeInner::BindingArray { .. } => "binding_array",
            _ => "handle",
        },
        AddressSpace::WorkGroup => "workgroup",
        AddressSpace::Private => "private",
        AddressSpace::Function => "function",
        AddressSpace::Immediate => "immediate",
        AddressSpace::TaskPayload => "task_payload",
        AddressSpace::RayPayload => "ray_payload",
        AddressSpace::IncomingRayPayload => "incoming_ray_payload",
    }
}

fn compute_binding_byte_size(inner: &TypeInner) -> Option<u32> {
    match inner {
        TypeInner::Struct { span, .. } => Some(*span),
        TypeInner::Array {
            size: ArraySize::Constant(count),
            stride,
            ..
        } => count.get().checked_mul(*stride),
        TypeInner::Scalar(scalar) => Some(u32::from(scalar.width)),
        TypeInner::Vector { size, scalar } => Some((*size as u32) * u32::from(scalar.width)),
        TypeInner::Matrix {
            columns,
            rows,
            scalar,
        } => Some((*columns as u32) * (*rows as u32) * u32::from(scalar.width)),
        _ => None,
    }
}

fn reflect_bindings(module: &Module) -> Vec<ReflectedBinding> {
    let mut bindings = Vec::new();
    for (_handle, global) in module.global_variables.iter() {
        let Some(rb) = global.binding.as_ref() else {
            continue;
        };
        let ty = &module.types[global.ty];
        let resource_kind = classify_resource_kind(global.space, &ty.inner).to_string();
        let struct_byte_size = compute_binding_byte_size(&ty.inner);
        bindings.push(ReflectedBinding {
            group: rb.group,
            binding: rb.binding,
            name: global.name.clone().unwrap_or_default(),
            resource_kind,
            struct_byte_size,
        });
    }
    bindings.sort_by_key(|b| (b.group, b.binding));
    bindings
}

fn compute_shader_digest(
    name: &str,
    entry_points: &[String],
    bindings: &[ReflectedBinding],
    wgsl_out: &str,
    spirv_out: &[u32],
    msl_out: &str,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &byte in bytes {
            *h ^= u64::from(byte);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };

    mix(&mut hash, name.as_bytes());
    mix(&mut hash, &(entry_points.len() as u64).to_le_bytes());
    for ep in entry_points {
        mix(&mut hash, ep.as_bytes());
        mix(&mut hash, &[0xff]);
    }
    mix(&mut hash, &(bindings.len() as u64).to_le_bytes());
    for b in bindings {
        mix(&mut hash, &b.group.to_le_bytes());
        mix(&mut hash, &b.binding.to_le_bytes());
        mix(&mut hash, b.name.as_bytes());
        mix(&mut hash, b.resource_kind.as_bytes());
        mix(&mut hash, &b.struct_byte_size.unwrap_or(0).to_le_bytes());
    }
    mix(&mut hash, wgsl_out.as_bytes());
    for word in spirv_out {
        mix(&mut hash, &word.to_le_bytes());
    }
    mix(&mut hash, msl_out.as_bytes());
    hash
}

/// Parse, strictly validate, reflect bindings/entry points, and cross-compile a WGSL shader
/// to WGSL, SPIR-V, and MSL.
pub fn validate_and_reflect_wgsl(
    name: &str,
    source: &str,
) -> Result<ShaderValidationReport, ShaderLabError> {
    let (module, info) = parse_and_validate(name, source)?;
    let wgsl_out = emit_wgsl(name, &module, &info)?;
    let spirv_out = emit_spirv(name, &module, &info)?;
    let msl_out = emit_msl(name, &module, &info)?;

    let mut entry_points: Vec<String> = module
        .entry_points
        .iter()
        .map(|ep| ep.name.clone())
        .collect();
    entry_points.sort();

    let bindings = reflect_bindings(&module);
    let digest = compute_shader_digest(
        name,
        &entry_points,
        &bindings,
        &wgsl_out,
        &spirv_out,
        &msl_out,
    );

    Ok(ShaderValidationReport {
        shader_name: name.to_string(),
        entry_points,
        bindings,
        wgsl_out_bytes: wgsl_out.len(),
        spirv_words: spirv_out.len(),
        msl_out_bytes: msl_out.len(),
        validation_ok: true,
        digest,
    })
}

/// Cross-compile a validated WGSL shader into a specific target backend artifact.
pub fn cross_compile_wgsl(
    name: &str,
    source: &str,
    backend: ShaderTargetBackend,
) -> Result<CompiledShaderArtifact, ShaderLabError> {
    let (module, info) = parse_and_validate(name, source)?;
    match backend {
        ShaderTargetBackend::Wgsl => {
            emit_wgsl(name, &module, &info).map(CompiledShaderArtifact::Wgsl)
        }
        ShaderTargetBackend::Spirv => {
            emit_spirv(name, &module, &info).map(CompiledShaderArtifact::Spirv)
        }
        ShaderTargetBackend::Msl => emit_msl(name, &module, &info).map(CompiledShaderArtifact::Msl),
    }
}

/// Inspect the exact naga-computed byte span and member offsets of a named WGSL struct.
pub fn reflect_struct_layout(
    name: &str,
    source: &str,
    struct_name: &str,
) -> Result<ReflectedStructLayout, ShaderLabError> {
    let (module, _info) = parse_and_validate(name, source)?;
    for (_handle, ty) in module.types.iter() {
        if ty.name.as_deref() != Some(struct_name) {
            continue;
        }
        if let TypeInner::Struct { members, span } = &ty.inner {
            let reflected_members = members
                .iter()
                .map(|member| ReflectedStructMember {
                    name: member.name.clone().unwrap_or_default(),
                    offset: member.offset,
                })
                .collect();
            return Ok(ReflectedStructLayout {
                name: struct_name.to_string(),
                byte_size: *span,
                members: reflected_members,
            });
        }
    }
    Err(ShaderLabError::StructNotFound {
        shader: name.to_string(),
        struct_name: struct_name.to_string(),
    })
}
