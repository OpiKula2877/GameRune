//! One participant's side of the conversation.

use std::collections::HashSet;

use crate::{
    PeerId, SecretKey,
    code::Code,
    msg::*,
    random_bytes,
    sas::{self, SasInput},
    say::{Badge, Said, Say},
    seal::{self, Kind, KxKeys, RoomKey},
    voice::VoicePacket,
};

#[derive(Clone, Debug, PartialEq)]
pub enum MemberOut {
    Send(ClientMsg),
    Event(MemberEvent),
}

#[derive(Clone, Debug, PartialEq)]
pub enum MemberEvent {
    /// Show these while waiting for the host.
    Symbols([u8; 4]),
    Admitted,
    Refused(Refusal),
    State(Snapshot),
    Knocks(Vec<Knock>),
    Text {
        room: RoomId,
        from: PeerId,
        at_ms: u64,
        said: Said,
    },
    /// A message arrived that this device has no key for.
    Unreadable {
        room: RoomId,
        from: PeerId,
    },
    /// The host tried to turn the private room we are in into an open one.
    PrivacyLost,
}

/// A voice frame ready for the decoder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub from: PeerId,
    pub seq: u32,
    pub opus: Vec<u8>,
}

/// Keys of the private room we are in.
#[derive(Default)]
struct RoomKeys {
    current: Option<RoomKey>,
    /// Still opens packets that were on their way when the key changed.
    previous: Option<RoomKey>,
    /// Who the current key is for. We only send while this matches the room.
    roster: Option<[u8; 32]>,
}

impl RoomKeys {
    fn install(&mut self, key: RoomKey, roster: [u8; 32]) {
        self.previous = self.current.replace(key);
        self.roster = Some(roster);
    }

    fn by_id(&mut self, id: u32) -> Option<&mut RoomKey> {
        [&mut self.current, &mut self.previous]
            .into_iter()
            .flatten()
            .find(|k| k.id == id)
    }
}

pub struct Member {
    device: SecretKey,
    host: PeerId,
    code: Option<Code>,
    name: String,
    badge: Option<Badge>,
    kx: KxKeys,
    nonce: [u8; 32],
    state: Option<Snapshot>,
    /// The room to return to after a lost connection.
    wanted: RoomId,
    keys: RoomKeys,
    keys_room: RoomId,
    was_private: HashSet<RoomId>,
    voice_seq: u32,
    text_count: u64,
}

impl Member {
    pub fn new(device: SecretKey, host: PeerId, code: Option<Code>, name: &str) -> Self {
        Self {
            kx: KxKeys::new(&device),
            device,
            host,
            code,
            name: name.into(),
            badge: None,
            nonce: random_bytes(),
            state: None,
            wanted: LOBBY,
            keys: RoomKeys::default(),
            keys_room: LOBBY,
            was_private: HashSet::new(),
            voice_seq: 0,
            text_count: 0,
        }
    }

    pub fn id(&self) -> PeerId {
        self.device.public()
    }

    /// Sent now and after every new connection.
    pub fn wear(&mut self, badge: Badge) -> ClientMsg {
        self.badge = Some(badge);
        ClientMsg::Badge(badge)
    }

    /// The first message of every connection. Starts a new session.
    pub fn hello(&mut self) -> ClientMsg {
        self.kx = KxKeys::new(&self.device);
        self.nonce = random_bytes();
        self.state = None;
        self.keys = RoomKeys::default();
        ClientMsg::Hello {
            version: VERSION,
            name: self.name.clone(),
            kx: self.kx.card.clone(),
            commit: sas::commit(&self.nonce),
        }
    }

    pub fn handle(&mut self, msg: HostMsg) -> Vec<MemberOut> {
        use MemberOut::{Event, Send};
        match msg {
            HostMsg::Challenge(host_nonce) => {
                let symbols = sas::symbols(&SasInput {
                    code: self.code.as_ref().map_or("", Code::as_str),
                    host: self.host,
                    guest: self.id(),
                    host_nonce,
                    guest_nonce: self.nonce,
                });
                vec![
                    Event(MemberEvent::Symbols(symbols)),
                    Send(ClientMsg::Reveal(self.nonce)),
                ]
            }
            HostMsg::Admitted => {
                let mut out = vec![Event(MemberEvent::Admitted)];
                out.extend(self.badge.map(|b| Send(ClientMsg::Badge(b))));
                if self.wanted != LOBBY {
                    out.push(Send(ClientMsg::Join(self.wanted)));
                }
                out
            }
            HostMsg::Refused(why) => vec![Event(MemberEvent::Refused(why))],
            HostMsg::Knocks(list) => vec![Event(MemberEvent::Knocks(list))],
            HostMsg::State(state) => self.update(state),
            HostMsg::RoomKey { from, key } => {
                self.receive_key(from, &key);
                vec![]
            }
            HostMsg::Text {
                room,
                from,
                at_ms,
                body,
            } => {
                let event = match self.read(room, from, body) {
                    Some(said) => MemberEvent::Text {
                        room,
                        from,
                        at_ms,
                        said,
                    },
                    None => MemberEvent::Unreadable { room, from },
                };
                vec![Event(event)]
            }
        }
    }

    pub fn join(&mut self, room: RoomId) -> ClientMsg {
        self.wanted = room;
        ClientMsg::Join(room)
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.state.as_ref()
    }

    pub fn room(&self) -> Option<&Room> {
        self.state.as_ref()?.room_of(self.id())
    }

    /// A message for the current room. `None` while a private room has no key
    /// for exactly the people who are in it.
    pub fn text(&mut self, text: &str) -> Option<ClientMsg> {
        self.say(Say::text(text))
    }

