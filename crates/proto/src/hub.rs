//! The host's rules: who gets in, who is where, and who receives what.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::{
    PeerId,
    code::Code,
    msg::*,
    random_bytes,
    sas::{self, SasInput},
    say::{Badge, MAX_PICTURE, Say},
    voice::VoicePacket,
};

pub const MAX_PEOPLE: usize = 10;
pub const MAX_WAITING: usize = 5;
pub const MAX_ROOMS: usize = 20;
const DECLINED_FOR_MS: u64 = 30_000;
const KNOCKS_PER_MINUTE: usize = 10;
/// Messages above this size, such as pictures, are limited in number.
const HEAVY: usize = 16 * 1024;
const HEAVY_PER_10_S: usize = 5;

pub type Out = Vec<(PeerId, HostMsg)>;

struct Stranger {
    id: PeerId,
    name: String,
    kx: KxCard,
    commit: [u8; 32],
    host_nonce: [u8; 32],
    /// Known once the guest has revealed its number.
    symbols: Option<[u8; 4]>,
}

pub struct Hub {
    state: Snapshot,
    code: Option<Code>,
    next_room: RoomId,
    trusted: HashSet<PeerId>,
    strangers: Vec<Stranger>,
    declined: HashMap<PeerId, u64>,
    knocks: VecDeque<u64>,
    heavy: HashMap<PeerId, VecDeque<u64>>,
}

impl Hub {
    pub fn new(
        host: PeerId,
        server: &str,
        rooms: &[(String, RoomMode)],
        trusted: HashSet<PeerId>,
    ) -> Self {
        let mut hub = Self {
            state: Snapshot {
                server: clean_name(server).unwrap_or_else(|| "GameRune".into()),
                look: 0,
                host,
                rooms: vec![Room {
                    id: LOBBY,
                    name: String::new(),
                    mode: RoomMode::Silent,
                    members: vec![],
                }],
                peers: vec![],
            },
            code: None,
            next_room: 1,
            trusted,
            strangers: vec![],
            declined: HashMap::new(),
            knocks: VecDeque::new(),
            heavy: HashMap::new(),
        };
        for (name, mode) in rooms {
            hub.create_room(name, *mode);
        }
        hub
    }

    pub fn set_code(&mut self, code: Option<Code>) {
        self.code = code;
    }

    pub fn set_look(&mut self, look: u8) {
        self.state.look = look;
    }

    pub fn trusted(&self) -> &HashSet<PeerId> {
        &self.trusted
    }

    pub fn state(&self) -> &Snapshot {
        &self.state
    }

    pub fn handle(&mut self, from: PeerId, msg: ClientMsg, now_ms: u64) -> Out {
        match msg {
            ClientMsg::Hello {
                version,
                name,
                kx,
                commit,
            } => {
                return self.hello(from, version, &name, kx, commit, now_ms);
            }
            ClientMsg::Reveal(nonce) => return self.reveal(from, nonce, now_ms),
            _ => {}
        }
        // Everything else needs a place inside.
        let Some(room) = self.state.room_of(from).map(|r| r.id) else {
            return vec![];
        };
        let is_host = from == self.state.host;
        match msg {
            ClientMsg::Join(id) if id != room && self.state.room(id).is_some() => {
                self.place(from, id);
            }
            ClientMsg::CreateRoom { name, mode } => {
                if !self.create_room(&name, mode) {
                    return vec![];
                }
            }
            ClientMsg::EditRoom { id, name, mode } if is_host && id != LOBBY => {
                let Some(r) = self.state.rooms.iter_mut().find(|r| r.id == id) else {
                    return vec![];
                };
                if let Some(name) = clean_name(&name) {
                    r.name = name;
                }
                // Privacy is decided when a room is made and never changes.
                if r.mode != RoomMode::Private && mode != RoomMode::Private {
                    r.mode = mode;
                }
            }
            ClientMsg::DeleteRoom(id) if is_host && id != LOBBY => {
                let Some(at) = self.state.rooms.iter().position(|r| r.id == id) else {
                    return vec![];
                };
                let gone = self.state.rooms.remove(at);
                for peer in gone.members {
                    self.place(peer, LOBBY);
                }
            }
            ClientMsg::Status { muted, deafened } => {
                let peer = self.state.peers.iter_mut().find(|p| p.id == from);
                if let Some(p) = peer {
                    (p.muted, p.deafened) = (muted, deafened);
                }
            }
            ClientMsg::Badge(badge) => {
                if let Some(p) = self.state.peers.iter_mut().find(|p| p.id == from) {
                    p.badge = badge;
                }
            }
            ClientMsg::Look(look) if is_host => self.state.look = look,
            ClientMsg::Text { room: to, body } if to == room => {
                return self.text(from, room, body, now_ms);
            }
            ClientMsg::RoomKey(key) if key.room == room => {
                let others = self.others(from, room);
                return others
                    .map(|to| {
                        (
                            to,
                            HostMsg::RoomKey {
                                from,
                                key: key.clone(),
                            },
                        )
                    })
                    .collect();
            }
            ClientMsg::Admit(id) if is_host => return self.admit(id),
            ClientMsg::Decline(id) if is_host => {
                if !self.forget_stranger(id) {
                    return vec![];
                }
                self.declined.insert(id, now_ms);
                return vec![(id, HostMsg::Refused(Refusal::Declined)), self.knock_list()];
            }
            ClientMsg::Remove(id) if is_host && id != from => {
                self.trusted.remove(&id);
                self.take_out(id);
                let mut out = vec![(id, HostMsg::Refused(Refusal::Removed))];
                out.extend(self.broadcast());
                return out;
            }
            _ => return vec![],
        }
        self.broadcast()
    }

