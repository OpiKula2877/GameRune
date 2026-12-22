//! Opens the real microphone and speakers for a second. Nothing is recorded,
//! sent or played.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::Duration,
};

use gamerune_audio::{
    capture::Talk,
    engine::{Choice, Engine, devices},
};

#[test]
#[ignore = "needs a microphone and speakers"]
fn the_default_devices_run_in_real_time() {
    let found = devices();
    println!("{} in, {} out", found.inputs.len(), found.outputs.len());
    let packets = Arc::new(AtomicUsize::new(0));
    let count = packets.clone();
    let engine = Engine::start(Choice::default(), move |_| {
        count.fetch_add(1, Relaxed);
    });
    engine.set_talk(Talk::Open);
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(engine.working(), (true, true));
    let before = packets.load(Relaxed);
    std::thread::sleep(Duration::from_secs(1));
    let sent = packets.load(Relaxed) - before;
    // 50 packets a second, give or take one block of samples.
    assert!((47..=53).contains(&sent), "{sent} packets");
}
