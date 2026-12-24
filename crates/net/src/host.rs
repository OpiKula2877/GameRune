//! The host's session: one task owns the rules, small tasks move the bytes.

use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use gamerune_proto::{
    PeerId,
    code::Code,
    hub::Hub,
    member::{Member, MemberEvent, MemberOut},
    msg::{ClientMsg, HostMsg, Refusal},
    random_bytes,
};
use iroh::{
    Endpoint, RelayUrl,
    endpoint::{Connection, Incoming},
};
use tokio::{
    sync::mpsc::{Receiver, Sender, UnboundedReceiver, channel, error::TrySendError},
    task::{AbortHandle, JoinSet},
    time::{interval_at, sleep, timeout},
};

use crate::{
    Command, End, Event, HostCode, HostOptions, Phase,
    client::message,
    lookup::{Claim, Finder, Ticket},
    wire::{ALPN, Bye, OnEvent, receive, send},
};

const HANDSHAKE: Duration = Duration::from_secs(10);
/// Connections at once, including people at the door.
const MAX_CONNECTIONS: usize = 32;
const FIND_RELAY: Duration = Duration::from_secs(8);
const CHECK_CODE: Duration = Duration::from_secs(60);

enum In {
    Connected(Connection, Sender<HostMsg>, u64),
    Message(PeerId, u64, ClientMsg),
    Voice(PeerId, u64, Vec<u8>),
    Gone(PeerId, u64),
    Code(Result<(Code, Claim), End>),
    CodeIsOurs(bool),
}

struct Guest {
    /// Tells a new connection from the old one of the same device.
    number: u64,
    connection: Connection,
    out: Sender<HostMsg>,
}

pub async fn run(
    endpoint: Endpoint,
    options: HostOptions,
    mut commands: UnboundedReceiver<Command>,
    on_event: OnEvent,
) {
    let claimed = match options.code {
        HostCode::None => None,
        code => {
            on_event(Event::Phase(Phase::Searching));
            let claiming = async {
                // Just after the start we may not have a relay yet, and the
                // ticket has to name it.
                let _ = timeout(FIND_RELAY, endpoint.online()).await;
                claim(code, ticket(&endpoint)).await
            };
            let result = tokio::select! {
                r = claiming => r,
                () = crate::client::left(&mut commands) => Err(End::Left),
            };
            match result {
                Ok(claimed) => Some(claimed),
                Err(end) => return on_event(Event::Phase(Phase::Ended(end))),
            }
        }
    };

    let me = endpoint.id();
    let mut hub = Hub::new(me, &options.server, &options.rooms, options.trusted);
    hub.set_look(options.look);
    let mut member = Member::new(endpoint.secret_key().clone(), me, None, &options.name);
    member.wear(options.badge);
    let (tx, inbox) = channel(256);
    let mut host = Host {
        hub,
        member,
        me,
        guests: HashMap::new(),
        code: None,
        code_ours: true,
        tasks: JoinSet::new(),
        checking: None,
        endpoint,
        tx,
        on_event,
    };
    if let Some(claimed) = claimed {
        host.install_code(claimed);
    }
    host.serve(inbox, commands).await;
}

fn ticket(endpoint: &Endpoint) -> Ticket {
    let relay: Option<RelayUrl> = endpoint.addr().relay_urls().next().cloned();
    Ticket {
        host: endpoint.id(),
        relay,
    }
}

/// Finds a free code, or checks the chosen one, and starts answering for it.
async fn claim(code: HostCode, ticket: Ticket) -> Result<(Code, Claim), End> {
    let finder = Finder::new().await.map_err(|_| End::Offline)?;
    let taken = async |code: &Code| {
        let found = finder.find(code).await;
        found.is_some_and(|t| t.host != ticket.host)
    };
    let mut result = Err(End::CodeTaken);
    match code {
        HostCode::Own(code) => {
            if !taken(&code).await {
                result = Ok(code);
            }
        }
        // Collisions are not worth mentioning, there are plenty of codes.
        HostCode::Random => {
            for _ in 0..20 {
                let code = Code::random(&mut || u32::from_le_bytes(random_bytes()));
                if !taken(&code).await {
                    result = Ok(code);
                    break;
                }
            }
        }
        HostCode::None => {}
    }
    tokio::spawn(finder.close());
    let code = result?;
    let claim = Claim::new(&code, ticket).await.map_err(|_| End::Offline)?;
    Ok((code, claim))
}

