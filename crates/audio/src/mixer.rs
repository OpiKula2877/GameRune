//! Adds all speakers together.

use std::{collections::HashMap, hash::Hash};

use crate::{
    FRAME,
    codec::Decoder,
    gate::level,
    jitter::{Jitter, Next},
};

/// Above this the limiter starts to bend the wave.
const KNEE: f32 = 0.8;
/// Forget someone after 30 s without a packet.
const FORGET: u32 = 1500;

#[derive(Default)]
struct Speaker {
    jitter: Jitter,
    decoder: Decoder,
    level: f32,
    quiet: u32,
}

pub struct Mixer<K> {
    speakers: HashMap<K, Speaker>,
    volumes: HashMap<K, f32>,
}

impl<K> Default for Mixer<K> {
    fn default() -> Self {
        Self {
            speakers: HashMap::new(),
            volumes: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash + Copy> Mixer<K> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, who: K, seq: u32, opus: Vec<u8>) {
        self.speakers.entry(who).or_default().jitter.push(seq, opus);
    }

    /// The next 20 ms for the speakers.
    pub fn mix(&mut self) -> [f32; FRAME] {
        let mut sum = [0.0; FRAME];
        for (who, s) in &mut self.speakers {
            let pcm = match s.jitter.tick() {
                Next::Packet(p) => s.decoder.decode(&p),
                Next::Lost { next } => Some(s.decoder.recover(next.as_deref())),
                Next::Quiet => None,
            };
            s.level *= 0.7;
            let Some(pcm) = pcm else {
                s.quiet += 1;
                continue;
            };
            s.quiet = 0;
            s.level = s.level.max(level(&pcm));
            let volume = self.volumes.get(who).copied().unwrap_or(1.0);
            for (out, x) in sum.iter_mut().zip(pcm) {
                *out += x * volume;
            }
        }
        self.speakers.retain(|_, s| s.quiet < FORGET);
        sum.map(limit)
    }

    /// Drops everything that is still waiting, for example on leaving a room.
    pub fn clear(&mut self) {
        self.speakers.clear();
    }

    /// How loud everyone is right now, 0 to 1.
    pub fn levels(&self) -> Vec<(K, f32)> {
        self.speakers.iter().map(|(k, s)| (*k, s.level)).collect()
    }

    pub fn set_volume(&mut self, who: K, volume: f32) {
        self.volumes.insert(who, volume.clamp(0.0, 2.0));
    }
}

/// Leaves normal levels alone and rounds off the rest below 1.
fn limit(x: f32) -> f32 {
    let over = x.abs() - KNEE;
    if over <= 0.0 {
        return x;
    }
    let room = 1.0 - KNEE;
    (KNEE + room * (over / room).tanh()).copysign(x)
}
