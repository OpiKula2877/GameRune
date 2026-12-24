//! A guest's session: find the host, connect, and come back after a failure.

use std::time::Duration;

use gamerune_proto::{
    PeerId,
    member::{Member, MemberEvent, MemberOut},
    msg::{ClientMsg, HostMsg},
};
use iroh::{Endpoint, EndpointAddr, TransportAddr, endpoint::Connection};
use tokio::{
    sync::mpsc::{UnboundedReceiver, channel},
    time::{Instant, MissedTickBehavior, interval, sleep, timeout},
};

use crate::{
    Command, End, Event, JoinOptions, Phase, Target,
    lookup::Finder,
    wire::{ALPN, Bye, OnEvent, receive, send},
};

const CONNECT: Duration = Duration::from_secs(12);
/// How long to keep trying after a lost connection.
const RETURN: Duration = Duration::from_secs(180);

pub async fn run(
    endpoint: Endpoint,
    options: JoinOptions,
    mut commands: UnboundedReceiver<Command>,
    on_event: OnEvent,
) {
    let end = session(&endpoint, options, &mut commands, &on_event).await;
    on_event(Event::Phase(Phase::Ended(end)));
}

/// Resolves when the user wants to leave. Other commands mean nothing yet.
pub async fn left(commands: &mut UnboundedReceiver<Command>) {
    while !matches!(commands.recv().await, None | Some(Command::Leave)) {}
}

async fn session(
    endpoint: &Endpoint,
    options: JoinOptions,
    commands: &mut UnboundedReceiver<Command>,
    on_event: &OnEvent,
) -> End {
    let (address, code) = match options.target {
        Target::Address(address) => (address, None),
        Target::Saved { host, relay } => (address(host, relay), None),
        Target::Code(code) => {
            on_event(Event::Phase(Phase::Searching));
            let look = async {
                let finder = Finder::new().await.map_err(|_| End::Offline)?;
                let ticket = finder.find(&code).await;
                tokio::spawn(finder.close());
                ticket.ok_or(End::NotFound)
            };
            let found = tokio::select! {
                found = look => found,
                () = left(commands) => return End::Left,
            };
            match found {
                Ok(ticket) => (address(ticket.host, ticket.relay), Some(code)),
                Err(end) => return end,
            }
        }
    };
    if address.id == endpoint.id() {
        // Our own code: this device is already the host.
        return End::Replaced;
    }

    let mut member = Member::new(
        endpoint.secret_key().clone(),
        address.id,
        code,
        &options.name,
    );
    member.wear(options.badge);
    on_event(Event::Phase(Phase::Connecting));
    let mut deadline: Option<Instant> = None;
    let mut pause = Duration::from_secs(1);
    let mut status = None;
    loop {
        let connection = tokio::select! {
            c = timeout(CONNECT, endpoint.connect(address.clone(), ALPN)) => c.ok().and_then(Result::ok),
            () = left(commands) => return End::Left,
        };
        if let Some(connection) = connection {
            let was_inside =
                match talk(&connection, &mut member, commands, on_event, &mut status).await {
                    Outcome::End(end) => return end,
                    Outcome::Lost { was_inside } => was_inside,
                };
            if was_inside {
                deadline = Some(Instant::now() + RETURN);
                pause = Duration::from_secs(1);
            }
        }
        // Someone who was never inside should not wait three minutes.
        let Some(until) = deadline.filter(|d| Instant::now() < *d) else {
            return End::Unreachable;
        };
        on_event(Event::Phase(Phase::Reconnecting));
        tokio::select! {
            () = sleep(pause.min(until - Instant::now())) => {}
            () = left(commands) => return End::Left,
        }
        pause = (pause * 2).min(Duration::from_secs(8));
    }
}

fn address(host: PeerId, relay: Option<iroh::RelayUrl>) -> EndpointAddr {
    EndpointAddr::from_parts(host, relay.map(TransportAddr::Relay))
}

enum Outcome {
    End(End),
    Lost { was_inside: bool },
}

