//! Whole sessions between real endpoints on this computer, without relays.

use std::{
    collections::HashSet,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

use gamerune_net::*;
use gamerune_proto::{
    SecretKey,
    member::{Heard, MemberEvent},
    msg::*,
    say::{Badge, Say},
};

const BADGE: Badge = Badge { sign: 1, color: 1 };

const SQUAD: RoomId = 1;
const TWO: RoomId = 2;

struct App {
    net: Net,
    session: Option<Session>,
    events: Receiver<Event>,
    seen: Vec<Event>,
}

fn device(n: u8) -> SecretKey {
    SecretKey::from_bytes(&[n; 32])
}

impl App {
    fn host(n: u8, trusted: &[u8]) -> Self {
        Self::start(n, |net, on_event| {
            net.host(
                HostOptions {
                    badge: BADGE,
                    look: 0,
                    name: "host".into(),
                    server: "Friday squad".into(),
                    rooms: vec![
                        ("Squad".into(), RoomMode::Voice),
                        ("Two".into(), RoomMode::Private),
                    ],
                    code: HostCode::None,
                    trusted: trusted
                        .iter()
                        .map(|n| device(*n).public())
                        .collect::<HashSet<_>>(),
                },
                on_event,
            )
        })
    }

    fn join(n: u8, host: &App) -> Self {
        let addr = host.net.local_addr().unwrap();
        Self::start(n, |net, on_event| {
            net.join(
                JoinOptions {
                    badge: BADGE,
                    name: format!("p{n}"),
                    target: Target::Address(addr),
                },
                on_event,
            )
        })
    }

    fn start(n: u8, go: impl FnOnce(&Net, Box<dyn Fn(Event) + Send + Sync>) -> Session) -> Self {
        let net = Net::local(device(n)).unwrap();
        let (tx, events) = channel();
        let session = go(&net, Box::new(move |e| drop(tx.send(e))));
        let mut app = Self {
            net,
            session: Some(session),
            events,
            seen: vec![],
        };
        if n == 1 {
            app.until("hosting", |e| matches!(e, Event::Phase(Phase::Inside)));
        }
        app
    }

    /// Waits for an event, looking first at those that already came.
    fn until(&mut self, what: &str, f: impl Fn(&Event) -> bool) -> Event {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(i) = self.seen.iter().position(&f) {
                self.seen.drain(..i);
                return self.seen.remove(0);
            }
            let left = end.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(e) => self.seen.push(e),
                Err(_) => panic!("no {what}; saw {:#?}", self.seen),
            }
        }
    }

    fn until_state(&mut self, what: &str, f: impl Fn(&Snapshot) -> bool) -> Snapshot {
        match self.until(
            what,
            |e| matches!(e, Event::Member(MemberEvent::State(s)) if f(s)),
        ) {
            Event::Member(MemberEvent::State(s)) => s,
            _ => unreachable!(),
        }
    }

    fn send(&self, c: Command) {
        self.session.as_ref().unwrap().send(c);
    }

    fn let_in_next(&mut self) -> Knock {
        let e = self.until(
            "knock",
            |e| matches!(e, Event::Member(MemberEvent::Knocks(k)) if !k.is_empty()),
        );
        let Event::Member(MemberEvent::Knocks(k)) = e else {
            unreachable!()
        };
        self.send(Command::Admit(k[0].id));
        k[0].clone()
    }

    fn inside(&mut self) {
        self.until("admission", |e| matches!(e, Event::Phase(Phase::Inside)));
    }

    fn enter(&mut self, room: RoomId, n: u8) {
        self.send(Command::Join(room));
        let id = device(n).public();
        self.until_state("move", |s| s.room_of(id).is_some_and(|r| r.id == room));
    }

    fn until_text(&mut self, text: &str) {
        self.until(
            text,
            |e| matches!(e, Event::Member(MemberEvent::Text { said, .. }) if said.say == Say::text(text)),
        );
    }

    /// Sends a few frames, because datagrams may get lost.
    fn hears(&mut self, speaker: &App, opus: &[u8]) -> Heard {
        for _ in 0..10 {
            speaker.send(Command::Voice(opus.to_vec()));
            std::thread::sleep(Duration::from_millis(20));
        }
        match self.until("voice", |e| matches!(e, Event::Voice(h) if h.opus == opus)) {
            Event::Voice(h) => h,
            _ => unreachable!(),
        }
    }
}

#[test]
fn a_stranger_knocks_enters_and_talks() {
    let mut host = App::host(1, &[]);
    let mut dan = App::join(2, &host);
    dan.until("waiting", |e| matches!(e, Event::Phase(Phase::Waiting)));
    let e = dan.until("symbols", |e| {
        matches!(e, Event::Member(MemberEvent::Symbols(_)))
    });
    let knock = host.let_in_next();
    assert_eq!(e, Event::Member(MemberEvent::Symbols(knock.symbols)));
    assert_eq!(knock.name, "p2");
    dan.inside();

    dan.enter(SQUAD, 2);
    host.enter(SQUAD, 1);
    dan.send(Command::Say(Say::text("jdem na to?")));
    host.until_text("jdem na to?");
    host.send(Command::Say(Say::text("jasně")));
    dan.until_text("jasně");

    assert_eq!(host.hears(&dan, b"from dan").from, device(2).public());
    assert_eq!(dan.hears(&host, b"from host").from, device(1).public());
}

