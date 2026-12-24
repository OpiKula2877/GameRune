//! How long a sound takes from one person's microphone samples to the other
//! person's speaker samples, over real connections on this computer. The sound
//! devices add their own buffers on both sides, which this cannot see.

use std::{
    collections::HashSet,
    sync::mpsc::channel,
    time::{Duration, Instant},
};

use gamerune_audio::{
    FRAME, RATE,
    capture::{Capture, Talk},
    gate::level,
    mixer::Mixer,
};
use gamerune_net::*;
use gamerune_proto::{SecretKey, member::MemberEvent, msg::RoomMode, say::Badge};

#[test]
#[ignore = "measures time, so it needs a quiet computer"]
fn voice_arrives_quickly() {
    let key = |n| SecretKey::from_bytes(&[n; 32]);
    let (host_net, guest_net) = (Net::local(key(1)).unwrap(), Net::local(key(2)).unwrap());
    let (tx, heard) = channel();
    let host = host_net.host(
        HostOptions {
            badge: Badge { sign: 1, color: 1 },
            look: 0,
            name: "a".into(),
            server: "s".into(),
            rooms: vec![("Two".into(), RoomMode::Private)],
            code: HostCode::None,
            trusted: HashSet::from([key(2).public()]),
        },
        Box::new(move |e| drop(tx.send(e))),
    );
    let (tx, seen) = channel();
    let target = Target::Address(host_net.local_addr().unwrap());
    let name = "b".into();
    let guest = guest_net.join(
        JoinOptions {
            name,
            target,
            badge: Badge { sign: 1, color: 1 },
        },
        Box::new(move |e| drop(tx.send(e))),
    );
    let until = |wanted: &dyn Fn(&Event) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if wanted(&seen.recv_timeout(left).expect("nothing came in time")) {
                return;
            }
        }
    };
    until(&|e| matches!(e, Event::Phase(Phase::Inside)));
    host.send(Command::Join(1));
    guest.send(Command::Join(1));
    until(&|e| matches!(e, Event::Member(MemberEvent::State(s)) if s.rooms[1].members.len() == 2));
    std::thread::sleep(Duration::from_millis(300));

    let start = Instant::now();
    let speak_at = Duration::from_millis(1000);
    let speaker = std::thread::spawn(move || {
        let mut capture = Capture::new(RATE);
        // Windows hands over 10 ms at a time.
        for block in 1..200_u32 {
            let due = Duration::from_millis(10) * block;
            std::thread::sleep(due.saturating_sub(start.elapsed()));
            let samples: Vec<f32> = (0..FRAME / 2)
                .map(|i| {
                    let at = f64::from(block - 1) * 0.01 + i as f64 / RATE as f64;
                    let on = at >= speak_at.as_secs_f64();
                    if on {
                        (at * 440.0 * std::f64::consts::TAU).sin() as f32 * 0.5
                    } else {
                        0.0
                    }
                })
                .collect();
            // Noise suppression would take a steady tone away.
            capture.set_denoise(false);
            for packet in capture.push(&samples, Talk::Open) {
                guest.send(Command::Voice(packet));
            }
        }
    });

    let mut mixer = Mixer::new();
    for tick in 1..100_u32 {
        let due = Duration::from_millis(20) * tick;
        std::thread::sleep(due.saturating_sub(start.elapsed()));
        for event in heard.try_iter() {
            if let Event::Voice(h) = event {
                mixer.push(*h.from.as_bytes(), h.seq, h.opus);
            }
        }
        if level(&mixer.mix()) > 0.1 {
            let delay = start.elapsed().checked_sub(speak_at).unwrap();
            println!("microphone to speaker without the devices: {delay:?}");
            assert!(delay < Duration::from_millis(120), "{delay:?}");
            speaker.join().unwrap();
            return;
        }
    }
    panic!("nothing was heard");
}
