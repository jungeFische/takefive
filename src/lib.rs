//! takefive: the core of a lean network player for the Raspberry Pi.
//!
//! It keeps the sources (pibuz, Soloist, shairport-sync, mpv) together:
//! exactly one of them reaches the DAC at a time, at its own rate. See
//! README.md.

pub mod api;
pub mod config;
pub mod display;
pub mod graph;
pub mod mpris;
pub mod nowplaying;
pub mod pipewire;
pub mod sources;
pub mod state;
pub mod tls;
pub mod webradio;
