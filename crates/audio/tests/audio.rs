use std::f32::consts::TAU;

use gamerune_audio::{
    FRAME, RATE,
    codec::{Decoder, Encoder},
    gate::{Gate, level},
    jitter::{Jitter, Next},
    mixer::Mixer,
    rate::RateConverter,
};

fn tone(hz: f32, rate: usize, n: usize, amp: f32) -> Vec<f32> {
    (0..n)
        .map(|i| amp * (TAU * hz * i as f32 / rate as f32).sin())
        .collect()
}

fn frames(pcm: &[f32]) -> Vec<[f32; FRAME]> {
    pcm.as_chunks::<FRAME>().0.to_vec()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
}

/// Frequency from the number of upward zero crossings.
fn pitch(x: &[f32], rate: usize) -> f32 {
    let ups = x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    ups as f32 * rate as f32 / x.len() as f32
}

fn p(n: u8) -> Vec<u8> {
    vec![n]
}

// Jitter buffer

fn drain(j: &mut Jitter, n: usize) -> Vec<Next> {
    (0..n).map(|_| j.tick()).collect()
}

#[test]
fn shuffled_packets_come_out_in_order() {
    let mut j = Jitter::new();
    for n in [2, 0, 3, 1] {
        j.push(100 + n, p(n as u8));
    }
    assert_eq!(drain(&mut j, 4), [0, 1, 2, 3].map(|n| Next::Packet(p(n))));
}

#[test]
fn it_collects_a_little_before_starting() {
    let mut j = Jitter::new();
    j.push(0, p(0));
    assert_eq!(j.tick(), Next::Quiet);
    j.push(1, p(1));
    j.push(2, p(2));
    assert_eq!(j.tick(), Next::Packet(p(0)));
}

#[test]
fn a_single_packet_is_not_stuck_forever() {
    let mut j = Jitter::new();
    j.push(0, p(0));
    assert!(drain(&mut j, 5).contains(&Next::Packet(p(0))));
}

#[test]
fn a_missing_packet_offers_the_next_one() {
    let mut j = Jitter::new();
    for n in [0, 1, 3, 4] {
        j.push(n, p(n as u8));
    }
    assert_eq!(
        drain(&mut j, 4),
        [
            Next::Packet(p(0)),
            Next::Packet(p(1)),
            Next::Lost { next: Some(p(3)) },
            Next::Packet(p(3))
        ]
    );
}

#[test]
fn late_and_repeated_packets_are_dropped() {
    let mut j = Jitter::new();
    for n in [0, 1, 2, 2, 1] {
        j.push(n, p(n as u8));
    }
    assert_eq!(j.waiting(), 3);
    drain(&mut j, 2);
    j.push(0, p(0));
    assert_eq!(drain(&mut j, 2)[0], Next::Packet(p(2)));
    assert_eq!(j.waiting(), 0);
}

#[test]
fn the_end_of_speech_turns_quiet() {
    let mut j = Jitter::new();
    for n in 0..5 {
        j.push(n, p(n as u8));
    }
    drain(&mut j, 5);
    let after = drain(&mut j, 20);
    let lost = after
        .iter()
        .filter(|n| matches!(n, Next::Lost { .. }))
        .count();
    assert!(lost <= 5, "kept guessing for {lost} frames");
    assert_eq!(after.last(), Some(&Next::Quiet));
}

#[test]
fn speech_resumes_after_a_pause() {
    let mut j = Jitter::new();
    for n in 0..4 {
        j.push(n, p(n as u8));
    }
    drain(&mut j, 30);
    for n in 4..8 {
        j.push(n, p(n as u8));
    }
    assert_eq!(drain(&mut j, 4), [4, 5, 6, 7].map(|n| Next::Packet(p(n))));
}

#[test]
fn a_burst_does_not_leave_lasting_delay() {
    let mut j = Jitter::new();
    for n in 0..30 {
        j.push(n, p(n as u8));
    }
    for n in 30..230u32 {
        j.push(n, p(n as u8));
        j.tick();
    }
    assert!(j.waiting() <= 4, "{} packets behind", j.waiting());
}

#[test]
fn a_restarted_sender_is_heard_again() {
    let mut j = Jitter::new();
    for n in 5000..5010 {
        j.push(n, p(1));
    }
    drain(&mut j, 40);
    for n in 0..4 {
        j.push(n, p(n as u8));
    }
    assert_eq!(j.tick(), Next::Packet(p(0)));
}

// Codec

#[test]
fn a_tone_survives_the_codec() {
    let (mut e, mut d) = (Encoder::new(), Decoder::new());
    let mut out = vec![];
    for f in frames(&tone(300.0, RATE, RATE, 0.3)) {
        let packet = e.encode(&f);
        assert!(
            !packet.is_empty() && packet.len() < 400,
            "{} bytes",
            packet.len()
        );
        out.extend(d.decode(&packet).unwrap());
    }
    let tail = &out[RATE / 2..];
    assert!(
        (pitch(tail, RATE) - 300.0).abs() < 6.0,
        "{}",
        pitch(tail, RATE)
    );
    assert!((0.12..0.3).contains(&rms(tail)), "{}", rms(tail));
}

#[test]
fn garbage_does_not_reach_the_speakers() {
    let mut d = Decoder::new();
    for bytes in [&[][..], &[0xFF; 3], &[7; 2000]] {
        if let Some(pcm) = d.decode(bytes) {
            assert!(pcm.iter().all(|s| s.is_finite()));
        }
    }
}