#[test]
fn private_rooms_work_without_the_host() {
    let mut host = App::host(1, &[2, 3]);
    let mut dan = App::join(2, &host);
    let mut eva = App::join(3, &host);
    dan.inside();
    eva.inside();
    dan.enter(TWO, 2);
    eva.enter(TWO, 3);
    dan.until_state("eva next to dan", |s| {
        s.room(TWO).unwrap().members.len() == 2
    });
    // The key follows the room list by one round trip.
    std::thread::sleep(Duration::from_millis(300));
    dan.send(Command::Say(Say::text("jen my dva")));
    eva.until_text("jen my dva");
    assert_eq!(eva.hears(&dan, b"quiet word").opus, b"quiet word");
    host.send(Command::Say(Say::text("done")));
    host.until_text("done");
    assert!(!host.seen.iter().any(|e| matches!(e, Event::Voice(_))));
}

#[test]
fn a_declined_stranger_is_told() {
    let mut host = App::host(1, &[]);
    let mut dan = App::join(2, &host);
    let e = host.until(
        "knock",
        |e| matches!(e, Event::Member(MemberEvent::Knocks(k)) if !k.is_empty()),
    );
    let Event::Member(MemberEvent::Knocks(k)) = e else {
        unreachable!()
    };
    host.send(Command::Decline(k[0].id));
    dan.until("refusal", |e| {
        *e == Event::Phase(Phase::Ended(End::Refused(Refusal::Declined)))
    });
}

#[test]
fn leaving_frees_the_place_at_once() {
    let mut host = App::host(1, &[2]);
    let mut dan = App::join(2, &host);
    dan.inside();
    host.until_state("dan", |s| s.peers.len() == 2);
    let left = Instant::now();
    dan.send(Command::Leave);
    dan.until("end", |e| *e == Event::Phase(Phase::Ended(End::Left)));
    host.until_state("dan gone", |s| s.peers.len() == 1);
    assert!(left.elapsed() < Duration::from_secs(3));
}

#[test]
fn a_vanished_app_frees_the_place() {
    let mut host = App::host(1, &[2]);
    let mut dan = App::join(2, &host);
    dan.inside();
    host.until_state("dan", |s| s.peers.len() == 2);
    drop(dan);
    host.until_state("dan gone", |s| s.peers.len() == 1);
}

#[test]
fn members_learn_that_the_host_closed_the_server() {
    let mut host = App::host(1, &[2]);
    let mut dan = App::join(2, &host);
    dan.inside();
    host.send(Command::Leave);
    dan.until("end", |e| {
        *e == Event::Phase(Phase::Ended(End::Refused(Refusal::HostLeft)))
    });
    host.until("own end", |e| *e == Event::Phase(Phase::Ended(End::Left)));
}

#[test]
fn a_cut_connection_returns_to_the_same_room() {
    let mut host = App::host(1, &[2]);
    let mut dan = App::join(2, &host);
    dan.inside();
    dan.enter(SQUAD, 2);
    dan.send(Command::CutConnection);
    dan.until("reconnecting", |e| *e == Event::Phase(Phase::Reconnecting));
    dan.inside();
    dan.until_state("same room", |s| {
        s.room_of(device(2).public()).is_some_and(|r| r.id == SQUAD)
    });
    host.enter(SQUAD, 1);
    dan.send(Command::Say(Say::text("zpátky")));
    host.until_text("zpátky");
}

#[test]
fn a_second_window_of_the_same_device_replaces_the_first() {
    let mut host = App::host(1, &[2]);
    let mut first = App::join(2, &host);
    first.inside();
    let mut second = App::join(2, &host);
    second.inside();
    let s = host.until_state("one dan", |s| s.peers.len() == 2);
    assert_eq!(s.peers.len(), 2);
    first.until("end", |e| *e == Event::Phase(Phase::Ended(End::Replaced)));
}

#[test]
fn hosting_can_start_again_after_leaving() {
    let mut host = App::host(1, &[2]);
    host.send(Command::Leave);
    host.until("end", |e| *e == Event::Phase(Phase::Ended(End::Left)));
    let (tx, events) = channel();
    host.events = events;
    host.session = Some(host.net.host(
        HostOptions {
            badge: BADGE,
            look: 0,
            name: "host".into(),
            server: "Again".into(),
            rooms: vec![],
            code: HostCode::None,
            trusted: HashSet::from([device(2).public()]),
        },
        Box::new(move |e| drop(tx.send(e))),
    ));
    host.inside();
    let mut dan = App::join(2, &host);
    dan.until_state("new server", |s| s.server == "Again");
}

#[test]
fn status_reaches_everyone() {
    let mut host = App::host(1, &[2]);
    let mut dan = App::join(2, &host);
    dan.inside();
    dan.send(Command::Status {
        muted: true,
        deafened: false,
    });
    host.until_state("muted dan", |s| {
        s.peer(device(2).public()).is_some_and(|p| p.muted)
    });
}
