//! Minimal raw WASM linear-memory JSON command bridge for `wasm32-unknown-unknown`.
//!
//! Avoids any external JS bundler or CLI patch mismatch by exposing six tiny C-ABI
//! functions consumed directly by `WebAssembly.instantiateStreaming()` in `web/app.js`.
//!
//! # Safety Contract
//!
//! WebAssembly linear memory is single-threaded here. Callers must:
//! 1. Allocate input buffers exclusively via [`ef_wasm_alloc`].
//! 2. Pass valid pointers and byte lengths from [`ef_wasm_alloc`] to [`ef_wasm_dispatch`]
//!    and release them afterward via [`ef_wasm_dealloc`].
//! 3. Copy output bytes from [`ef_wasm_out_ptr`] immediately after [`ef_wasm_init`],
//!    [`ef_wasm_dispatch`], or [`ef_wasm_snapshot`] before invoking another mutating export.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::slice;

use crate::controller::WasmArenaController;

struct WasmRuntime {
    controller: WasmArenaController,
    out_buf: Vec<u8>,
}

impl WasmRuntime {
    fn new() -> Self {
        Self {
            controller: WasmArenaController::new(),
            out_buf: Vec::new(),
        }
    }

    fn write_json(&mut self, json: String) -> usize {
        self.out_buf = json.into_bytes();
        self.out_buf.len()
    }
}

thread_local! {
    static RUNTIME: RefCell<WasmRuntime> = RefCell::new(WasmRuntime::new());
}

/// Allocates `len` bytes inside WASM linear memory for host-to-guest UTF-8 JSON writes.
#[unsafe(no_mangle)]
pub extern "C" fn ef_wasm_alloc(len: usize) -> *mut u8 {
    let mut buf = ManuallyDrop::new(Vec::<u8>::with_capacity(len));
    buf.as_mut_ptr()
}

/// Frees a buffer previously allocated by [`ef_wasm_alloc`].
///
/// # Safety
///
/// `ptr` and `len` must exactly match a prior [`ef_wasm_alloc`] call that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ef_wasm_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        // SAFETY: caller guarantees ptr/len came from ef_wasm_alloc and is freed once.
        let _ = unsafe { Vec::from_raw_parts(ptr, 0, len) };
    }
}

/// Resets the controller to a fresh Main Menu state and writes the initial snapshot JSON.
#[unsafe(no_mangle)]
pub extern "C" fn ef_wasm_init() -> usize {
    RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        rt.controller = WasmArenaController::new();
        let json = rt.controller.snapshot_json();
        rt.write_json(json)
    })
}

/// Serializes the current snapshot JSON without mutating controller state.
#[unsafe(no_mangle)]
pub extern "C" fn ef_wasm_snapshot() -> usize {
    RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let json = rt.controller.snapshot_json();
        rt.write_json(json)
    })
}

/// Dispatches a UTF-8 JSON `WasmCommand` from `[ptr..ptr+len]` and returns the output snapshot byte length.
///
/// # Safety
///
/// `ptr` must point to at least `len` initialized readable bytes inside WASM linear memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ef_wasm_dispatch(ptr: *const u8, len: usize) -> usize {
    let raw_slice = if ptr.is_null() || len == 0 {
        &[][..]
    } else {
        // SAFETY: caller guarantees [ptr..ptr+len] is valid readable guest memory.
        unsafe { slice::from_raw_parts(ptr, len) }
    };

    RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let json = match std::str::from_utf8(raw_slice) {
            Ok(cmd_json) => rt.controller.handle_command_json(cmd_json),
            Err(err) => {
                rt.controller
                    .record_external_error(format!("command buffer is not valid UTF-8: {err}"));
                rt.controller.snapshot_json()
            }
        };
        rt.write_json(json)
    })
}

/// Returns the pointer to the most recently serialized UTF-8 snapshot buffer.
#[unsafe(no_mangle)]
pub extern "C" fn ef_wasm_out_ptr() -> *const u8 {
    RUNTIME.with(|rt| rt.borrow().out_buf.as_ptr())
}