    pub fn disconnect(&mut self, peer: PeerId) -> Out {
        if self.forget_stranger(peer) {
            return vec![self.knock_list()];
        }
        if self.take_out(peer) {
            self.broadcast()
        } else {
            vec![]
        }
    }

    /// Who receives a voice packet, and the packet with the speaker filled in.
    pub fn voice(&self, from: PeerId, datagram: &[u8]) -> Option<(Vec<PeerId>, Vec<u8>)> {
        let mut packet = VoicePacket::decode(datagram)?;
        let room = self.state.room_of(from)?;
        let sealed = packet.key_id != 0;
        let allowed = match room.mode {
            RoomMode::Silent => false,
            RoomMode::Voice => !sealed,
            RoomMode::Private => sealed,
        };
        if !allowed || packet.room != room.id {
            return None;
        }
        packet.slot = self.state.peer(from)?.slot;
        Some((self.others(from, room.id).collect(), packet.encode()))
    }

    fn hello(
        &mut self,
        from: PeerId,
        version: u16,
        name: &str,
        kx: KxCard,
        commit: [u8; 32],
        now: u64,
    ) -> Out {
        let refuse = |why| vec![(from, HostMsg::Refused(why))];
        if version != VERSION {
            return refuse(Refusal::Version);
        }
        // A new connection from the same device replaces the old one.
        let was_inside = self.take_out(from);
        self.forget_stranger(from);
        let name = clean_name(name).unwrap_or_else(|| "?".into());
        if self.state.peers.len() >= MAX_PEOPLE {
            return refuse(Refusal::Full);
        }
        if from == self.state.host || self.trusted.contains(&from) {
            return self.enter(from, name, kx);
        }
        let mut out = if was_inside { self.broadcast() } else { vec![] };
        self.declined.retain(|_, at| now < *at + DECLINED_FOR_MS);
        self.knocks.retain(|at| now < at + 60_000);
        if self.declined.contains_key(&from)
            || self.strangers.len() >= MAX_WAITING
            || self.knocks.len() >= KNOCKS_PER_MINUTE
        {
            out.extend(refuse(Refusal::TryLater));
            return out;
        }
        self.knocks.push_back(now);
        let host_nonce = random_bytes();
        self.strangers.push(Stranger {
            id: from,
            name,
            kx,
            commit,
            host_nonce,
            symbols: None,
        });
        out.push((from, HostMsg::Challenge(host_nonce)));
        out
    }

    fn reveal(&mut self, from: PeerId, nonce: [u8; 32], now: u64) -> Out {
        let code = self.code.as_ref().map_or("", Code::as_str);
        let host = self.state.host;
        let Some(s) = self
            .strangers
            .iter_mut()
            .find(|s| s.id == from && s.symbols.is_none())
        else {
            return vec![];
        };
        if sas::commit(&nonce) != s.commit {
            self.forget_stranger(from);
            self.declined.insert(from, now);
            return vec![(from, HostMsg::Refused(Refusal::Declined))];
        }
        s.symbols = Some(sas::symbols(&SasInput {
            code,
            host,
            guest: from,
            host_nonce: s.host_nonce,
            guest_nonce: nonce,
        }));
        vec![self.knock_list()]
    }

