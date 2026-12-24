//! Draws the pictures in the README with made-up people. They are real guests
//! on this computer, and their voices are test tones played at volume zero.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::channel,
    },
    time::{Duration, Instant},
};

use eframe::egui;
use egui_kittest::{Harness, kittest::Queryable};
use gamerune::{
    core::{Core, Wiring},
    picture, scene, theme,
    window::App,
};
use gamerune_audio::{FRAME, RATE, codec::Encoder, engine::Choice};
use gamerune_net::{Command, Event, HostCode, JoinOptions, Net, Phase, Target, store::SavedServer};
use gamerune_proto::{
    SecretKey,
    code::Code,
    msg::RoomMode,
    say::{Badge, Say},
};

type Window = Harness<'static, App>;

const LOBBY: usize = 0;
const RAID: usize = 1;
const CHILL: usize = 4;
const RACING: usize = 5;

/// Name, room, and how loud they are at the moment.
const PEOPLE: [(&str, usize, f32); 9] = [
    ("Maya", RAID, 0.5),
    ("Leo", RAID, 0.0),
    ("Oli", RAID, 0.12),
    ("Nora", RAID, 0.0),
    ("Finn", CHILL, 0.0),
    ("Zoe", CHILL, 0.3),
    ("Kai", RACING, 0.0),
    ("Ruby", RACING, 0.0),
    ("Theo", LOBBY, 0.0),
];

const TALK: [(&str, &str); 4] = [
    ("Maya", "Ok, boss in five minutes. Is everyone ready?"),
    ("Oli", "Almost, I just need to repair my armor"),
    ("Leo", "Can someone bring extra healing potions?"),
    ("Leo", "I used all of mine on the last try"),
];

fn window(dir: &Path) -> Window {
    let wiring = Wiring {
        net: Box::new(Net::local),
        sound: false,
        target: Box::new(|t| t),
        code: Box::new(|_| HostCode::None),
    };
    let mut core = Core::open(dir, wiring, |_| {}).unwrap();
    core.settings.name = "Sam".into();
    core.settings.server = "Friday Squad".into();
    core.settings.badge = Some(Badge { sign: 9, color: 0 });
    let mut w = Harness::builder()
        .with_size(egui::vec2(1120.0, 890.0))
        .with_pixels_per_point(1.5)
        .with_context_setup(|ctx| theme::install(ctx, false))
        .build_ui_state(
            |ui, app: &mut App| {
                app.logic(&ui.ctx().clone());
                app.ui(ui);
            },
            App::new(core),
        );
    w.run_steps(4);
    w
}

/// Signs and colours that are easy to tell apart.
fn badge(n: usize) -> Badge {
    let (sign, color) = (n as u8 % 12, (n as u8 * 3 + 1) % 8);
    Badge { sign, color }
}

/// A picture to send: one of our own landscapes.
fn gate() -> (Vec<u8>, u16, u16) {
    let mut scene = Harness::builder()
        .with_size(egui::vec2(436.0, 186.0))
        .with_pixels_per_point(2.0)
        .build_ui(|ui| {
            let rect = ui.ctx().content_rect();
            scene::paint(ui.painter(), rect, 1, theme::FLOOR);
        });
    scene.run_steps(2);
    let mut bytes = std::io::Cursor::new(vec![]);
    let drawn = scene.render().unwrap();
    let drawn = image::imageops::crop_imm(&drawn, 16, 16, 840, 330).to_image();
    drawn.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let ready = picture::from_bytes(&bytes.into_inner()).unwrap();
    (ready.jpeg, ready.width, ready.height)
}

fn until(w: &mut Window, what: &str, done: impl Fn(&Window) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(w) {
        assert!(Instant::now() < deadline, "never happened: {what}");
        w.run_steps(1);
        std::thread::sleep(Duration::from_millis(5));
    }
    w.run_steps(3);
}

fn save(w: &mut Window, name: &str) {
    w.remove_cursor();
    w.run_steps(10);
    let mut picture = w.render().unwrap();
    // The test window has a margin of 8 points around the app.
    let (edge, width, height) = (12, picture.width(), picture.height());
    let picture = image::imageops::crop(
        &mut picture,
        edge,
        edge,
        width - 2 * edge,
        height - 2 * edge,
    )
    .to_image();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/images");
    std::fs::create_dir_all(&dir).unwrap();
    picture.save(dir.join(name)).unwrap();
}