    pub fn say(&mut self, say: Say) -> Option<ClientMsg> {
        let n = u64::from_le_bytes(random_bytes::<32>()[..8].try_into().ok()?);
        let said = Said { n, say };
        let room = self.open_channel()?;
        let body = if room.1 == RoomMode::Private {
            let me = self.id();
            let key = self.sending_key()?;
            let key_id = key.id;
            let count = self.text_count;
            let key = self.keys.current.as_mut()?;
            let bytes = key.seal(me, Kind::Text, room.0, count, &encode(&said));
            self.text_count += 1;
            Body::Sealed {
                key_id,
                count,
                bytes,
            }
        } else {
            Body::Plain(said)
        };
        Some(ClientMsg::Text { room: room.0, body })
    }

    /// A voice packet for the current room, or `None` where nobody may speak.
    pub fn voice(&mut self, opus: &[u8]) -> Option<Vec<u8>> {
        let (room, mode) = self.open_channel()?;
        let seq = self.voice_seq;
        let (key_id, payload) = match mode {
            RoomMode::Silent => return None,
            RoomMode::Voice => (0, opus.to_vec()),
            RoomMode::Private => {
                let me = self.id();
                let key = self.sending_key()?;
                (key.id, key.seal(me, Kind::Voice, room, seq.into(), opus))
            }
        };
        // At 50 packets a second this lasts longer than two years.
        self.voice_seq = seq.checked_add(1)?;
        let packet = VoicePacket {
            slot: 0,
            room,
            seq,
            key_id,
            payload,
        };
        Some(packet.encode())
    }

    pub fn open_voice(&mut self, datagram: &[u8]) -> Option<Heard> {
        let p = VoicePacket::decode(datagram)?;
        let (room, mode) = self.open_channel()?;
        let state = self.state.as_ref()?;
        let from = state.peers.iter().find(|x| x.slot == p.slot)?.id;
        if p.room != room || !state.room(room)?.members.contains(&from) {
            return None;
        }
        let opus = match mode {
            RoomMode::Silent => return None,
            RoomMode::Voice => (p.key_id == 0).then_some(p.payload)?,
            RoomMode::Private => {
                let key = self.keys.by_id(p.key_id)?;
                key.open(from, Kind::Voice, room, p.seq.into(), &p.payload)?
            }
        };
        Some(Heard {
            from,
            seq: p.seq,
            opus,
        })
    }

    /// The current room, unless it stopped being private under our feet.
    fn open_channel(&self) -> Option<(RoomId, RoomMode)> {
        let room = self.room()?;
        let downgraded = room.mode != RoomMode::Private && self.was_private.contains(&room.id);
        (!downgraded).then_some((room.id, room.mode))
    }

    fn sending_key(&mut self) -> Option<&mut RoomKey> {
        let state = self.state.as_ref()?;
        let now = seal::roster(state, self.keys_room)?;
        (self.keys.roster == Some(now))
            .then_some(self.keys.current.as_mut())
            .flatten()
    }

    fn update(&mut self, state: Snapshot) -> Vec<MemberOut> {
        let mut out = vec![];
        if state.room(self.wanted).is_none() {
            self.wanted = LOBBY;
        }
        let private = state.rooms.iter().filter(|r| r.mode == RoomMode::Private);
        self.was_private.extend(private.map(|r| r.id));
        self.state = Some(state);

        if let Some(room) = self.room() {
            let (id, mode, first) = (room.id, room.mode, room.members.first().copied());
            if id != self.keys_room {
                self.keys = RoomKeys::default();
                self.keys_room = id;
            }
            if mode == RoomMode::Private {
                let first = first == Some(self.id());
                if first && self.sending_key().is_none() {
                    out.extend(self.make_key(id).map(MemberOut::Send));
                }
            } else if self.was_private.contains(&id) {
                self.keys = RoomKeys::default();
                out.push(MemberOut::Send(self.join(LOBBY)));
                out.push(MemberOut::Event(MemberEvent::PrivacyLost));
            }
        }
        out.extend(
            self.state
                .clone()
                .map(|s| MemberOut::Event(MemberEvent::State(s))),
        );
        out
    }

    fn make_key(&mut self, room: RoomId) -> Option<ClientMsg> {
        let state = self.state.as_ref()?;
        let (key, msg) = seal::make_room_key(&self.device, &self.kx, state, room)?;
        self.keys.install(key, msg.roster);
        Some(ClientMsg::RoomKey(msg))
    }

    /// Accepts a key only from the room's first member, and only if it was made
    /// for exactly the people we see in the room now.
    fn receive_key(&mut self, from: PeerId, msg: &RoomKeyMsg) -> Option<()> {
        let state = self.state.as_ref()?;
        let room = self.room()?;
        let expected = room.mode == RoomMode::Private
            && room.id == msg.room
            && room.members.first() == Some(&from)
            && from != self.id()
            && seal::roster(state, room.id) == Some(msg.roster);
        if !expected {
            return None;
        }
        let card = &state.peer(from)?.kx;
        let key = seal::open_room_key(self.id(), &self.kx, from, card, msg)?;
        self.keys.install(key, msg.roster);
        Some(())
    }

    fn read(&mut self, room: RoomId, from: PeerId, body: Body) -> Option<Said> {
        let (here, mode) = self.open_channel()?;
        if room != here {
            return None;
        }
        let said = match (mode, body) {
            (
                RoomMode::Private,
                Body::Sealed {
                    key_id,
                    count,
                    bytes,
                },
            ) => {
                let key = self.keys.by_id(key_id)?;
                let text = key.open(from, Kind::Text, room, count, &bytes)?;
                decode(&text)?
            }
            (RoomMode::Voice | RoomMode::Silent, Body::Plain(said)) => said,
            _ => return None,
        };
        said.say.is_fine().then_some(said)
    }
}