    fn admit(&mut self, id: PeerId) -> Out {
        let ready = |s: &Stranger| s.id == id && s.symbols.is_some();
        let Some(at) = self.strangers.iter().position(ready) else {
            return vec![];
        };
        let s = self.strangers.remove(at);
        let mut out = vec![self.knock_list()];
        if self.state.peers.len() >= MAX_PEOPLE {
            out.push((id, HostMsg::Refused(Refusal::Full)));
            return out;
        }
        self.trusted.insert(id);
        out.extend(self.enter(id, s.name, s.kx));
        out
    }

    fn enter(&mut self, id: PeerId, name: String, kx: KxCard) -> Out {
        let used: HashSet<u8> = self.state.peers.iter().map(|p| p.slot).collect();
        let slot = (0..=u8::MAX).find(|s| !used.contains(s)).unwrap_or(u8::MAX);
        self.state.peers.push(Peer {
            id,
            slot,
            name,
            muted: false,
            deafened: false,
            kx,
            badge: Badge::of(id),
        });
        self.place(id, LOBBY);
        let mut out = vec![(id, HostMsg::Admitted)];
        out.extend(self.broadcast());
        out
    }

    fn text(&mut self, from: PeerId, room: RoomId, body: Body, at_ms: u64) -> Out {
        let private = self
            .state
            .room(room)
            .is_some_and(|r| r.mode == RoomMode::Private);
        let ok = match &body {
            Body::Plain(said) => !private && said.say.is_fine(),
            Body::Sealed { bytes, .. } => private && bytes.len() <= MAX_PICTURE + 1024,
        };
        if !ok || !self.has_room_for(from, &body, at_ms) {
            return vec![];
        }
        let members = self.state.room(room).map_or(&[][..], |r| &r.members);
        let msg = HostMsg::Text {
            room,
            from,
            at_ms,
            body,
        };
        members.iter().map(|to| (*to, msg.clone())).collect()
    }

    /// Keeps one person from flooding everyone's connection with pictures.
    fn has_room_for(&mut self, from: PeerId, body: &Body, now: u64) -> bool {
        let size = match body {
            Body::Plain(said) => match &said.say {
                Say::Picture { jpeg, .. } => jpeg.len(),
                _ => 0,
            },
            Body::Sealed { bytes, .. } => bytes.len(),
        };
        if size < HEAVY {
            return true;
        }
        let sent = self.heavy.entry(from).or_default();
        sent.retain(|at| now < at + 10_000);
        let ok = sent.len() < HEAVY_PER_10_S;
        if ok {
            sent.push_back(now);
        }
        ok
    }

    fn create_room(&mut self, name: &str, mode: RoomMode) -> bool {
        let Some(name) = clean_name(name) else {
            return false;
        };
        if self.state.rooms.len() >= MAX_ROOMS {
            return false;
        }
        let Some(next) = self.next_room.checked_add(1) else {
            return false;
        };
        self.state.rooms.push(Room {
            id: self.next_room,
            name,
            mode,
            members: vec![],
        });
        self.next_room = next;
        true
    }

    /// Puts someone into a room and out of any other.
    fn place(&mut self, peer: PeerId, to: RoomId) {
        for r in &mut self.state.rooms {
            r.members.retain(|m| *m != peer);
            if r.id == to {
                r.members.push(peer);
            }
        }
    }

    fn take_out(&mut self, peer: PeerId) -> bool {
        let before = self.state.peers.len();
        self.state.peers.retain(|p| p.id != peer);
        self.heavy.remove(&peer);
        for r in &mut self.state.rooms {
            r.members.retain(|m| *m != peer);
        }
        self.state.peers.len() != before
    }

    fn forget_stranger(&mut self, id: PeerId) -> bool {
        let before = self.strangers.len();
        self.strangers.retain(|s| s.id != id);
        self.strangers.len() != before
    }

    fn others(&self, from: PeerId, room: RoomId) -> impl Iterator<Item = PeerId> {
        let members = self.state.room(room).map_or(&[][..], |r| &r.members);
        members.iter().copied().filter(move |m| *m != from)
    }

    fn knock_list(&self) -> (PeerId, HostMsg) {
        let list = self.strangers.iter().filter_map(|s| {
            Some(Knock {
                id: s.id,
                name: s.name.clone(),
                symbols: s.symbols?,
            })
        });
        (self.state.host, HostMsg::Knocks(list.collect()))
    }

    fn broadcast(&self) -> Out {
        let to_all = self.state.peers.iter();
        to_all
            .map(|p| (p.id, HostMsg::State(self.state.clone())))
            .collect()
    }
}
