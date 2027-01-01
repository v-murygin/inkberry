//! The logic of Inkberry: no hardware, network, files, web or drawing library.

#![forbid(unsafe_code)]

pub mod app;
pub mod buttons;
pub mod change;
pub mod data;
pub mod home;
pub mod i18n;
pub mod image;
pub mod input;
pub mod job;
pub mod load;
pub mod manifest;
pub mod panel;
pub mod rights;
pub mod schedule;
pub mod settings;
pub mod sites;
pub mod version;

/// A JSON object.
pub type Map = serde_json::Map<String, serde_json::Value>;