struct Host {
    hub: Hub,
    /// The host's own seat in the server.
    member: Member,
    me: PeerId,
    guests: HashMap<PeerId, Guest>,
    code: Option<(Code, Claim)>,
    code_ours: bool,
    tasks: JoinSet<()>,
    checking: Option<AbortHandle>,
    endpoint: Endpoint,
    tx: Sender<In>,
    on_event: OnEvent,
}

impl Host {
    async fn serve(mut self, mut inbox: Receiver<In>, mut commands: UnboundedReceiver<Command>) {
        self.endpoint.set_alpns(vec![ALPN.to_vec()]);
        let hello = self.member.hello();
        self.send_as_host(hello);
        let mut number = 0;
        loop {
            tokio::select! {
                incoming = self.endpoint.accept() => {
                    let Some(incoming) = incoming else { break };
                    // Finished tasks no longer count as connections.
                    while self.tasks.try_join_next().is_some() {}
                    if self.tasks.len() >= MAX_CONNECTIONS {
                        incoming.refuse();
                        continue;
                    }
                    number += 1;
                    self.tasks.spawn(guest(incoming, number, self.tx.clone()));
                }
                Some(event) = inbox.recv() => self.incoming(event),
                command = commands.recv() => match command {
                    None | Some(Command::Leave) => break,
                    Some(command) => self.command(command),
                },
            }
        }
        self.close().await;
    }

    fn incoming(&mut self, event: In) {
        match event {
            In::Connected(connection, out, number) => {
                let peer = connection.remote_id();
                let guest = Guest {
                    number,
                    connection,
                    out,
                };
                if let Some(old) = self.guests.insert(peer, guest) {
                    old.connection.close(Bye::Replaced.code(), b"");
                }
            }
            In::Message(peer, number, message) if self.is_current(peer, number) => {
                let out = self.hub.handle(peer, message, now_ms());
                self.deliver(out);
            }
            In::Voice(peer, number, bytes) if self.is_current(peer, number) => {
                self.voice(peer, &bytes);
            }
            In::Gone(peer, number) if self.is_current(peer, number) => {
                self.guests.remove(&peer);
                let out = self.hub.disconnect(peer);
                self.deliver(out);
            }
            In::Code(Ok(claimed)) => self.install_code(claimed),
            // Keep the old code if no new one could be had.
            In::Code(Err(_)) => (self.on_event)(Event::CodeLost),
            In::CodeIsOurs(ours) if ours != self.code_ours => {
                self.code_ours = ours;
                match &self.code {
                    Some((code, _)) if ours => (self.on_event)(Event::Code(code.clone())),
                    _ => (self.on_event)(Event::CodeLost),
                }
            }
            _ => {}
        }
    }

