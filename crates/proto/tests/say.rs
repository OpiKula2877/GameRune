//! Pictures, polls, reactions and looks.

mod common;

use common::World;
use gamerune_proto::{PeerId, member::MemberEvent, msg::*, say::*};

const SQUAD: RoomId = 1;

fn say(w: &mut World, who: PeerId, say: Say) -> u64 {
    let msg = w.members.get_mut(&who).unwrap().say(say).unwrap();
    w.send(who, msg);
    let events = w.events_of(who);
    let said = events.iter().rev().find_map(|e| match e {
        MemberEvent::Text { said, .. } => Some(said.n),
        _ => None,
    });
    said.unwrap()
}

fn heard(w: &World, who: PeerId) -> Vec<(PeerId, Say)> {
    let texts = w.events_of(who).into_iter().filter_map(|e| match e {
        MemberEvent::Text { from, said, .. } => Some((from, said.say)),
        _ => None,
    });
    texts.collect()
}

fn picture(bytes: usize) -> Say {
    Say::Picture {
        jpeg: vec![7; bytes],
        width: 640,
        height: 480,
    }
}

fn private(w: &mut World) -> RoomId {
    let mode = RoomMode::Private;
    let name = "Den".into();
    w.send(w.host, ClientMsg::CreateRoom { name, mode });
    w.state().rooms.last().unwrap().id
}

#[test]
fn everything_arrives_in_open_and_private_rooms() {
    let mut w = World::new();
    let (dan, eva) = (w.enter(2), w.enter(3));
    let den = private(&mut w);
    for room in [SQUAD, den] {
        w.join(dan, room);
        w.join(eva, room);
        w.events.clear();
        let n = say(&mut w, dan, picture(MAX_PICTURE));
        let to = Mark { from: dan, n };
        let sent = [
            Say::Poll {
                question: "When?".into(),
                options: vec!["Now".into(), "Later".into()],
            },
            Say::Roll {
                sides: 20,
                value: 20,
            },
            Say::React {
                to,
                face: 3,
                on: true,
            },
            Say::Text {
                text: "look".into(),
                reply: Some(to),
                covered: true,
            },
            Say::Unsay(n),
        ];
        for s in &sent {
            say(&mut w, dan, s.clone());
        }
        let got = heard(&w, eva);
        assert_eq!(got.len(), 6);
        assert_eq!(got[0], (dan, picture(MAX_PICTURE)));
        assert!(got[1..].iter().map(|(_, s)| s).eq(&sent));
    }
}

#[test]
fn nonsense_is_dropped_even_where_the_host_cannot_look() {
    let mut w = World::new();
    let (dan, eva) = (w.enter(2), w.enter(3));
    let den = private(&mut w);
    let to = Mark { from: dan, n: 1 };
    let nonsense = [
        Say::text(" "),
        picture(0),
        picture(MAX_PICTURE + 1),
        Say::Picture {
            jpeg: vec![1],
            width: MAX_SIDE + 1,
            height: 1,
        },
        Say::Poll {
            question: "Only one?".into(),
            options: vec!["Yes".into()],
        },
        Say::Roll { sides: 6, value: 7 },
        Say::Roll { sides: 6, value: 0 },
        Say::React {
            to,
            face: FACES,
            on: true,
        },
        Say::Vote {
            to,
            option: Some(MAX_OPTIONS as u8),
        },
    ];
    for room in [SQUAD, den] {
        w.join(dan, room);
        w.join(eva, room);
        for s in &nonsense {
            assert!(!s.is_fine(), "{s:?}");
            let msg = w.members.get_mut(&dan).unwrap().say(s.clone()).unwrap();
            w.send(dan, msg);
        }
        assert!(heard(&w, eva).is_empty());
    }
}

#[test]
fn nobody_can_flood_the_others_with_pictures() {
    let mut w = World::new();
    let dan = w.enter(2);
    w.join(dan, SQUAD);
    w.join(w.host, SQUAD);
    for _ in 0..20 {
        let msg = w.members.get_mut(&dan).unwrap().say(picture(100_000));
        w.send(dan, msg.unwrap());
    }
    assert_eq!(heard(&w, w.host).len(), 5);
    // Words still get through.
    w.say(dan, "sorry");
    assert_eq!(heard(&w, w.host).len(), 6);
}

#[test]
fn a_badge_is_seen_by_all_and_survives_a_new_connection() {
    let mut w = World::new();
    let dan = w.enter(2);
    assert_eq!(w.state().peer(dan).unwrap().badge, Badge::of(dan));
    let badge = Badge { sign: 4, color: 2 };
    let msg = w.members.get_mut(&dan).unwrap().wear(badge);
    w.send(dan, msg);
    assert_eq!(w.state().peer(dan).unwrap().badge, badge);
    let hello = w.members.get_mut(&dan).unwrap().hello();
    w.send(dan, hello);
    assert_eq!(w.state().peer(dan).unwrap().badge, badge);
}

#[test]
fn only_the_host_changes_the_look() {
    let mut w = World::new();
    let dan = w.enter(2);
    w.send(dan, ClientMsg::Look(3));
    assert_eq!(w.state().look, 0);
    w.send(w.host, ClientMsg::Look(3));
    assert_eq!(w.state().look, 3);
}
