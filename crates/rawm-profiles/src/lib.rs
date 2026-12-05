//! Atomic JSON profile storage and the deterministic auto-switch rule engine.
//!
//! Profiles are stored one JSON file per profile under
//! `<app-data>/profiles/`, and the application configuration lives in
//! `<app-data>/config.json`. Every write goes through a temporary file followed
//! by a rename, so a crash can never leave a half-written profile behind.

#![forbid(unsafe_code)]

pub mod engine;
pub mod error;
pub mod model;
pub mod store;

pub use engine::{AppIdentity, Engine, EngineInput, SwitchDecision, SwitchReason};
pub use error::{Error, Result};
pub use model::{
    AppConfig, AppMatch, DebugMode, KeyboardSettings, Language, Lighting, Profile, Rule,
    RuleProfile, Theme, TriggerMode,
};
pub use store::ProfileStore;
