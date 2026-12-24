mod common;
use common::*;
use gamerune_proto::{
    PeerId, SecretKey,
    code::Code,
    member::{Member, MemberEvent},
    msg::*,
    sas::{self, SasInput},
    voice::VoicePacket,
};

const SQUAD: RoomId = 1;
const TWO: RoomId = 3;

fn pair(w: &mut World) -> (PeerId, PeerId) {
    let (dan, eva) = (w.enter(2), w.enter(3));
    w.join(dan, TWO);
    w.join(eva, TWO);
    (dan, eva)
}

#[test]
fn symbols_change_with_every_input() {
    let (host, guest, other) = (device(1).public(), device(2).public(), device(3).public());
    let s = |code: &str, host: PeerId, guest: PeerId, h: u8, g: u8| {
        sas::symbols(&SasInput {
            code,
            host,
            guest,
            host_nonce: [h; 32],
            guest_nonce: [g; 32],
        })
    };
    let base = s("14354", host, guest, 7, 8);
    assert!(base.iter().all(|i| (*i as usize) < sas::SYMBOLS));
    for changed in [
        s("14355", host, guest, 7, 8),
        // Someone in the middle has to use their own device keys.
        s("14354", other, guest, 7, 8),
        s("14354", host, other, 7, 8),
        s("14354", host, guest, 9, 8),
        s("14354", host, guest, 7, 9),
    ] {
        assert_ne!(changed, base);
    }
}

#[test]
fn a_changed_reveal_is_refused() {
    let mut w = World::new();
    let mut dan = Member::new(device(2), w.host, Some(code()), "dan");
    let out = w.hub.handle(dan.id(), dan.hello(), 0);
    assert!(matches!(out[..], [(_, HostMsg::Challenge(_))]));
    let out = w.hub.handle(dan.id(), ClientMsg::Reveal([9; 32]), 0);
    assert_eq!(out, [(dan.id(), HostMsg::Refused(Refusal::Declined))]);
}

#[test]
fn members_of_a_private_room_read_and_hear_each_other() {
    let mut w = World::new();
    let (dan, eva) = pair(&mut w);
    w.say(dan, "tajné");
    assert_eq!(w.texts_of(eva), ["tajné"]);
    assert_eq!(w.speak(dan, b"frame"), [eva]);
    assert_eq!(w.speak(eva, b"other"), [dan]);
}

#[test]
fn the_host_outside_sees_only_sealed_bytes() {
    let mut w = World::new();
    let (dan, _) = pair(&mut w);
    w.say(dan, "very secret plan");
    for m in &w.wire {
        let bytes = encode(m);
        assert!(!bytes.windows(6).any(|b| b == b"secret"), "{m:?}");
    }
    let packet = w
        .members
        .get_mut(&dan)
        .unwrap()
        .voice(b"opus voice frame")
        .unwrap();
    assert!(!packet.windows(5).any(|b| b == b"voice"));
    // Even with everything that crossed the wire, the host's member has no key.
    let (_, stamped) = w.hub.voice(dan, &packet).unwrap();
    assert_eq!(
        w.members.get_mut(&w.host).unwrap().open_voice(&stamped),
        None
    );
}

#[test]
fn someone_who_left_cannot_follow_the_conversation() {
    let mut w = World::new();
    let (dan, eva) = pair(&mut w);
    let leo = w.enter(4);
    w.join(leo, TWO);
    let mut spy = w.members.remove(&leo).unwrap();
    let out = w.hub.disconnect(leo);
    w.deliver(out);
    let packet = w
        .members
        .get_mut(&dan)
        .unwrap()
        .voice(b"after leo")
        .unwrap();
    let (targets, stamped) = w.hub.voice(dan, &packet).unwrap();
    assert_eq!(targets, [eva]);
    assert_eq!(spy.open_voice(&stamped), None);
    assert!(
        w.members
            .get_mut(&eva)
            .unwrap()
            .open_voice(&stamped)
            .is_some()
    );
}

#[test]
fn someone_who_joins_cannot_read_what_came_before() {
    let mut w = World::new();
    let (dan, _) = pair(&mut w);
    let early = w.members.get_mut(&dan).unwrap().voice(b"early").unwrap();
    let (_, stamped) = w.hub.voice(dan, &early).unwrap();
    let leo = w.enter(4);
    w.join(leo, TWO);
    assert_eq!(w.members.get_mut(&leo).unwrap().open_voice(&stamped), None);
}

#[test]
fn replayed_and_altered_frames_are_refused() {
    let mut w = World::new();
    let (dan, eva) = pair(&mut w);
    let packets: Vec<_> = (0..3u8)
        .map(|i| w.members.get_mut(&dan).unwrap().voice(&[i]).unwrap())
        .map(|p| w.hub.voice(dan, &p).unwrap().1)
        .collect();
    let eva = w.members.get_mut(&eva).unwrap();
    // Out of order is normal, twice is not.
    assert!(eva.open_voice(&packets[2]).is_some());
    assert!(eva.open_voice(&packets[0]).is_some());
    assert!(eva.open_voice(&packets[0]).is_none());
    assert!(eva.open_voice(&packets[2]).is_none());
    for at in 1..packets[1].len() {
        let mut bad = packets[1].clone();
        bad[at] ^= 1;
        assert!(eva.open_voice(&bad).is_none(), "byte {at}");
    }
    assert!(eva.open_voice(&packets[1]).is_some());
}