    fn is_current(&self, peer: PeerId, number: u64) -> bool {
        self.guests.get(&peer).is_some_and(|g| g.number == number)
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Voice(opus) => {
                if let Some(packet) = self.member.voice(&opus) {
                    self.voice(self.me, &packet);
                }
            }
            Command::NewCode => {
                let (tx, ticket) = (self.tx.clone(), ticket(&self.endpoint));
                tokio::spawn(async move {
                    let result = claim(HostCode::Random, ticket).await;
                    let _ = tx.send(In::Code(result)).await;
                });
            }
            command => {
                if let Some(m) = message(&mut self.member, command, &self.on_event) {
                    self.send_as_host(m);
                }
            }
        }
    }

    fn send_as_host(&mut self, message: ClientMsg) {
        let out = self.hub.handle(self.me, message, now_ms());
        self.deliver(out);
    }

    /// Sends in order. Our own seat may answer, which adds to the queue.
    fn deliver(&mut self, out: Vec<(PeerId, HostMsg)>) {
        let mut queue = VecDeque::from(out);
        while let Some((to, message)) = queue.pop_front() {
            if to != self.me {
                self.post(to, message);
                continue;
            }
            for o in self.member.handle(message) {
                match o {
                    MemberOut::Send(m) => queue.extend(self.hub.handle(self.me, m, now_ms())),
                    MemberOut::Event(e) => {
                        if e == MemberEvent::Admitted {
                            (self.on_event)(Event::Phase(Phase::Inside));
                        }
                        (self.on_event)(Event::Member(e));
                    }
                }
            }
        }
    }

    fn post(&mut self, to: PeerId, message: HostMsg) {
        let Some(guest) = self.guests.get(&to) else {
            return;
        };
        if let Err(TrySendError::Full(_)) = guest.out.try_send(message) {
            // Dropping one message would leave them with a wrong picture, so
            // they have to reconnect.
            guest.connection.close(Bye::TooSlow.code(), b"");
        }
    }

    fn voice(&mut self, from: PeerId, packet: &[u8]) {
        let Some((targets, packet)) = self.hub.voice(from, packet) else {
            return;
        };
        let packet = bytes::Bytes::from(packet);
        for to in targets {
            if to == self.me {
                if let Some(heard) = self.member.open_voice(&packet) {
                    (self.on_event)(Event::Voice(heard));
                }
            } else if let Some(guest) = self.guests.get(&to) {
                let _ = guest.connection.send_datagram(packet.clone());
            }
        }
    }

    fn install_code(&mut self, claimed: (Code, Claim)) {
        let code = claimed.0.clone();
        self.hub.set_code(Some(code.clone()));
        self.code = Some(claimed);
        self.code_ours = true;
        (self.on_event)(Event::Code(code.clone()));
        if let Some(old) = self.checking.take() {
            old.abort();
        }
        let (tx, me) = (self.tx.clone(), self.me);
        self.checking = Some(tokio::spawn(check_code(code, me, tx)).abort_handle());
    }

    async fn close(mut self) {
        self.endpoint.set_alpns(vec![]);
        for guest in self.guests.values() {
            let _ = guest.out.try_send(HostMsg::Refused(Refusal::HostLeft));
        }
        if let Some(task) = self.checking.take() {
            task.abort();
        }
        self.code = None;
        // The guests hang up once they have read the message.
        let all = async { while self.tasks.join_next().await.is_some() {} };
        let _ = timeout(Duration::from_secs(3), all).await;
        for guest in self.guests.values() {
            guest.connection.close(Bye::Left.code(), b"");
        }
        (self.on_event)(Event::Phase(Phase::Ended(End::Left)));
    }
}

/// Two hosts may pick the same code at the same moment, and anyone can take a
/// known one over. Asking for our own code from time to time reveals both.
async fn check_code(code: Code, me: PeerId, tx: Sender<In>) {
    let mut every = interval_at(
        tokio::time::Instant::now() + Duration::from_secs(3),
        CHECK_CODE,
    );
    let mut finder = None;
    loop {
        every.tick().await;
        if finder.is_none() {
            finder = Finder::new().await.ok();
        }
        let Some(f) = &finder else { continue };
        // No answer says more about our connection than about the code.
        if let Some(ticket) = f.find(&code).await
            && tx.send(In::CodeIsOurs(ticket.host == me)).await.is_err()
        {
            return;
        }
    }
}

/// Looks after one connection until it ends.
async fn guest(incoming: Incoming, number: u64, tx: Sender<In>) {
    let connect = async {
        let connection = incoming.await.ok()?;
        let streams = connection.accept_bi().await.ok()?;
        Some((connection, streams))
    };
    let Ok(Some((connection, (mut out, mut input)))) = timeout(HANDSHAKE, connect).await else {
        return;
    };
    let peer = connection.remote_id();
    let (post, mut letters) = channel::<HostMsg>(256);
    if tx
        .send(In::Connected(connection.clone(), post, number))
        .await
        .is_err()
    {
        return;
    }
    let read = async {
        while let Some(message) = receive(&mut input).await {
            if tx.send(In::Message(peer, number, message)).await.is_err() {
                break;
            }
        }
    };
    let write = async {
        while let Some(message) = letters.recv().await {
            if send(&mut out, &message).await.is_none() {
                return;
            }
            if matches!(message, HostMsg::Refused(_)) {
                let _ = out.finish();
                // The guest closes after reading this. Do not wait forever.
                tokio::select! {
                    _ = connection.closed() => {}
                    () = sleep(Duration::from_secs(2)) => {}
                }
                return;
            }
        }
        // The host dropped us; the connection is being closed.
        connection.closed().await;
    };
    let hear = async {
        while let Ok(bytes) = connection.read_datagram().await {
            // Voice may be dropped under load, messages may not.
            let _ = tx.try_send(In::Voice(peer, number, bytes.to_vec()));
        }
    };
    tokio::select! {
        () = async { tokio::join!(read, hear); } => {}
        () = write => {}
    }
    connection.close(Bye::Refused.code(), b"");
    let _ = tx.send(In::Gone(peer, number)).await;
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().try_into().unwrap_or(u64::MAX))
}
