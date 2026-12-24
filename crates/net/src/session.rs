//! What the window uses: start a session, send commands, receive events.

use std::{collections::HashSet, net::Ipv4Addr, sync::Arc, time::Duration};

use gamerune_proto::{
    PeerId, SecretKey,
    code::Code,
    member::{Heard, MemberEvent},
    msg::{Refusal, RoomId, RoomMode},
    say::{Badge, Say},
};
use iroh::{Endpoint, EndpointAddr, RelayMode, RelayUrl, TransportAddr, endpoint::presets};
use tokio::{
    runtime::Runtime,
    sync::mpsc::{UnboundedSender, unbounded_channel},
    time::timeout,
};

use crate::{client, host, wire};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Looking the code up, or checking that ours is free.
    Searching,
    Connecting,
    /// At the door, until the host decides.
    Waiting,
    Inside,
    Reconnecting,
    Ended(End),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Left,
    /// Nobody hosts this code.
    NotFound,
    /// Someone already hosts this code.
    CodeTaken,
    /// The host does not answer.
    Unreachable,
    /// This computer has no connection to any relay.
    Offline,
    /// The same device joined from another window.
    Replaced,
    Refused(Refusal),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Phase(Phase),
    /// The code people can use to join.
    Code(Code),
    /// Someone else now answers for our code.
    CodeLost,
    /// Where the host is, to save for next time.
    Address {
        host: PeerId,
        relay: Option<RelayUrl>,
    },
    Member(MemberEvent),
    Voice(Heard),
    Link {
        direct: bool,
        rtt_ms: u32,
    },
    /// The private room has no key yet. Holds what was said, so it is not lost.
    NotSent(Say),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Join(RoomId),
    Say(Say),
    Badge(Badge),
    /// Only the host decides this.
    Look(u8),
    CreateRoom {
        name: String,
        mode: RoomMode,
    },
    EditRoom {
        id: RoomId,
        name: String,
        mode: RoomMode,
    },
    DeleteRoom(RoomId),
    Status {
        muted: bool,
        deafened: bool,
    },
    Voice(Vec<u8>),
    Admit(PeerId),
    Decline(PeerId),
    Remove(PeerId),
    /// Replaces the code with a new random one.
    NewCode,
    Leave,
    /// Breaks the connection as a network failure would.
    #[doc(hidden)]
    CutConnection,
}

pub enum HostCode {
    Random,
    Own(Code),
    /// Reachable only for devices that already know this one.
    None,
}

pub struct HostOptions {
    pub name: String,
    pub badge: Badge,
    pub look: u8,
    pub server: String,
    pub rooms: Vec<(String, RoomMode)>,
    pub code: HostCode,
    pub trusted: HashSet<PeerId>,
}

pub enum Target {
    Code(Code),
    Saved {
        host: PeerId,
        relay: Option<RelayUrl>,
    },
    Address(EndpointAddr),
}

pub struct JoinOptions {
    pub name: String,
    pub badge: Badge,
    pub target: Target,
}

/// This device on the network.
pub struct Net {
    endpoint: Endpoint,
    /// `None` only while dropping.
    runtime: Option<Runtime>,
}

impl Net {
    /// Direct connections where possible, public iroh relays otherwise.
    pub fn online(device: SecretKey) -> std::io::Result<Self> {
        Self::start(Endpoint::builder(presets::N0).secret_key(device))
    }

    /// Only reachable from this computer. For tests.
    pub fn local(device: SecretKey) -> std::io::Result<Self> {
        let builder = Endpoint::builder(presets::Minimal)
            .secret_key(device)
            .relay_mode(RelayMode::Disabled)
            .clear_ip_transports()
            .bind_addr((Ipv4Addr::LOCALHOST, 0))
            .map_err(std::io::Error::other)?;
        Self::start(builder)
    }

    fn start(builder: iroh::endpoint::Builder) -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("net")
            .enable_all()
            .build()?;
        let endpoint = runtime
            .block_on(builder.transport_config(wire::transport()).bind())
            .map_err(std::io::Error::other)?;
        Ok(Self {
            endpoint,
            runtime: Some(runtime),
        })
    }

    pub fn id(&self) -> PeerId {
        self.endpoint.id()
    }

    /// The address on this computer, for [`Target::Address`].
    pub fn local_addr(&self) -> Option<EndpointAddr> {
        let sockets = self.endpoint.bound_sockets();
        let local = sockets.into_iter().map(TransportAddr::Ip);
        Some(EndpointAddr::from_parts(self.id(), local))
    }

    pub fn host(
        &self,
        options: HostOptions,
        on_event: Box<dyn Fn(Event) + Send + Sync>,
    ) -> Session {
        let (tx, rx) = unbounded_channel();
        self.spawn(host::run(
            self.endpoint.clone(),
            options,
            rx,
            Arc::from(on_event),
        ));
        Session(tx)
    }

    pub fn join(
        &self,
        options: JoinOptions,
        on_event: Box<dyn Fn(Event) + Send + Sync>,
    ) -> Session {
        let (tx, rx) = unbounded_channel();
        self.spawn(client::run(
            self.endpoint.clone(),
            options,
            rx,
            Arc::from(on_event),
        ));
        Session(tx)
    }

    fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        if let Some(runtime) = &self.runtime {
            runtime.spawn(task);
        }
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            // Tells the others that we are gone, so nobody waits for a timeout.
            let _ = runtime
                .block_on(async { timeout(Duration::from_secs(2), self.endpoint.close()).await });
            runtime.shutdown_background();
        }
    }
}

/// A running session. Dropping it leaves.
#[derive(Clone)]
pub struct Session(UnboundedSender<Command>);

impl Session {
    pub fn send(&self, command: Command) {
        // Fails only when the session has already ended.
        let _ = self.0.send(command);
    }
}
