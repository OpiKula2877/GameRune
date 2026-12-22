//! Decides whether someone is speaking.

use crate::FRAME;

/// Loudness of a frame as 0 to 1, spread evenly over what the ear notices:
/// 0 is -60 dB and quieter, 1 is the loudest possible.
pub fn level(pcm: &[f32]) -> f32 {
    let power = pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len().max(1) as f32;
    if power <= 0.0 {
        return 0.0;
    }
    ((10.0 * power.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
}

const SPEECH: f32 = 0.6;
const LOUD_ENOUGH: f32 = 0.15;
/// Speech must last this many frames, so a click does not open the gate.
const TO_OPEN: u32 = 2;
/// Pauses up to 300 ms belong to the sentence.
const HOLD: u32 = 15;

#[derive(Default)]
pub struct Gate {
    speech_frames: u32,
    hold: u32,
}

impl Gate {
    /// Frames to send from just before the gate opened, so the first sound of
    /// a word is not lost.
    pub const LEAD_IN: usize = TO_OPEN as usize + 1;

    pub fn new() -> Self {
        Self::default()
    }

    /// `speech` is the denoiser's estimate that this frame is speech, 0 to 1.
    pub fn open(&mut self, pcm: &[f32; FRAME], speech: f32) -> bool {
        if speech > SPEECH && level(pcm) > LOUD_ENOUGH {
            self.speech_frames += 1;
            if self.speech_frames >= TO_OPEN {
                self.hold = HOLD;
                return true;
            }
        } else {
            self.speech_frames = 0;
        }
        self.hold = self.hold.saturating_sub(1);
        self.hold > 0
    }
}