async fn talk(
    connection: &Connection,
    member: &mut Member,
    commands: &mut UnboundedReceiver<Command>,
    on_event: &OnEvent,
    status: &mut Option<ClientMsg>,
) -> Outcome {
    let mut was_inside = false;
    let lost = |was_inside| Outcome::Lost { was_inside };
    let Ok((mut out, mut input)) = connection.open_bi().await else {
        return lost(false);
    };
    if send(&mut out, &member.hello()).await.is_none() {
        return lost(false);
    }
    // Reading runs separately, because it must not be interrupted mid-message.
    let (tx, mut inbox) = channel::<HostMsg>(64);
    let reader = tokio::spawn(async move {
        while let Some(message) = receive(&mut input).await {
            if tx.send(message).await.is_err() {
                break;
            }
        }
    });
    let _stop_reader = AbortOnDrop(reader);
    let mut link = interval(Duration::from_secs(2));
    link.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            message = inbox.recv() => {
                let Some(message) = message else {
                    let why = timeout(Duration::from_secs(1), connection.closed()).await;
                    let replaced = why.is_ok_and(|e| Bye::Replaced.is_reason_of(&e));
                    connection.close(Bye::BadMessage.code(), b"");
                    return if replaced { Outcome::End(End::Replaced) } else { lost(was_inside) };
                };
                for o in member.handle(message) {
                    match o {
                        MemberOut::Send(m) => if send(&mut out, &m).await.is_none() { return lost(was_inside) },
                        MemberOut::Event(MemberEvent::Refused(why)) => {
                            connection.close(Bye::Left.code(), b"");
                            return Outcome::End(End::Refused(why));
                        }
                        MemberOut::Event(e) => {
                            match e {
                                MemberEvent::Admitted => {
                                    was_inside = true;
                                    on_event(Event::Address { host: connection.remote_id(), relay: relay_of(connection) });
                                    on_event(Event::Phase(Phase::Inside));
                                    // The host has forgotten that we are muted.
                                    if let Some(s) = status && send(&mut out, s).await.is_none() {
                                        return lost(was_inside);
                                    }
                                }
                                MemberEvent::Symbols(_) => on_event(Event::Phase(Phase::Waiting)),
                                _ => {}
                            }
                            on_event(Event::Member(e));
                        }
                    }
                }
            }
            datagram = connection.read_datagram() => match datagram {
                Ok(bytes) => if let Some(heard) = member.open_voice(&bytes) { on_event(Event::Voice(heard)) },
                Err(e) if Bye::Replaced.is_reason_of(&e) => return Outcome::End(End::Replaced),
                // Messages may still be waiting, such as the reason for closing.
                Err(_) => {
                    while let Ok(Some(m)) = timeout(Duration::from_millis(200), inbox.recv()).await {
                        if let HostMsg::Refused(why) = m { return Outcome::End(End::Refused(why)) }
                    }
                    return lost(was_inside);
                }
            },
            _ = link.tick() => if was_inside { report_link(connection, on_event) },
            command = commands.recv() => match command {
                None | Some(Command::Leave) => {
                    connection.close(Bye::Left.code(), b"");
                    return Outcome::End(End::Left);
                }
                Some(Command::CutConnection) => {
                    connection.close(Bye::BadMessage.code(), b"");
                    return lost(was_inside);
                }
                Some(Command::Voice(opus)) => if let Some(packet) = member.voice(&opus) {
                    // A full buffer drops the oldest voice, which is what we want.
                    let _ = connection.send_datagram(packet.into());
                },
                Some(command) => if let Some(m) = message(member, command, on_event) {
                    if matches!(m, ClientMsg::Status { .. }) { *status = Some(m.clone()) }
                    if send(&mut out, &m).await.is_none() { return lost(was_inside) }
                },
            },
        }
    }
}

/// Turns a command into a message, the same way for guests and the host.
pub fn message(member: &mut Member, command: Command, on_event: &OnEvent) -> Option<ClientMsg> {
    Some(match command {
        Command::Join(room) => member.join(room),
        Command::Say(say) => {
            let message = member.say(say.clone());
            if message.is_none() {
                on_event(Event::NotSent(say));
            }
            return message;
        }
        Command::CreateRoom { name, mode } => ClientMsg::CreateRoom { name, mode },
        Command::EditRoom { id, name, mode } => ClientMsg::EditRoom { id, name, mode },
        Command::DeleteRoom(id) => ClientMsg::DeleteRoom(id),
        Command::Status { muted, deafened } => ClientMsg::Status { muted, deafened },
        Command::Badge(badge) => member.wear(badge),
        Command::Look(look) => ClientMsg::Look(look),
        Command::Admit(id) => ClientMsg::Admit(id),
        Command::Decline(id) => ClientMsg::Decline(id),
        Command::Remove(id) => ClientMsg::Remove(id),
        Command::Voice(_) | Command::NewCode | Command::Leave | Command::CutConnection => {
            return None;
        }
    })
}

fn relay_of(connection: &Connection) -> Option<iroh::RelayUrl> {
    connection
        .paths()
        .iter()
        .find_map(|p| match p.remote_addr() {
            TransportAddr::Relay(url) => Some(url.clone()),
            _ => None,
        })
}

fn report_link(connection: &Connection, on_event: &OnEvent) {
    let paths = connection.paths();
    if let Some(path) = paths.iter().find(iroh::endpoint::Path::is_selected) {
        let rtt_ms = path.rtt().as_millis().try_into().unwrap_or(u32::MAX);
        on_event(Event::Link {
            direct: path.is_ip(),
            rtt_ms,
        });
    }
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
