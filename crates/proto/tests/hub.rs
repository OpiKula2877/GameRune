mod common;
use common::*;
use gamerune_proto::{member::MemberEvent, msg::*};

const SQUAD: RoomId = 1;
const QUIET: RoomId = 2;
const TWO: RoomId = 3;

fn plain(text: &str) -> Body {
    Body::Plain(gamerune_proto::say::Said {
        n: 1,
        say: gamerune_proto::say::Say::text(text),
    })
}

#[test]
fn a_stranger_waits_and_learns_nothing_before_being_let_in() {
    let mut w = World::new();
    let dan = w.connect(2);
    assert!(matches!(w.events_of(dan)[..], [MemberEvent::Symbols(_)]));
    assert!(!w.state().peers.iter().any(|p| p.id == dan));
    w.send(w.host, ClientMsg::Admit(dan));
    assert_eq!(w.members_of(LOBBY), [w.host, dan]);
}

#[test]
fn host_and_stranger_see_the_same_symbols() {
    let mut w = World::new();
    let dan = w.connect(2);
    let shown = w.events_of(w.host).into_iter().rev().find_map(|e| match e {
        MemberEvent::Knocks(k) => Some(k),
        _ => None,
    });
    let shown = shown.unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!((shown[0].id, shown[0].name.as_str()), (dan, "p2"));
    assert_eq!(w.events_of(dan)[0], MemberEvent::Symbols(shown[0].symbols));
}

#[test]
fn a_known_device_enters_at_once() {
    let mut w = World::new();
    let dan = w.enter(2);
    w.drop_peer(dan);
    w.events.clear();
    w.connect(2);
    assert_eq!(w.events_of(dan)[0], MemberEvent::Admitted);
    assert!(w.hub.trusted().contains(&dan));
}

#[test]
fn a_waiting_stranger_can_do_nothing() {
    let mut w = World::new();
    let dan = w.connect(2);
    let before = w.state().clone();
    w.send(dan, ClientMsg::Join(SQUAD));
    w.send(dan, ClientMsg::Admit(dan));
    w.send(
        dan,
        ClientMsg::Text {
            room: LOBBY,
            body: plain("hi"),
        },
    );
    assert_eq!(*w.state(), before);
    assert!(w.texts_of(w.host).is_empty());
}

#[test]
fn only_the_host_admits_and_removes() {
    let mut w = World::new();
    let dan = w.enter(2);
    let eva = w.connect(3);
    w.send(dan, ClientMsg::Admit(eva));
    assert!(!w.events_of(eva).contains(&MemberEvent::Admitted));
    w.send(dan, ClientMsg::Remove(w.host));
    assert!(w.state().peer(w.host).is_some());
}

#[test]
fn a_removed_person_must_knock_again() {
    let mut w = World::new();
    let dan = w.enter(2);
    w.send(w.host, ClientMsg::Remove(dan));
    assert_eq!(
        w.events_of(dan).last(),
        Some(&MemberEvent::Refused(Refusal::Removed))
    );
    assert!(w.state().peer(dan).is_none());
    assert!(!w.hub.trusted().contains(&dan));
}

#[test]
fn a_declined_stranger_waits_thirty_seconds() {
    let mut w = World::new();
    let dan = w.connect(2);
    w.send(w.host, ClientMsg::Decline(dan));
    assert_eq!(
        w.events_of(dan).last(),
        Some(&MemberEvent::Refused(Refusal::Declined))
    );
    w.now += 29_000;
    w.connect(2);
    assert_eq!(
        w.events_of(dan).last(),
        Some(&MemberEvent::Refused(Refusal::TryLater))
    );
    w.now += 2_000;
    w.connect(2);
    assert!(matches!(
        w.events_of(dan).last(),
        Some(MemberEvent::Symbols(_))
    ));
}

#[test]
fn at_most_five_strangers_wait() {
    let mut w = World::new();
    let ids: Vec<_> = (2..8).map(|n| w.connect(n)).collect();
    assert!(matches!(
        w.events_of(ids[4]).last(),
        Some(MemberEvent::Symbols(_))
    ));
    assert_eq!(
        w.events_of(ids[5]).last(),
        Some(&MemberEvent::Refused(Refusal::TryLater))
    );
}

