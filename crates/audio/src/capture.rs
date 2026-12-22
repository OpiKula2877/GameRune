//! Turns microphone samples into packets, when the person wants to be heard.

use std::collections::VecDeque;

use nnnoiseless::DenoiseState;

use crate::{
    FRAME, RATE,
    codec::Encoder,
    gate::{Gate, level},
    rate::RateConverter,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Talk {
    /// Send nothing, starting now.
    Muted,
    /// Push-to-talk, key up. Finishes the last syllable first.
    Released,
    /// Push-to-talk, key down.
    Open,
    /// Send whenever speech is heard.
    Voice,
}

/// Frames still sent after the key is released: 100 ms.
const TAIL: u32 = 5;
/// The denoiser works on 10 ms of samples in the 16-bit range.
const STEP: usize = DenoiseState::FRAME_SIZE;
const SCALE: f32 = 32768.0;

pub struct Capture {
    rate: RateConverter,
    waiting: Vec<f32>,
    denoiser: Box<DenoiseState<'static>>,
    denoise: bool,
    gate: Gate,
    /// Frames from just before speech was recognised.
    lead: VecDeque<[f32; FRAME]>,
    tail: u32,
    encoder: Encoder,
    level: f32,
}

impl Capture {
    pub fn new(device_rate: usize) -> Self {
        Self {
            rate: RateConverter::new(device_rate, RATE),
            waiting: vec![],
            denoiser: DenoiseState::new(),
            denoise: true,
            gate: Gate::new(),
            lead: VecDeque::new(),
            tail: 0,
            encoder: Encoder::new(),
            level: 0.0,
        }
    }

    pub fn set_denoise(&mut self, on: bool) {
        self.denoise = on;
    }

    /// Microphone level for the settings screen and our own caret.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// Takes mono samples at the device's rate, returns finished packets.
    pub fn push(&mut self, samples: &[f32], talk: Talk) -> Vec<Vec<u8>> {
        self.rate.push(samples, &mut self.waiting);
        let mut out = vec![];
        let ready = self.waiting.len() / FRAME * FRAME;
        let frames: Vec<f32> = self.waiting.drain(..ready).collect();
        for frame in frames.as_chunks::<FRAME>().0 {
            self.frame(*frame, talk, &mut out);
        }
        out
    }

    fn frame(&mut self, raw: [f32; FRAME], talk: Talk, out: &mut Vec<Vec<u8>>) {
        let (clean, speech) = self.clean(&raw);
        let pcm = if self.denoise { clean } else { raw };
        self.level = level(&pcm);
        let speaking = self.gate.open(&pcm, speech);
        let send = match talk {
            Talk::Muted => {
                self.tail = 0;
                false
            }
            Talk::Open => {
                self.tail = TAIL;
                true
            }
            Talk::Released => {
                let more = self.tail > 0;
                self.tail = self.tail.saturating_sub(1);
                more
            }
            Talk::Voice => speaking,
        };
        if !send {
            self.lead.push_back(pcm);
            if self.lead.len() > Gate::LEAD_IN {
                self.lead.pop_front();
            }
            return;
        }
        // With a key, the person decides when speech starts.
        if talk != Talk::Voice {
            self.lead.clear();
        }
        for early in std::mem::take(&mut self.lead) {
            out.push(self.encoder.encode(&early));
        }
        out.push(self.encoder.encode(&pcm));
    }

    fn clean(&mut self, raw: &[f32; FRAME]) -> ([f32; FRAME], f32) {
        let scaled = raw.map(|s| s * SCALE);
        let mut clean = [0.0; FRAME];
        let mut speech = 0f32;
        let steps = scaled.as_chunks::<STEP>().0.iter();
        for (from, to) in steps.zip(clean.as_chunks_mut::<STEP>().0) {
            speech = speech.max(self.denoiser.process_frame(to, from));
        }
        (clean.map(|s| s / SCALE), speech)
    }
}
