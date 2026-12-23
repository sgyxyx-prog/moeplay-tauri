//! Platform-agnostic core crate for MoePlay.
//!
//! Holds domain models, pure state machines, and host-facing port traits with
//! zero dependency on Tauri, OS keyrings, SQLite, or windowing APIs.

pub mod account_sync_map;
pub mod domain;
pub mod focus_tracker;
pub mod history;
pub mod legado_lite;
pub mod ludusavi_rules;
pub mod ports;