#[test]
fn knocking_is_limited_to_ten_a_minute() {
    let mut w = World::new();
    for n in 2..12 {
        let id = w.connect(n);
        w.drop_peer(id);
    }
    let late = w.connect(20);
    assert_eq!(
        w.events_of(late).last(),
        Some(&MemberEvent::Refused(Refusal::TryLater))
    );
    w.now += 61_000;
    let later = w.connect(21);
    assert!(matches!(
        w.events_of(later).last(),
        Some(MemberEvent::Symbols(_))
    ));
}

#[test]
fn the_eleventh_person_is_refused() {
    let mut w = World::new();
    for n in 2..=10 {
        w.now += 10_000;
        w.enter(n);
    }
    w.now += 10_000;
    let eleventh = w.connect(11);
    assert_eq!(
        w.events_of(eleventh).last(),
        Some(&MemberEvent::Refused(Refusal::Full))
    );
}

#[test]
fn another_version_is_refused() {
    let mut w = World::new();
    let mut dan = gamerune_proto::member::Member::new(device(2), w.host, None, "dan");
    let ClientMsg::Hello {
        name, kx, commit, ..
    } = dan.hello()
    else {
        panic!()
    };
    let out = w.hub.handle(
        dan.id(),
        ClientMsg::Hello {
            version: VERSION + 1,
            name,
            kx,
            commit,
        },
        0,
    );
    assert_eq!(out, [(dan.id(), HostMsg::Refused(Refusal::Version))]);
}

#[test]
fn joining_a_room_leaves_the_previous_one() {
    let mut w = World::new();
    let dan = w.enter(2);
    w.join(dan, SQUAD);
    assert_eq!(w.members_of(SQUAD), [dan]);
    w.join(dan, QUIET);
    assert!(w.members_of(SQUAD).is_empty());
    assert_eq!(w.members_of(QUIET), [dan]);
    w.send(dan, ClientMsg::Join(99));
    assert_eq!(w.members_of(QUIET), [dan]);
}

#[test]
fn voice_reaches_only_the_same_room() {
    let mut w = World::new();
    let (dan, eva, leo) = (w.enter(2), w.enter(3), w.enter(4));
    for p in [dan, eva] {
        w.join(p, SQUAD);
    }
    w.join(leo, TWO);
    assert_eq!(w.speak(dan, b"frame"), [eva]);
}

#[test]
fn nobody_speaks_in_the_lobby_or_a_silent_room() {
    let mut w = World::new();
    let (dan, eva) = (w.enter(2), w.enter(3));
    assert!(w.speak(dan, b"frame").is_empty());
    for p in [dan, eva] {
        w.join(p, QUIET);
    }
    assert!(w.speak(dan, b"frame").is_empty());
    // Even a modified app cannot get voice through.
    for room in [LOBBY, SQUAD, QUIET] {
        let p = gamerune_proto::voice::VoicePacket {
            slot: 0,
            room,
            seq: 1,
            key_id: 0,
            payload: vec![1],
        };
        assert_eq!(w.hub.voice(dan, &p.encode()), None);
    }
}

#[test]
fn the_host_stamps_who_is_speaking() {
    let mut w = World::new();
    let (dan, eva) = (w.enter(2), w.enter(3));
    for p in [dan, eva] {
        w.join(p, SQUAD);
    }
    let forged = gamerune_proto::voice::VoicePacket {
        slot: 0,
        room: SQUAD,
        seq: 1,
        key_id: 0,
        payload: vec![1],
    };
    let (_, sent) = w.hub.voice(dan, &forged.encode()).unwrap();
    let slot = w.state().peer(dan).unwrap().slot;
    assert_ne!(slot, 0);
    assert_eq!(
        gamerune_proto::voice::VoicePacket::decode(&sent)
            .unwrap()
            .slot,
        slot
    );
}

#[test]
fn text_reaches_only_the_room() {
    let mut w = World::new();
    let (dan, eva) = (w.enter(2), w.enter(3));
    w.join(dan, SQUAD);
    w.join(w.host, SQUAD);
    w.say(dan, "jdem na to?");
    assert_eq!(w.texts_of(w.host), ["jdem na to?"]);
    assert_eq!(w.texts_of(dan), ["jdem na to?"]);
    assert!(w.texts_of(eva).is_empty());
    // Not from outside either.
    w.send(
        eva,
        ClientMsg::Text {
            room: SQUAD,
            body: plain("boo"),
        },
    );
    assert_eq!(w.texts_of(dan).len(), 1);
}

