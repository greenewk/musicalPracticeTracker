//! Core of the practice tracker: storage, the data model, Andante import and stats.
//!
//! The Tauri app is a thin shell over this crate, so everything here can be
//! built and tested without a GUI.

pub mod andante;
pub mod db;
pub mod normalize;
pub mod sessions;
pub mod stats;
pub mod tags;

pub use db::{open, open_in_memory, Error, Result};

/// Instruments the tracker knows about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Instrument {
    Guitar,
    Piano,
}

impl Instrument {
    pub fn as_str(self) -> &'static str {
        match self {
            Instrument::Guitar => "guitar",
            Instrument::Piano => "piano",
        }
    }
}
