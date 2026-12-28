#![forbid(unsafe_code)]
//! Headless Curie Clinic M2 domain state machines and formal invariants.
//!
//! Strictly free of rendering engine dependencies (`bevy` is forbidden).

pub mod auth;
pub mod chat;
pub mod harness_adapter;
pub mod workspace;
