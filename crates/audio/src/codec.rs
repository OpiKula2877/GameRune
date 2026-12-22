//! Opus, 48 kHz mono, 20 ms per packet.

use opus_rs::{Application, OpusDecoder, OpusEncoder, Signal};

use crate::{FRAME, RATE};

const BITRATE: i32 = 32_000;
const MAX_PACKET: usize = 1275;

pub struct Encoder(OpusEncoder);

impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Encoder {
    pub fn new() -> Self {
        let mut enc = OpusEncoder::new(RATE as i32, 1, Application::Voip)
            .expect("48 kHz mono is a valid Opus format");
        enc.bitrate_bps = BITRATE;
        // Each packet also carries a rough copy of the one before it.
        enc.use_inband_fec = true;
        enc.packet_loss_perc = 10;
        enc.set_signal(Signal::Voice);
        Self(enc)
    }

    /// Returns an empty packet if the codec fails, which receivers conceal.
    pub fn encode(&mut self, pcm: &[f32; FRAME]) -> Vec<u8> {
        let mut out = vec![0; MAX_PACKET];
        let len = self.0.encode(pcm, FRAME, &mut out).unwrap_or(0);
        out.truncate(len);
        out
    }
}

pub struct Decoder(OpusDecoder);

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub fn new() -> Self {
        Self(OpusDecoder::new(RATE as i32, 1).expect("48 kHz mono is a valid Opus format"))
    }

    pub fn decode(&mut self, packet: &[u8]) -> Option<[f32; FRAME]> {
        if packet.len() > MAX_PACKET {
            return None;
        }
        let mut out = [0.0; FRAME];
        self.0.decode(packet, FRAME, &mut out).ok()?;
        out.iter().all(|s| s.is_finite()).then_some(out)
    }

    /// Rebuilds a lost frame, from the next packet if there is one.
    pub fn recover(&mut self, next: Option<&[u8]>) -> [f32; FRAME] {
        let mut out = [0.0; FRAME];
        let done = match next {
            Some(packet) => self.0.decode_fec(packet, FRAME, &mut out),
            None => self.0.decode(&[], FRAME, &mut out),
        };
        if done.is_err() || out.iter().any(|s| !s.is_finite()) {
            return [0.0; FRAME];
        }
        out
    }
}
