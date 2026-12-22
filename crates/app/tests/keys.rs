use std::{sync::mpsc::channel, time::Duration};

use gamerune::keys::{Key, Keys, Tracker};

const V: Key = Key::Board(0x56);
const B: Key = Key::Board(0x42);

#[test]
fn only_the_watched_key_is_reported() {
    let mut t = Tracker::default();
    t.watch(Some(V));
    assert_eq!(t.input(B, true), None);
    assert_eq!(t.input(V, true), Some(true));
    assert_eq!(t.input(V, false), Some(false));
}

#[test]
fn holding_a_key_reports_it_once() {
    let mut t = Tracker::default();
    t.watch(Some(V));
    assert_eq!(t.input(V, true), Some(true));
    assert_eq!(t.input(V, true), None);
    assert_eq!(t.input(V, false), Some(false));
    assert_eq!(t.input(V, false), None);
}

#[test]
fn changing_the_key_while_held_releases_it() {
    let mut t = Tracker::default();
    t.watch(Some(V));
    t.input(V, true);
    assert_eq!(t.watch(Some(B)), Some(false));
    assert_eq!(t.input(V, false), None);
    assert_eq!(t.watch(None), None);
}

#[test]
fn a_release_that_windows_never_sent_is_noticed() {
    let mut t = Tracker::default();
    t.watch(Some(V));
    t.input(V, true);
    assert_eq!(t.check(|_| true), None);
    assert_eq!(t.check(|_| false), Some(false));
    assert_eq!(t.check(|_| false), None);
}

#[test]
fn left_and_right_modifiers_differ() {
    assert_eq!(Key::from_board(0x10, 0x36, false), Key::Board(0xA1));
    assert_eq!(Key::from_board(0x10, 0x2A, false), Key::Board(0xA0));
    assert_eq!(Key::from_board(0x11, 0x1D, true), Key::Board(0xA3));
    assert_eq!(Key::from_board(0x11, 0x1D, false), Key::Board(0xA2));
    assert_eq!(Key::from_board(0x12, 0x38, true), Key::Board(0xA5));
    assert_eq!(Key::from_board(0x56, 0x2F, false), V);
}

#[test]
fn keys_have_names_people_know() {
    assert_eq!(V.name(), "V");
    assert_eq!(Key::Mouse(4).name(), "Mouse 4");
    assert!(!Key::Board(0xA3).name().is_empty());
    assert_ne!(Key::Board(0xA3).name(), Key::Board(0xA2).name());
}

/// Presses F24, which no program uses, and expects it without having focus.
#[test]
#[ignore = "presses a real key"]
fn a_key_is_heard_without_focus() {
    let (tx, rx) = channel();
    let keys = Keys::start(move |down| {
        let _ = tx.send(down);
    });
    keys.watch(Some(Key::Board(0x87)));
    std::thread::sleep(Duration::from_millis(300));
    gamerune::keys::press_for_test(0x87, true);
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(true));
    gamerune::keys::press_for_test(0x87, false);
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(false));
}