#[test]
fn a_frame_cannot_be_passed_off_as_someone_elses() {
    let mut w = World::new();
    let (dan, eva) = pair(&mut w);
    let leo = w.enter(4);
    w.join(leo, TWO);
    let packet = w.members.get_mut(&dan).unwrap().voice(b"hi").unwrap();
    let mut forged = VoicePacket::decode(&packet).unwrap();
    forged.slot = w.state().peer(leo).unwrap().slot;
    assert!(
        w.members
            .get_mut(&eva)
            .unwrap()
            .open_voice(&forged.encode())
            .is_none()
    );
}

#[test]
fn crossed_joins_end_on_one_key() {
    let mut w = World::new();
    let ids = [w.enter(2), w.enter(3), w.enter(4)];
    // All three requests reach the host before any answer is delivered.
    let mut late = vec![];
    for id in ids {
        let msg = w.members.get_mut(&id).unwrap().join(TWO);
        late.push(w.hub.handle(id, msg, 0));
    }
    for out in late {
        w.deliver(out);
    }
    for id in ids {
        let mut heard = w.speak(id, b"all?");
        heard.sort();
        let mut others: Vec<_> = ids.into_iter().filter(|i| *i != id).collect();
        others.sort();
        assert_eq!(heard, others);
    }
}

#[test]
fn a_key_card_signed_by_another_device_gets_no_key() {
    let mut w = World::new();
    let dan = w.enter(2);
    w.join(dan, TWO);
    // The host's program swaps eva's key exchange key for its own.
    let eva = w.enter(3);
    let mut state = w.state().clone();
    let mallory: SecretKey = device(9);
    let ClientMsg::Hello { kx: fake, .. } = Member::new(mallory, w.host, None, "m").hello() else {
        panic!()
    };
    state.peers.iter_mut().find(|p| p.id == eva).unwrap().kx = fake;
    state
        .rooms
        .iter_mut()
        .for_each(|r| r.members.retain(|m| *m != eva));
    state
        .rooms
        .iter_mut()
        .find(|r| r.id == TWO)
        .unwrap()
        .members
        .push(eva);
    let out = w
        .members
        .get_mut(&dan)
        .unwrap()
        .handle(HostMsg::State(state));
    for o in out {
        if let gamerune_proto::member::MemberOut::Send(ClientMsg::RoomKey(k)) = o {
            assert!(k.sealed.iter().all(|(p, _)| *p != eva));
        }
    }
}

#[test]
fn an_old_key_message_cannot_be_replayed() {
    let mut w = World::new();
    let (dan, eva) = pair(&mut w);
    let old = w.wire.iter().rev().find_map(|m| match m {
        ClientMsg::RoomKey(k) => Some(k.clone()),
        _ => None,
    });
    let leo = w.enter(4);
    w.join(leo, TWO);
    w.members.get_mut(&eva).unwrap().handle(HostMsg::RoomKey {
        from: dan,
        key: old.unwrap(),
    });
    assert_eq!(w.speak(dan, b"still fine").len(), 2);
    assert_eq!(w.speak(eva, b"still fine").len(), 2);
}

#[test]
fn turning_a_private_room_open_makes_members_leave() {
    let mut w = World::new();
    let (dan, _) = pair(&mut w);
    let mut state = w.members[&dan].snapshot().unwrap().clone();
    state.rooms.iter_mut().find(|r| r.id == TWO).unwrap().mode = RoomMode::Voice;
    let m = w.members.get_mut(&dan).unwrap();
    let out = m.handle(HostMsg::State(state));
    assert!(
        out.contains(&gamerune_proto::member::MemberOut::Send(ClientMsg::Join(
            LOBBY
        )))
    );
    assert!(out.contains(&gamerune_proto::member::MemberOut::Event(
        MemberEvent::PrivacyLost
    )));
    assert_eq!(m.voice(b"nothing gets out"), None);
    assert_eq!(m.text("nothing gets out"), None);
}

#[test]
fn a_plain_message_in_a_private_room_is_flagged() {
    let mut w = World::new();
    let (dan, eva) = pair(&mut w);
    let msg = HostMsg::Text {
        room: TWO,
        from: dan,
        at_ms: 0,
        body: Body::Plain(gamerune_proto::say::Said {
            n: 1,
            say: gamerune_proto::say::Say::text("not from dan"),
        }),
    };
    w.deliver(vec![(eva, msg)]);
    assert!(w.texts_of(eva).is_empty());
    assert_eq!(
        w.events_of(eva).last(),
        Some(&MemberEvent::Unreadable {
            room: TWO,
            from: dan
        })
    );
}

#[test]
fn open_rooms_work_without_keys() {
    let mut w = World::new();
    let (dan, eva) = (w.enter(2), w.enter(3));
    w.join(dan, SQUAD);
    w.join(eva, SQUAD);
    let packet = w.members.get_mut(&dan).unwrap().voice(b"x").unwrap();
    assert_eq!(VoicePacket::decode(&packet).unwrap().key_id, 0);
    let _ = Code::parse("143.54");
}