#[test]
#[ignore = "overwrites the pictures in docs/images and needs speakers"]
fn draw_the_readme_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = window(dir.path());

    let device = |n: usize| SecretKey::from_bytes(&[n as u8 + 1; 32]);
    let ago = |days: u64| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        now.as_millis() as u64 - days * 86_400_000
    };
    let servers = [("Leo's den", 0), ("Maya's place", 1), ("Racing League", 4)];
    w.state_mut().core.servers = servers
        .iter()
        .enumerate()
        .map(|(n, (name, days))| SavedServer {
            host: device(50 + n).public(),
            name: (*name).into(),
            relay: None,
            last_seen_ms: ago(*days),
            look: n as u8 + 2,
        })
        .collect();
    for c in "14354".chars() {
        w.event(egui::Event::Text(c.into()));
        w.run_steps(2);
    }
    w.set_size(egui::vec2(1120.0, 520.0));
    save(&mut w, "join.png");
    w.set_size(egui::vec2(1120.0, 890.0));
    w.run_steps(3);

    w.get_by_label("Host a random code").click();
    until(&mut w, "hosting", |w| {
        w.query_all_by_label("New room").next().is_some()
    });
    let core = &mut w.state_mut().core;
    core.send(Command::EditRoom {
        id: 1,
        name: "Raid night".into(),
        mode: RoomMode::Voice,
    });
    for name in ["Chill", "Racing"] {
        core.send(Command::CreateRoom {
            name: name.into(),
            mode: RoomMode::Voice,
        });
    }
    let state = |w: &Window| {
        let call = w.state().core.call.as_ref().unwrap();
        call.state.clone().unwrap()
    };
    until(&mut w, "all rooms", |w| state(w).rooms.len() == 6);
    let rooms: Vec<_> = state(&w).rooms.iter().map(|r| r.id).collect();
    w.state_mut().core.go(rooms[RAID]);
    w.state()
        .core
        .voice
        .switch_on(Choice::default(), false, || {});

    let address = w.state().core.local_addr().unwrap();
    let mut guests = Vec::new();
    for (n, (name, room, loud)) in PEOPLE.into_iter().enumerate() {
        let net = Net::local(device(n)).unwrap();
        let (tx, events) = channel();
        let options = JoinOptions {
            name: name.into(),
            badge: badge(n),
            target: Target::Address(address.clone()),
        };
        let guest = net.join(options, Box::new(move |e| drop(tx.send(e))));
        let id = device(n).public();
        until(&mut w, "a knock", |w| {
            let call = w.state().core.call.as_ref().unwrap();
            call.knocks.iter().any(|k| k.id == id)
        });
        w.state_mut().core.admit(id);
        w.state_mut().core.set_volume(id, 0.0);
        while events.recv_timeout(Duration::from_secs(5)).unwrap() != Event::Phase(Phase::Inside) {}
        if room != LOBBY {
            guest.send(Command::Join(rooms[room]));
        }
        until(&mut w, "the right room", |w| {
            state(w).room_of(id).is_some_and(|r| r.id == rooms[room])
        });
        guests.push((name, loud, guest, net, events));
    }
    // Two people who are not talking right now.
    guests[3].2.send(Command::Status {
        muted: true,
        deafened: false,
    });
    guests[6].2.send(Command::Status {
        muted: true,
        deafened: true,
    });

    let say = |w: &mut Window, name: &str, say: Say| {
        let count = |w: &Window| {
            let call = w.state().core.call.as_ref().unwrap();
            call.lines(rooms[RAID]).count()
        };
        let before = count(w);
        let new = !matches!(say, Say::React { .. } | Say::Vote { .. });
        match guests.iter().find(|g| g.0 == name) {
            Some(g) => g.2.send(Command::Say(say)),
            None => w.state_mut().core.say(say),
        }
        if new {
            until(w, "a message", |w| count(w) == before + 1);
        } else {
            std::thread::sleep(Duration::from_millis(60));
            w.run_steps(4);
        }
    };
    let last = |w: &Window| {
        let call = w.state().core.call.as_ref().unwrap();
        call.lines(rooms[RAID]).last().unwrap().mark()
    };
    for (name, text) in TALK {
        say(&mut w, name, Say::text(text));
    }
    let potions = Say::Text {
        text: "I have twelve, I'll share them at the gate".into(),
        reply: Some(last(&w)),
        covered: false,
    };
    say(&mut w, "Sam", potions);
    let to = last(&w);
    for (name, face) in [("Leo", 1), ("Oli", 1), ("Maya", 0)] {
        let on = true;
        say(&mut w, name, Say::React { to, face, on });
    }
    say(&mut w, "Nora", Say::text("This is where we meet"));
    let (jpeg, width, height) = gate();
    let picture = Say::Picture {
        jpeg,
        width,
        height,
    };
    say(&mut w, "Nora", picture);
    let poll = Say::Poll {
        question: "Where do the archers stand?".into(),
        options: vec!["On the bridge".into(), "Behind the gate".into()],
    };
    say(&mut w, "Maya", poll);
    let to = last(&w);
    for (name, option) in [("Maya", 0), ("Leo", 0), ("Nora", 0), ("Oli", 1)] {
        let option = Some(option);
        say(&mut w, name, Say::Vote { to, option });
    }
    let call = w.state_mut().core.call.as_mut().unwrap();
    call.apply(Event::Code(Code::parse("143.54").unwrap()));

    let talking = Arc::new(AtomicBool::new(true));
    let still = talking.clone();
    let speakers: Vec<_> = guests
        .iter()
        .filter(|g| g.1 > 0.0)
        .map(|g| (g.1, g.2.clone(), Encoder::new()))
        .collect();
    let voices = std::thread::spawn(move || {
        let (start, mut speakers) = (Instant::now(), speakers);
        for n in 0_u32.. {
            if !still.load(Relaxed) {
                return;
            }
            for (loud, session, encoder) in &mut speakers {
                let tone: [f32; FRAME] = std::array::from_fn(|i| {
                    let at = (n as usize * FRAME + i) as f32 / RATE as f32;
                    (at * 220.0 * std::f32::consts::TAU).sin() * *loud
                });
                session.send(Command::Voice(encoder.encode(&tone)));
            }
            let due = Duration::from_millis(20) * (n + 1);
            std::thread::sleep(due.saturating_sub(start.elapsed()));
        }
    });
    until(&mut w, "voices", |w| {
        let levels = w.state().core.voice.levels();
        levels.iter().filter(|(_, l)| *l > 0.05).count() >= 2
    });
    std::thread::sleep(Duration::from_millis(300));
    save(&mut w, "chat.png");
    talking.store(false, Relaxed);
    voices.join().unwrap();
}
