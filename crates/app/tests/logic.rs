//! The parts of the window that need neither a screen nor a network.

use std::collections::HashSet;

use gamerune::{
    call::{Call, Effect, MAX_LINES},
    keys::Key,
    settings::Settings,
    slash::{self, Slash, Typed},
    symbols,
    text::{CS, EN, Lang},
    voice::{TalkMode, TalkState},
};
use gamerune_audio::capture::Talk;
use gamerune_net::{Event, Phase, store::Store};
use gamerune_proto::{PeerId, SecretKey, member::MemberEvent, msg::*, seal::KxKeys};

fn key(n: u8) -> SecretKey {
    SecretKey::from_bytes(&[n; 32])
}

fn id(n: u8) -> PeerId {
    key(n).public()
}

fn peer(n: u8, name: &str) -> Peer {
    Peer {
        id: id(n),
        slot: n,
        name: name.into(),
        muted: false,
        deafened: false,
        kx: KxKeys::new(&key(n)).card.clone(),
    }
}

/// Device 1 hosts. Everyone listed sits in the squad.
fn squad(people: &[(u8, &str)]) -> Snapshot {
    Snapshot {
        server: "Friday squad".into(),
        host: id(1),
        rooms: vec![
            Room {
                id: LOBBY,
                name: String::new(),
                mode: RoomMode::Silent,
                members: vec![],
            },
            Room {
                id: 1,
                name: "Squad".into(),
                mode: RoomMode::Voice,
                members: people.iter().map(|p| id(p.0)).collect(),
            },
        ],
        peers: people.iter().map(|(n, name)| peer(*n, name)).collect(),
    }
}

fn state(people: &[(u8, &str)]) -> Event {
    Event::Member(MemberEvent::State(squad(people)))
}

fn says(from: u8, text: &str) -> Event {
    Event::Member(MemberEvent::Text {
        room: 1,
        from: id(from),
        at_ms: 5,
        text: text.into(),
    })
}

#[test]
fn both_languages_fill_in_the_same_blanks() {
    assert!((EN.message_hint)("Squad").contains("Squad"));
    assert!((CS.message_hint)("Squad").contains("Squad"));
    assert!((EN.direct)(18).contains("18"));
    assert!((CS.direct)(18).contains("18"));
    assert_eq!(Lang::default(), Lang::En);
    assert_eq!(Lang::Cs.text().settings, "Nastavení");
}

#[test]
fn days_are_counted_in_words() {
    assert_eq!((EN.last_joined)(0), "Last joined today");
    assert_eq!((EN.last_joined)(1), "Last joined yesterday");
    assert_eq!((EN.last_joined)(6), "Last joined 6 days ago");
    assert_eq!((CS.last_joined)(1), "Naposledy včera");
}

#[test]
fn every_symbol_is_different_in_both_languages() {
    let all = &symbols::ALL;
    assert_eq!(all.len(), gamerune_proto::sas::SYMBOLS);
    let distinct = |f: fn(&symbols::Symbol) -> String| all.iter().map(f).collect::<HashSet<_>>();
    assert_eq!(distinct(|s| s.picture.into()).len(), all.len());
    assert_eq!(distinct(|s| s.en.into()).len(), all.len());
    assert_eq!(distinct(|s| s.cs.into()).len(), all.len());
}

#[test]
fn a_line_is_text_unless_it_starts_with_a_known_command() {
    assert_eq!(slash::read("  jdem?  "), Typed::Text("jdem?".into()));
    assert_eq!(slash::read("   "), Typed::Nothing);
    assert_eq!(slash::read("/mute"), Typed::Command(Slash::Mute));
    assert_eq!(slash::read("/MUTE "), Typed::Command(Slash::Mute));
    assert_eq!(
        slash::read("/join just us two"),
        Typed::Command(Slash::Join("just us two".into()))
    );
    assert_eq!(slash::read("/dance"), Typed::Unknown);
    assert_eq!(slash::read("/join"), Typed::Incomplete);
    // Two slashes send a line that starts with one.
    assert_eq!(slash::read("//shrug"), Typed::Text("/shrug".into()));
}

#[test]
fn commands_are_offered_while_typing_their_name() {
    let names = |typed| slash::offer(typed).map(|c| c.name).collect::<Vec<_>>();
    assert_eq!(names("/").len(), slash::COMMANDS.len());
    assert_eq!(names("/mu"), ["mute"]);
    assert!(names("hello").is_empty());
    assert!(names("//").is_empty());
    // The argument is being typed: keep showing what it means.
    assert_eq!(names("/join sq"), ["join"]);
}

#[test]
fn settings_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    assert_eq!(store.load::<Settings>("settings"), Settings::default());
    let mut s = Settings {
        name: "řehoř".into(),
        lang: Lang::Cs,
        key: Key::Mouse(4),
        mode: TalkMode::Voice,
        ..Settings::default()
    };
    s.volumes.insert(id(2), 0.5);
    s.rooms.push(("Raid".into(), RoomMode::Private));
    store.save("settings", &s).unwrap();
    assert_eq!(store.load::<Settings>("settings"), s);
}