#[test]
fn a_lost_frame_is_covered() {
    let (mut e, mut d) = (Encoder::new(), Decoder::new());
    let packets: Vec<_> = frames(&tone(200.0, RATE, RATE / 2, 0.3))
        .iter()
        .map(|f| e.encode(f))
        .collect();
    for p in &packets[..15] {
        d.decode(p).unwrap();
    }
    let covered = d.recover(Some(&packets[16]));
    assert!(rms(&covered) > 0.05, "{}", rms(&covered));
    assert!(rms(&d.recover(None)).is_finite());
}

// Mixer

fn speak(m: &mut Mixer<u8>, who: u8, hz: f32, amp: f32) -> Vec<f32> {
    let mut e = Encoder::new();
    let mut out = vec![];
    for (i, f) in frames(&tone(hz, RATE, RATE, amp)).iter().enumerate() {
        m.push(who, i as u32, e.encode(f));
        out.extend(m.mix());
    }
    out
}

#[test]
fn a_loud_crowd_never_clips() {
    let mut m = Mixer::new();
    let mut enc: Vec<_> = (0..9).map(|_| Encoder::new()).collect();
    let src: Vec<_> = (0..9)
        .map(|k| frames(&tone(150.0 + 40.0 * k as f32, RATE, RATE / 2, 0.9)))
        .collect();
    let mut peak = 0f32;
    for i in 0..25 {
        for (k, (e, frames)) in enc.iter_mut().zip(&src).enumerate() {
            m.push(k as u8, i as u32, e.encode(&frames[i]));
        }
        peak = m.mix().iter().fold(peak, |a, s| a.max(s.abs()));
    }
    assert!((0.5..=1.0).contains(&peak), "{peak}");
}

#[test]
fn levels_show_who_speaks() {
    let mut m = Mixer::new();
    speak(&mut m, 7, 300.0, 0.3);
    let now = m.levels();
    assert_eq!(now.len(), 1);
    assert!(now[0].0 == 7 && now[0].1 > 0.4, "{now:?}");
    for _ in 0..50 {
        m.mix();
    }
    assert!(
        m.levels().iter().all(|(_, l)| *l < 0.05),
        "{:?}",
        m.levels()
    );
}

#[test]
fn volume_applies_to_one_person() {
    let mut m = Mixer::new();
    m.set_volume(1, 0.0);
    assert!(rms(&speak(&mut m, 1, 300.0, 0.3)) < 1e-4);
    assert!(rms(&speak(&mut m, 2, 300.0, 0.3)) > 0.1);
}

// Gate

#[test]
fn level_rises_with_loudness() {
    let l = |amp| level(&tone(200.0, RATE, FRAME, amp));
    assert_eq!(level(&[0.0; FRAME]), 0.0);
    assert!(l(0.003) < 0.2);
    assert!(l(0.003) < l(0.03) && l(0.03) < l(0.3));
    assert!(l(1.0) <= 1.0 && l(1.0) > 0.9);
}

#[test]
fn the_gate_ignores_noise_and_single_clicks() {
    let mut g = Gate::new();
    let loud: [f32; FRAME] = tone(200.0, RATE, FRAME, 0.2).try_into().unwrap();
    let faint: [f32; FRAME] = tone(200.0, RATE, FRAME, 0.0005).try_into().unwrap();
    for _ in 0..50 {
        assert!(!g.open(&loud, 0.1), "opened for loud noise");
        assert!(!g.open(&faint, 0.99), "opened for silence");
    }
}

#[test]
fn the_gate_stays_open_through_short_pauses() {
    let mut g = Gate::new();
    let loud: [f32; FRAME] = tone(200.0, RATE, FRAME, 0.2).try_into().unwrap();
    let quiet = [0.0; FRAME];
    assert!((0..3).any(|_| g.open(&loud, 0.95)), "too slow to open");
    assert!(
        (0..10).all(|_| g.open(&quiet, 0.0)),
        "cut off within 200 ms"
    );
    assert!(
        !(0..30).map(|_| g.open(&quiet, 0.0)).last().unwrap(),
        "never closed"
    );
}

// Sample rates

#[test]
fn other_sample_rates_keep_pitch_and_length() {
    for (from, to) in [
        (44_100, 48_000),
        (48_000, 44_100),
        (16_000, 48_000),
        (96_000, 48_000),
        (48_000, 48_000),
    ] {
        let mut r = RateConverter::new(from, to);
        let mut out = vec![];
        // Devices deliver uneven pieces.
        for (i, piece) in tone(440.0, from, from, 0.5).chunks(441).enumerate() {
            let (a, b) = piece.split_at((i * 37) % piece.len());
            r.push(a, &mut out);
            r.push(b, &mut out);
        }
        assert!(
            (out.len() as f32 / to as f32 - 1.0).abs() < 0.05,
            "{from}->{to}: {} samples",
            out.len()
        );
        let tail = &out[to / 2..out.len() - 100];
        assert!(
            (pitch(tail, to) - 440.0).abs() < 8.0,
            "{from}->{to}: {} Hz",
            pitch(tail, to)
        );
        assert!(
            (rms(tail) - 0.354).abs() < 0.03,
            "{from}->{to}: {}",
            rms(tail)
        );
    }
}
