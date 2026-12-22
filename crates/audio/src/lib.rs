//! Microphone to packets, packets to speakers.

pub mod capture;
pub mod codec;
pub mod engine;
pub mod gate;
pub mod jitter;
pub mod mixer;
pub mod rate;

/// Everything inside runs at this rate, mono.
pub const RATE: usize = 48_000;
/// Samples in one 20 ms packet.
pub const FRAME: usize = 960;
