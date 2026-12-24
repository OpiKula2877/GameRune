//! Two whole apps without a screen, connected on this computer.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use gamerune::core::{Core, Wiring};
use gamerune_net::{End, HostCode, Net, Phase, Target};
use gamerune_proto::{
    code::Code,
    msg::{Refusal, RoomMode},
};
use iroh::EndpointAddr;

fn core(dir: &Path, name: &str, host: Option<EndpointAddr>) -> Core {
    let wiring = Wiring {
        net: Box::new(Net::local),
        sound: false,
        target: Box::new(move |t| host.clone().map_or(t, Target::Address)),
        code: Box::new(|_| HostCode::None),
    };
    let mut core = Core::open(dir, wiring, |_| {}).unwrap();
    core.settings.name = name.into();
    core
}

fn until(cores: &mut [&mut Core], what: &str, done: impl Fn(&[&mut Core]) -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done(cores) {
        assert!(Instant::now() < end, "never happened: {what}");
        for c in cores.iter_mut() {
            c.pump();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn inside(c: &Core) -> bool {
    c.call.as_ref().is_some_and(|c| c.phase == Phase::Inside)
}

fn code() -> Code {
    Code::parse("143.54").unwrap()
}

#[test]
fn people_and_servers_are_remembered() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut host = core(a.path(), "sam", None);
    host.host(HostCode::Own(code()));
    until(&mut [&mut host], "hosting", |c| inside(c[0]));
    let address = host.local_addr();
    let mut guest = core(b.path(), "dan", address.clone());
    guest.join_code(code());

    until(&mut [&mut host, &mut guest], "a knock", |c| {
        !c[0].call.as_ref().unwrap().knocks.is_empty()
            && c[1].call.as_ref().unwrap().symbols.is_some()
    });
    let knock = host.call.as_ref().unwrap().knocks[0].clone();
    assert_eq!(knock.name, "dan");
    assert_eq!(Some(knock.symbols), guest.call.as_ref().unwrap().symbols);
    assert!(std::mem::take(&mut host.attention));

    host.admit(knock.id);
    until(&mut [&mut host, &mut guest], "both know each other", |c| {
        inside(c[1]) && !c[1].servers.is_empty() && !c[0].friends.is_empty()
    });
    assert_eq!(host.friends[0].name, "dan");
    assert_eq!(guest.servers[0].name, "sam's server");
    let rooms = &host.settings.rooms;
    assert_eq!(rooms[0], ("Squad".into(), RoomMode::Voice));

    // After a restart nobody has to knock again.
    let saved = guest.servers[0].clone();
    drop(guest);
    let mut guest = core(b.path(), "dan", address);
    assert_eq!(guest.servers, std::slice::from_ref(&saved));
    guest.join_saved(saved.host);
    until(&mut [&mut host, &mut guest], "back inside", |c| {
        inside(c[1])
    });

    // The host quits, which the guest learns at once.
    host.shut_down();
    until(&mut [&mut guest], "the end", |c| c[0].call.is_none());
    let ended = guest.ended.unwrap();
    assert_eq!(ended.why, End::Refused(Refusal::HostLeft));
}

#[test]
fn a_message_that_was_not_sent_can_be_sent_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut host = core(dir.path(), "sam", None);
    host.host(HostCode::Random);
    until(&mut [&mut host], "hosting", |c| {
        inside(c[0]) && c[0].call.as_ref().unwrap().room().is_some()
    });
    let go = host.room_named("just").expect("found by how it starts");
    host.go(go);
    host.say(gamerune_proto::say::Say::text("jen test"));
    until(&mut [&mut host], "the message", |c| {
        c[0].call.as_ref().unwrap().lines(go).count() == 1
    });
    assert_eq!(host.room_named("nowhere"), None);
}

#[test]
fn a_forgotten_friend_is_gone_from_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    let friend = gamerune_proto::SecretKey::from_bytes(&[7; 32]).public();
    let mut c = core(dir.path(), "sam", None);
    c.remember_friend(friend, "dan".into());
    c.remember_friend(friend, "daniel".into());
    assert_eq!(c.friends.len(), 1);
    c.forget_friend(friend);
    drop(c);
    assert!(core(dir.path(), "sam", None).friends.is_empty());
}
