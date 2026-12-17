//! Core of the practice tracker: storage, the data model, Andante import and stats.
//!
//! The Tauri app is a thin shell over this crate, so everything here can be
//! built and tested without a GUI.

pub mod andante;
pub mod clips;
pub mod db;
pub mod export;
pub mod focus;
pub mod journal;
pub mod listen;
pub mod normalize;
pub mod sessions;
pub mod settings;
pub mod stats;
pub mod tags;
pub mod timer;

pub use db::{open, open_in_memory, Error, Result};

/// Instruments the tracker knows about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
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

    pub fn parse(s: &str) -> Option<Instrument> {
        match s {
            "guitar" => Some(Instrument::Guitar),
            "piano" => Some(Instrument::Piano),
            _ => None,
        }
    }
}
