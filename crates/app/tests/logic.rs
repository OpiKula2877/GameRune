//! The parts of the window that need neither a screen nor a network.

use std::collections::HashSet;

use gamerune::{
    call::{Call, Effect, Gist, MAX_LINES, MAX_PICTURES, What},
    core::roll,
    keys::Key,
    picture,
    settings::Settings,
    slash::{self, Slash, Typed},
    symbols,
    text::{CS, EN, Lang},
    voice::{TalkMode, TalkState},
};
use gamerune_audio::capture::Talk;
use gamerune_net::{Event, Phase, store::Store};
use gamerune_proto::{
    PeerId, SecretKey,
    member::MemberEvent,
    msg::*,
    say::{Badge, Mark, Said, Say},
    seal::KxKeys,
};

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
        badge: Badge::of(id(n)),
    }
}

/// Device 1 hosts. Everyone listed sits in the squad.
fn squad(people: &[(u8, &str)]) -> Snapshot {
    Snapshot {
        server: "Friday squad".into(),
        look: 0,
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
        said: Said {
            n: text.bytes().fold(7, |n, b| n * 31 + u64::from(b)),
            say: Say::text(text),
        },
    })
}

fn sends(from: u8, n: u64, say: Say) -> Event {
    Event::Member(MemberEvent::Text {
        room: 1,
        from: id(from),
        at_ms: n,
        said: Said { n, say },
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
        matches!(&saved[..], [Effect::SaveServer { host, name, relay: None, look: 0 }]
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
    assert_eq!((line.name.as_str(), line.text()), ("dan", Some("jdem?")));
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
    assert_eq!(call.lines(1).next().unwrap().text(), Some("10"));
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
        call.apply(Event::NotSent(Say::text("tajné"))),
        [Effect::GiveBack(Say::text("tajné"))]
    );
}

/// Two people in a room, and something said there.
fn after(says: Vec<(u8, u64, Say)>) -> Call {
    let mut call = Call::new(id(1), true, String::new());
    call.apply(state(&[(1, "sam"), (2, "dan")]));
    for (from, n, say) in says {
        call.apply(sends(from, n, say));
    }
    call
}

fn mark(from: u8, n: u64) -> Mark {
    Mark { from: id(from), n }
}

fn react(to: Mark, face: u8, on: bool) -> Say {
    Say::React { to, face, on }
}

#[test]
fn reactions_are_counted_once_for_each_person() {
    let to = mark(1, 1);
    let mut call = after(vec![
        (1, 1, Say::text("gg")),
        (2, 2, react(to, 3, true)),
        (2, 3, react(to, 3, true)),
        (1, 4, react(to, 3, true)),
        (1, 5, react(to, 0, true)),
        (2, 6, react(mark(1, 99), 0, true)),
    ]);
    let faces = |call: &Call| call.line(1, to).unwrap().faces.clone();
    assert_eq!(faces(&call), [(3, vec![id(2), id(1)]), (0, vec![id(1)])]);
    call.apply(sends(1, 7, react(to, 0, false)));
    assert_eq!(faces(&call), [(3, vec![id(2), id(1)])]);
    assert_eq!(call.lines(1).count(), 1, "a reaction is not a message");
}

#[test]
fn a_vote_moves_and_can_be_taken_back() {
    let to = mark(1, 1);
    let poll = Say::Poll {
        question: "When?".into(),
        options: vec!["Now".into(), "Later".into()],
    };
    let vote = |option| Say::Vote { to, option };
    let mut call = after(vec![
        (1, 1, poll),
        (1, 2, vote(Some(0))),
        (2, 3, vote(Some(0))),
        (2, 4, vote(Some(1))),
        (2, 5, vote(Some(2))),
    ]);
    let votes = |call: &Call| match &call.line(1, to).unwrap().what {
        What::Poll { votes, .. } => (votes.get(&id(1)).copied(), votes.get(&id(2)).copied()),
        other => panic!("{other:?}"),
    };
    assert_eq!(votes(&call), (Some(0), Some(1)));
    call.apply(sends(1, 6, vote(None)));
    assert_eq!(votes(&call), (None, Some(1)));
}

#[test]
fn a_reply_keeps_its_quote_but_never_uncovers_it() {
    let reply = |text: &str, n| Say::Text {
        text: text.into(),
        reply: Some(mark(2, n)),
        covered: false,
    };
    let secret = Say::Text {
        text: "the butler did it".into(),
        reply: None,
        covered: true,
    };
    let mut call = after(vec![
        (2, 1, Say::text("ready?")),
        (2, 2, secret),
        (1, 3, reply("yes", 1)),
        (1, 4, reply("no way", 2)),
        (1, 5, reply("what?", 77)),
        (2, 6, Say::Unsay(1)),
    ]);
    let gist = |call: &Call, n| match &call.line(1, mark(1, n)).unwrap().what {
        What::Text { reply, .. } => reply.as_ref().map(|q| q.gist.clone()),
        other => panic!("{other:?}"),
    };
    assert_eq!(gist(&call, 3), Some(Gist::Words("ready?".into())));
    assert_eq!(gist(&call, 4), Some(Gist::Covered));
    assert_eq!(gist(&call, 5), None);
    assert!(call.line(1, mark(2, 1)).is_none());
    // Only one's own messages.
    call.apply(sends(2, 7, Say::Unsay(3)));
    assert!(call.line(1, mark(1, 3)).is_some());
}

#[test]
fn a_second_message_with_the_same_mark_is_ignored() {
    let call = after(vec![(2, 1, Say::text("one")), (2, 1, Say::text("two"))]);
    let texts: Vec<_> = call.lines(1).map(|l| l.text().unwrap()).collect();
    assert_eq!(texts, ["one"]);
}

#[test]
fn old_pictures_make_room_for_new_ones() {
    let size = gamerune_proto::say::MAX_PICTURE;
    let fit = MAX_PICTURES / size;
    let mut call = after(vec![(2, 1, Say::text("words stay"))]);
    for n in 0..fit as u64 + 5 {
        call.apply(sends(
            2,
            n + 10,
            Say::Picture {
                jpeg: vec![0; size],
                width: 10,
                height: 10,
            },
        ));
    }
    assert_eq!(call.lines(1).count(), fit + 1);
    assert_eq!(call.lines(1).next().unwrap().text(), Some("words stay"));
    assert!(call.line(1, mark(2, 10)).is_none());
}

#[test]
fn every_side_of_a_die_can_come_up_and_nothing_else() {
    let mut n = 0_u16;
    let mut next = || {
        n = n.wrapping_add(1);
        n
    };
    let seen: HashSet<_> = (0..200).map(|_| roll(20, &mut next)).collect();
    assert_eq!(seen, (1..=20).collect());
    // The last, incomplete round would favour low numbers.
    let mut again = [u16::MAX, 5].into_iter();
    assert_eq!(roll(6, || again.next().unwrap()), 6);
}

#[test]
fn dice_and_hidden_text_are_typed_as_commands() {
    let command = |line| match slash::read(line) {
        Typed::Command(c) => c,
        other => panic!("{other:?}"),
    };
    assert_eq!(command("/roll"), Slash::Roll(6));
    assert_eq!(command("/roll 20"), Slash::Roll(20));
    assert_eq!(command("/roll d100"), Slash::Roll(100));
    assert_eq!(slash::read("/roll 1"), Typed::Incomplete);
    assert_eq!(slash::read("/roll many"), Typed::Incomplete);
    assert_eq!(command("/hide he dies"), Slash::Hide("he dies".into()));
    assert_eq!(slash::read("/hide"), Typed::Incomplete);
    assert_eq!(command("/poll"), Slash::Poll);
}

fn photo(width: u32, height: u32) -> image::RgbaImage {
    // Noise, which is the hardest thing to make small.
    let mut n = 1_u32;
    image::RgbaImage::from_fn(width, height, |_, _| {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [a, b, c, _] = n.to_le_bytes();
        image::Rgba([a, b, c, 255])
    })
}

fn png(picture: &image::RgbaImage) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(vec![]);
    let format = image::ImageFormat::Png;
    picture.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

#[test]
fn large_pictures_are_made_small_enough_to_send() {
    let ready = picture::from_bytes(&png(&photo(1900, 950))).unwrap();
    let (width, height) = (ready.width, ready.height);
    let say = Say::Picture {
        jpeg: ready.jpeg.clone(),
        width,
        height,
    };
    assert!(say.is_fine());
    assert!((i32::from(width) - 2 * i32::from(height)).abs() <= 2);
    let whole = picture::read(&ready.jpeg, None).unwrap();
    assert_eq!(whole.width(), usize::from(width));
    let small = picture::read(&ready.jpeg, Some(240)).unwrap();
    assert_eq!(small.width(), 240);
}

#[test]
fn small_pictures_keep_their_size() {
    let ready = picture::from_bytes(&png(&photo(32, 20))).unwrap();
    assert_eq!((ready.width, ready.height), (32, 20));
}

#[test]
fn what_is_not_a_picture_is_refused() {
    assert!(picture::from_bytes(b"MZ this is a program").is_none());
    assert!(picture::read(b"", None).is_none());
    // Only JPEG is read from others, nothing that merely looks like a picture.
    assert!(picture::read(&png(&photo(8, 8)), None).is_none());
    let cut = picture::from_bytes(&png(&photo(300, 300))).unwrap().jpeg;
    let _ = picture::read(&cut[..cut.len() / 3], None);
}

#[test]
fn a_picture_larger_than_allowed_is_not_unpacked() {
    let mut jpeg = vec![];
    let big = image::DynamicImage::new_rgb8(1700, 10);
    let encoder = image::codecs::jpeg::JpegEncoder::new(&mut jpeg);
    big.write_with_encoder(encoder).unwrap();
    assert!(picture::read(&jpeg, None).is_none());
}