#[test]
fn settings_from_an_older_version_keep_what_they_have() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("settings.json"), r#"{"name":"sam"}"#).unwrap();
    let s: Settings = Store::open(dir.path()).unwrap().load("settings");
    assert_eq!(s.name, "sam");
    assert!(s.denoise);
}

#[test]
fn the_microphone_opens_only_when_everything_allows_it() {
    let ready = TalkState {
        room_has_voice: true,
        ..TalkState::default()
    };
    assert_eq!(ready.talk(), Talk::Released);
    let held = TalkState {
        key_down: true,
        ..ready
    };
    assert_eq!(held.talk(), Talk::Open);
    for off in [
        TalkState {
            muted: true,
            ..held
        },
        TalkState {
            deafened: true,
            ..held
        },
        TalkState {
            room_has_voice: false,
            ..held
        },
    ] {
        assert_eq!(off.talk(), Talk::Muted);
    }
    let by_voice = TalkState {
        mode: TalkMode::Voice,
        ..ready
    };
    assert_eq!(by_voice.talk(), Talk::Voice);
}

#[test]
fn writing_a_message_does_not_open_the_microphone() {
    let typing = TalkState {
        room_has_voice: true,
        key_down: true,
        typing: true,
        ..TalkState::default()
    };
    assert_eq!(typing.talk(), Talk::Released);
    // Keys that write nothing still work while typing.
    let mouse = TalkState {
        key_types: false,
        ..typing
    };
    assert_eq!(mouse.talk(), Talk::Open);
    assert!(Key::Board(u16::from(b'V')).types());
    assert!(!Key::Mouse(4).types());
    assert!(!Key::Board(0x70).types(), "F1");
}

#[test]
fn a_guest_saves_the_server_once_its_name_is_known() {
    let mut call = Call::new(id(2), false, String::new());
    let address = Event::Address {
        host: id(1),
        relay: None,
    };
    assert_eq!(call.apply(address), []);
    assert_eq!(call.apply(Event::Phase(Phase::Inside)), []);
    let saved = call.apply(state(&[(1, "sam"), (2, "dan")]));
    assert!(
        matches!(&saved[..], [Effect::SaveServer { host, name, relay: None }]
        if *host == id(1) && name == "Friday squad")
    );
    // Nothing new to remember.
    assert_eq!(call.apply(state(&[(1, "sam")])), []);
    assert_eq!(call.title(), "Friday squad");
}

#[test]
fn the_host_remembers_people_and_rooms() {
    let mut call = Call::new(id(1), true, String::new());
    let effects = call.apply(state(&[(1, "sam"), (2, "dan")]));
    assert!(effects.contains(&Effect::SaveFriend {
        id: id(2),
        name: "dan".into()
    }));
    assert!(effects.contains(&Effect::SaveRooms(vec![("Squad".into(), RoomMode::Voice)])));
    assert_eq!(call.apply(state(&[(1, "sam"), (2, "dan")])), []);
}

#[test]
fn messages_keep_the_name_of_someone_who_left() {
    let mut call = Call::new(id(1), true, String::new());
    call.apply(state(&[(1, "sam"), (2, "dan")]));
    call.apply(says(2, "jdem?"));
    call.apply(state(&[(1, "sam")]));
    let line = call.lines(1).next().unwrap();
    assert_eq!(
        (line.name.as_str(), line.text.as_deref()),
        ("dan", Some("jdem?"))
    );
    assert_eq!(call.lines(LOBBY).count(), 0);
}

#[test]
fn the_chat_does_not_grow_without_end() {
    let mut call = Call::new(id(1), true, String::new());
    call.apply(state(&[(1, "sam")]));
    for n in 0..MAX_LINES + 10 {
        call.apply(says(1, &n.to_string()));
    }
    assert_eq!(call.lines(1).count(), MAX_LINES);
    assert_eq!(call.lines(1).next().unwrap().text.as_deref(), Some("10"));
}

#[test]
fn a_knock_calls_the_host_once() {
    let mut call = Call::new(id(1), true, String::new());
    let knock = |n| Knock {
        id: id(n),
        name: "eva".into(),
        symbols: [1, 2, 3, 4],
    };
    let knocks = |list| Event::Member(MemberEvent::Knocks(list));
    assert_eq!(call.apply(knocks(vec![knock(3)])), [Effect::Attention]);
    assert_eq!(call.apply(knocks(vec![knock(3)])), []);
    assert_eq!(
        call.apply(knocks(vec![knock(3), knock(4)])),
        [Effect::Attention]
    );
    assert_eq!(call.apply(knocks(vec![])), []);
}

#[test]
fn only_voice_and_private_rooms_have_voice() {
    let mut call = Call::new(id(2), false, String::new());
    assert!(!call.has_voice());
    call.apply(Event::Phase(Phase::Inside));
    call.apply(state(&[(1, "sam"), (2, "dan")]));
    assert!(call.has_voice());
    call.apply(Event::Phase(Phase::Reconnecting));
    assert!(!call.has_voice(), "nobody hears us while reconnecting");
}

#[test]
fn an_unsent_message_comes_back() {
    let mut call = Call::new(id(2), false, String::new());
    assert_eq!(
        call.apply(Event::NotSent("tajné".into())),
        [Effect::GiveBack("tajné".into())]
    );
}