#[test]
fn empty_and_oversized_text_is_dropped() {
    let mut w = World::new();
    for text in ["", "  \n ", &"a".repeat(MAX_TEXT + 1)] {
        w.send(
            w.host,
            ClientMsg::Text {
                room: LOBBY,
                body: plain(text),
            },
        );
    }
    assert!(w.texts_of(w.host).is_empty());
}

#[test]
fn anyone_creates_rooms_but_only_the_host_changes_them() {
    let mut w = World::new();
    let dan = w.enter(2);
    w.send(
        dan,
        ClientMsg::CreateRoom {
            name: " Raid \n".into(),
            mode: RoomMode::Voice,
        },
    );
    let raid = w.state().rooms.last().unwrap().clone();
    assert_eq!(raid.name, "Raid");
    w.send(
        dan,
        ClientMsg::EditRoom {
            id: raid.id,
            name: "Mine".into(),
            mode: RoomMode::Silent,
        },
    );
    w.send(dan, ClientMsg::DeleteRoom(raid.id));
    assert_eq!(*w.state().rooms.last().unwrap(), raid);
    w.send(
        w.host,
        ClientMsg::EditRoom {
            id: raid.id,
            name: "Raid 2".into(),
            mode: RoomMode::Silent,
        },
    );
    let edited = w.state().room(raid.id).unwrap();
    assert_eq!(
        (edited.name.as_str(), edited.mode),
        ("Raid 2", RoomMode::Silent)
    );
}

#[test]
fn a_private_room_stays_private_and_others_stay_open() {
    let mut w = World::new();
    w.send(
        w.host,
        ClientMsg::EditRoom {
            id: TWO,
            name: "Two".into(),
            mode: RoomMode::Voice,
        },
    );
    w.send(
        w.host,
        ClientMsg::EditRoom {
            id: SQUAD,
            name: "Squad".into(),
            mode: RoomMode::Private,
        },
    );
    assert_eq!(w.state().room(TWO).unwrap().mode, RoomMode::Private);
    assert_eq!(w.state().room(SQUAD).unwrap().mode, RoomMode::Voice);
}

#[test]
fn deleting_a_room_moves_people_to_the_lobby() {
    let mut w = World::new();
    let dan = w.enter(2);
    w.join(dan, SQUAD);
    w.send(w.host, ClientMsg::DeleteRoom(SQUAD));
    assert!(w.state().room(SQUAD).is_none());
    assert_eq!(w.members_of(LOBBY), [w.host, dan]);
    w.send(w.host, ClientMsg::DeleteRoom(LOBBY));
    assert!(w.state().room(LOBBY).is_some());
}

#[test]
fn a_dropped_connection_frees_the_place() {
    let mut w = World::new();
    let dan = w.enter(2);
    w.join(dan, SQUAD);
    w.drop_peer(dan);
    assert!(w.members_of(SQUAD).is_empty());
    assert!(w.state().peer(dan).is_none());
}

#[test]
fn a_returning_member_goes_back_to_their_room() {
    let mut w = World::new();
    let dan = w.enter(2);
    w.join(dan, SQUAD);
    let out = w.hub.disconnect(dan);
    w.deliver(out);
    let hello = w.members.get_mut(&dan).unwrap().hello();
    w.send(dan, hello);
    assert_eq!(w.members_of(SQUAD), [dan]);
}

#[test]
fn names_are_made_safe_to_show() {
    for (raw, clean) in [
        ("  sam ", Some("sam")),
        ("řehoř", Some("řehoř")),
        ("a\nb\tc", Some("a b c")),
        ("x\u{202E}y\u{200B}z", Some("xyz")),
        ("", None),
        (" \n\u{200B} ", None),
        ("👩‍🚀 eva", Some("👩‍🚀 eva")),
    ] {
        assert_eq!(clean_name(raw).as_deref(), clean, "{raw:?}");
    }
    assert_eq!(clean_name(&"ř".repeat(60)).unwrap(), "ř".repeat(24));
    // One visible character must not smuggle in kilobytes.
    assert!(
        clean_name(&format!("a{}", "\u{301}".repeat(5000)))
            .unwrap()
            .len()
            < 200
    );
}

#[test]
fn messages_with_trailing_bytes_are_refused() {
    let mut bytes = encode(&ClientMsg::Join(1));
    assert_eq!(decode::<ClientMsg>(&bytes), Some(ClientMsg::Join(1)));
    bytes.push(0);
    assert_eq!(decode::<ClientMsg>(&bytes), None);
}
