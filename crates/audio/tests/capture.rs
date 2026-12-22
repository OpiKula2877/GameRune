use gamerune_audio::{
    FRAME, RATE,
    capture::{Capture, Talk},
    codec::Decoder,
};

fn tone(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| 0.3 * (std::f32::consts::TAU * 220.0 * i as f32 / RATE as f32).sin())
        .collect()
}

#[test]
fn holding_the_key_sends_every_frame() {
    let mut c = Capture::new(RATE);
    c.set_denoise(false);
    assert_eq!(c.push(&tone(FRAME * 10), Talk::Open).len(), 10);
}

#[test]
fn nothing_is_sent_while_silent() {
    let mut c = Capture::new(RATE);
    assert!(c.push(&tone(FRAME * 50), Talk::Muted).is_empty());
    assert!(c.push(&tone(FRAME * 50), Talk::Released).is_empty());
}

#[test]
fn releasing_the_key_keeps_the_last_syllable() {
    let mut c = Capture::new(RATE);
    c.push(&tone(FRAME * 10), Talk::Open);
    let tail = c.push(&tone(FRAME * 50), Talk::Released).len();
    assert!((3..=10).contains(&tail), "{tail} frames");
}

#[test]
fn muting_stops_at_once() {
    let mut c = Capture::new(RATE);
    c.push(&tone(FRAME * 10), Talk::Open);
    assert!(c.push(&tone(FRAME * 10), Talk::Muted).is_empty());
}

#[test]
fn small_pieces_add_up() {
    let mut c = Capture::new(RATE);
    let sent: usize = tone(FRAME * 10)
        .chunks(77)
        .map(|p| c.push(p, Talk::Open).len())
        .sum();
    assert_eq!(sent, 10);
}

#[test]
fn a_44100_hz_microphone_keeps_real_time() {
    let mut c = Capture::new(44_100);
    let sent = c.push(&vec![0.1; 44_100 * 2], Talk::Open).len();
    assert!((97..=100).contains(&sent), "{sent} packets in 2 s");
}

#[test]
fn voice_activation_ignores_silence_and_hiss() {
    let mut c = Capture::new(RATE);
    let mut seed = 1u32;
    let hiss: Vec<f32> = (0..FRAME * 100)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed as f32 / u32::MAX as f32 - 0.5) * 0.02
        })
        .collect();
    // The denoiser needs a moment to learn the background.
    c.push(&hiss, Talk::Voice);
    let sent = c.push(&hiss, Talk::Voice).len();
    assert!(sent <= 5, "sent {sent} of 100 frames of hiss");
}

#[test]
fn packets_are_valid_opus() {
    let mut c = Capture::new(RATE);
    let mut d = Decoder::new();
    for p in c.push(&tone(FRAME * 5), Talk::Open) {
        assert!(d.decode(&p).is_some());
    }
}

/// Speech made by Windows' own synthesizer; not in the repository.
#[test]
fn voice_activation_passes_speech() {
    let Some(path) = std::env::var_os("GAMERUNE_SPEECH_WAV") else {
        eprintln!("SKIPPED: GAMERUNE_SPEECH_WAV is not set");
        return;
    };
    let bytes = std::fs::read(path).unwrap();
    let at = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
    let pcm: Vec<f32> = bytes[at..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
        .collect();
    let mut c = Capture::new(RATE);
    let sent = c.push(&pcm, Talk::Voice).len();
    let all = pcm.len() / FRAME;
    eprintln!("sent {sent} of {all} frames");
    assert!(sent * 100 / all > 60, "sent only {sent} of {all}");
}
