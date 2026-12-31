//! Inkberry, a light e-ink dashboard for Raspberry Pi.

pub mod board;
pub mod check;
pub mod cli;
pub mod dev;
pub mod display;
pub mod fetch;
#[cfg(target_os = "linux")]
pub mod hw;
pub mod job;
pub mod keeper;
pub mod languages;
pub mod light;
pub mod memory;
pub mod new;
pub mod others;
pub mod photos;
pub mod pictures;
pub mod plugins;
pub mod problems;
pub mod release;
pub mod run;
pub mod store;
pub mod themes;
pub mod trial;
pub mod watch;
pub mod web;
