//! Needs the internet: `cargo test -p gamerune-net --test public_relays -- --ignored`

use std::{
    collections::HashSet,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

use gamerune_net::*;
use gamerune_proto::say::Badge;
use gamerune_proto::{SecretKey, code::Code, member::MemberEvent};

fn start(
    go: impl FnOnce(&Net, Box<dyn Fn(Event) + Send + Sync>) -> Session,
) -> (Net, Session, Receiver<Event>) {
    let net = Net::online(SecretKey::generate()).unwrap();
    let (tx, rx) = channel();
    let s = go(&net, Box::new(move |e| drop(tx.send(e))));
    (net, s, rx)
}

fn host(code: HostCode) -> (Net, Session, Receiver<Event>) {
    start(|net, on| {
        net.host(
            HostOptions {
                badge: Badge { sign: 1, color: 1 },
                look: 0,
                name: "host".into(),
                server: "Relay test".into(),
                rooms: vec![],
                code,
                trusted: HashSet::new(),
            },
            on,
        )
    })
}

fn wait<T>(rx: &Receiver<Event>, what: &str, f: impl Fn(&Event) -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(40);
    let mut seen = vec![];
    while let Ok(e) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        if let Some(t) = f(&e) {
            return t;
        }
        seen.push(e);
    }
    panic!("no {what}; saw {seen:#?}")
}

fn code_of(rx: &Receiver<Event>) -> Code {
    wait(rx, "code", |e| match e {
        Event::Code(c) => Some(c.clone()),
        _ => None,
    })
}

fn free_code() -> Code {
    Code::random(&mut || u32::from_le_bytes(gamerune_proto::random_bytes()))
}

#[test]
#[ignore = "uses public relays"]
fn join_by_code() {
    let (_hn, hs, hrx) = host(HostCode::Random);
    let code = code_of(&hrx);
    let begun = Instant::now();
    let (_gn, _gs, grx) = start(|net, on| {
        net.join(
            JoinOptions {
                badge: Badge { sign: 1, color: 1 },
                name: "dan".into(),
                target: Target::Code(code),
            },
            on,
        )
    });
    let symbols = wait(&grx, "symbols", |e| match e {
        Event::Member(MemberEvent::Symbols(s)) => Some(*s),
        _ => None,
    });
    eprintln!("from code to the host's door: {:?}", begun.elapsed());
    let knock = wait(&hrx, "knock", |e| match e {
        Event::Member(MemberEvent::Knocks(k)) => k.first().cloned(),
        _ => None,
    });
    assert_eq!(knock.symbols, symbols);
    hs.send(Command::Admit(knock.id));
    wait(&grx, "admission", |e| {
        (*e == Event::Phase(Phase::Inside)).then_some(())
    });
    let link = wait(&grx, "link", |e| match e {
        Event::Link { direct, rtt_ms } => Some((*direct, *rtt_ms)),
        _ => None,
    });
    eprintln!("direct: {}, round trip {} ms", link.0, link.1);
}

#[test]
#[ignore = "uses public relays"]
fn a_taken_code_is_refused() {
    let code = free_code();
    let (_n1, _s1, rx1) = host(HostCode::Own(code.clone()));
    assert_eq!(code_of(&rx1), code);
    let (_n2, _s2, rx2) = host(HostCode::Own(code));
    wait(&rx2, "refusal", |e| {
        (*e == Event::Phase(Phase::Ended(End::CodeTaken))).then_some(())
    });
}

#[test]
#[ignore = "uses public relays"]
fn an_unused_code_finds_nobody() {
    let (_n, _s, rx) = start(|net, on| {
        net.join(
            JoinOptions {
                badge: Badge { sign: 1, color: 1 },
                name: "dan".into(),
                target: Target::Code(free_code()),
            },
            on,
        )
    });
    wait(&rx, "end", |e| {
        (*e == Event::Phase(Phase::Ended(End::NotFound))).then_some(())
    });
}

#[test]
#[ignore = "uses public relays"]
fn a_saved_host_is_found_without_a_code() {
    let (hn, _hs, hrx) = host(HostCode::Random);
    code_of(&hrx);
    let id = hn.id();
    let (_n, _s, rx) = start(|net, on| {
        net.join(
            JoinOptions {
                badge: Badge { sign: 1, color: 1 },
                name: "dan".into(),
                target: Target::Saved {
                    host: id,
                    relay: None,
                },
            },
            on,
        )
    });
    wait(&rx, "door", |e| {
        (*e == Event::Phase(Phase::Waiting)).then_some(())
    });
}
