//! Converts between the device's sample rate and ours.

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

pub struct RateConverter {
    /// `None` when both rates are the same.
    fft: Option<Fft<f32>>,
    waiting: Vec<f32>,
    done: Vec<f32>,
}

impl RateConverter {
    pub fn new(from: usize, to: usize) -> Self {
        // Pieces of 10 ms keep the added delay small.
        let fft = (from != to)
            .then(|| Fft::new(from, to, from / 100, 1, FixedSync::Input).ok())
            .flatten();
        let done = vec![0.0; fft.as_ref().map_or(0, |f| f.output_frames_max())];
        Self {
            fft,
            waiting: vec![],
            done,
        }
    }

    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        let Some(fft) = &mut self.fft else {
            out.extend(input);
            return;
        };
        self.waiting.extend(input);
        let mut used = 0;
        loop {
            let need = fft.input_frames_next();
            let Some(piece) = self.waiting.get(used..used + need) else {
                break;
            };
            let room = self.done.len();
            let (Ok(from), Ok(mut to)) = (
                InterleavedSlice::new(piece, 1, need),
                InterleavedSlice::new_mut(&mut self.done, 1, room),
            ) else {
                break;
            };
            let Ok((_, made)) = fft.process_into_buffer(&from, &mut to, None) else {
                break;
            };
            out.extend(&self.done[..made]);
            used += need;
        }
        self.waiting.drain(..used);
    }
}
