//! Puts one speaker's packets back in order and hides uneven delivery.

use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Nobody is speaking, or we are still collecting the first packets.
    Quiet,
    Packet(Vec<u8>),
    /// This packet is missing. The one after it may help to rebuild it.
    Lost {
        next: Option<Vec<u8>>,
    },
}

/// Packets to collect before playing, and what a burst is cut back to.
const START: usize = 2;
/// Wait at most this long for a second packet.
const START_TICKS: u32 = 2;
/// More than this is never worth waiting for.
const MAX_WAITING: usize = 10;
/// Frames to cover up when packets stop, before we call it silence.
const COVER: u32 = 3;
/// How often to check whether we are playing later than needed.
const TRIM_TICKS: u32 = 50;
/// After this much silence, or such a jump back, the sender has restarted.
const FORGET_TICKS: u32 = 50;
const RESTART_JUMP: u32 = 1000;

#[derive(Default)]
pub struct Jitter {
    packets: BTreeMap<u32, Vec<u8>>,
    /// The packet to play next, while speech is going on.
    playing: Option<u32>,
    /// Everything up to this number is over.
    done: Option<u32>,
    ticks: u32,
    empty: u32,
    least_waiting: usize,
}

impl Jitter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, seq: u32, packet: Vec<u8>) {
        if let Some(done) = self.done
            && seq <= done
        {
            if done - seq < RESTART_JUMP {
                return;
            }
            *self = Self::default();
        }
        self.packets.entry(seq).or_insert(packet);
        while self.packets.len() > MAX_WAITING {
            self.skip_oldest();
        }
    }

    /// Called once every 20 ms.
    pub fn tick(&mut self) -> Next {
        self.ticks += 1;
        let Some(seq) = self.playing.or_else(|| self.start()) else {
            return Next::Quiet;
        };
        self.trim();
        let seq = self.playing.unwrap_or(seq);
        if let Some(packet) = self.packets.remove(&seq) {
            self.empty = 0;
            self.advance(seq);
            return Next::Packet(packet);
        }
        if self.packets.is_empty() {
            // Late packets, or the end of speech. The place is kept, so if
            // they do arrive we simply continue a little later.
            self.empty += 1;
            if self.empty > COVER {
                self.playing = None;
                self.ticks = 0;
                return Next::Quiet;
            }
            return Next::Lost { next: None };
        }
        self.advance(seq);
        Next::Lost {
            next: self.packets.get(&seq.wrapping_add(1)).cloned(),
        }
    }

    /// Packets waiting, each worth 20 ms of delay.
    pub fn waiting(&self) -> usize {
        self.packets.len()
    }

    fn start(&mut self) -> Option<u32> {
        let Some(first) = self.packets.keys().next().copied() else {
            if self.ticks > FORGET_TICKS {
                self.done = None;
            }
            // Counts how long the first packet has been waiting.
            if self.done.is_none() {
                self.ticks = 0;
            }
            return None;
        };
        if self.packets.len() < START {
            self.empty += 1;
            if self.empty <= START_TICKS {
                return None;
            }
        }
        (self.ticks, self.empty) = (0, 0);
        self.least_waiting = usize::MAX;
        self.playing = Some(first);
        Some(first)
    }

    /// If packets have been queueing for a whole second, drop half of those we
    /// did not need.
    fn trim(&mut self) {
        self.least_waiting = self.least_waiting.min(self.packets.len());
        if self.ticks >= TRIM_TICKS {
            if self.least_waiting > START + 1 {
                for _ in 0..(self.least_waiting - START).div_ceil(2) {
                    self.skip_oldest();
                }
            }
            self.ticks = 0;
            self.least_waiting = usize::MAX;
        }
    }

    fn advance(&mut self, seq: u32) {
        self.done = Some(seq);
        self.playing = Some(seq.wrapping_add(1));
    }

    fn skip_oldest(&mut self) {
        if let Some((seq, _)) = self.packets.pop_first() {
            self.done = Some(seq);
            if self.playing.is_some() {
                self.playing = Some(seq.wrapping_add(1));
            }
        }
    }
}
