#![allow(dead_code)]
//! A whole server in memory: one hub and its members, no network.

use std::collections::{BTreeMap, HashSet, VecDeque};

use gamerune_proto::{PeerId, SecretKey, code::Code, hub::Hub, member::*, msg::*, say::Say};

pub struct World {
    pub hub: Hub,
    pub host: PeerId,
    pub now: u64,
    pub members: BTreeMap<PeerId, Member>,
    pub events: Vec<(PeerId, MemberEvent)>,
    /// Everything the host's program could see.
    pub wire: Vec<ClientMsg>,
}

pub fn device(n: u8) -> SecretKey {
    SecretKey::from_bytes(&[n; 32])
}

pub fn code() -> Code {
    Code::parse("143.54").unwrap()
}

impl World {
    pub fn new() -> Self {
        let host = device(1).public();
        let rooms = [
            ("Squad".to_string(), RoomMode::Voice),
            ("Quiet".to_string(), RoomMode::Silent),
            ("Two".to_string(), RoomMode::Private),
        ];
        let mut hub = Hub::new(host, "Friday squad", &rooms, HashSet::new());
        hub.set_code(Some(code()));
        let mut w = Self {
            hub,
            host,
            now: 1_000_000,
            members: BTreeMap::new(),
            events: vec![],
            wire: vec![],
        };
        w.connect(1);
        w
    }

    pub fn connect(&mut self, n: u8) -> PeerId {
        let mut m = Member::new(device(n), self.host, Some(code()), &format!("p{n}"));
        let id = m.id();
        let hello = m.hello();
        self.members.insert(id, m);
        self.send(id, hello);
        id
    }

    /// Connects and is let in by the host.
    pub fn enter(&mut self, n: u8) -> PeerId {
        let id = self.connect(n);
        self.send(self.host, ClientMsg::Admit(id));
        assert!(
            self.events_of(id).contains(&MemberEvent::Admitted),
            "p{n} was not admitted"
        );
        id
    }

    pub fn send(&mut self, from: PeerId, msg: ClientMsg) {
        self.wire.push(msg.clone());
        let out = self.hub.handle(from, msg, self.now);
        self.deliver(out);
    }

    pub fn drop_peer(&mut self, peer: PeerId) {
        self.members.remove(&peer);
        let out = self.hub.disconnect(peer);
        self.deliver(out);
    }

    /// Delivers in order, as each connection's reliable stream does. Answers
    /// queue up behind everything the host has already sent.
    pub fn deliver(&mut self, out: Vec<(PeerId, HostMsg)>) {
        let mut queue = VecDeque::from(out);
        while let Some((to, msg)) = queue.pop_front() {
            let Some(m) = self.members.get_mut(&to) else {
                continue;
            };
            // Every message must survive the wire format.
            let msg = decode(&encode(&msg)).unwrap();
            for o in m.handle(msg) {
                match o {
                    MemberOut::Send(c) => {
                        self.wire.push(c.clone());
                        queue.extend(self.hub.handle(to, c, self.now));
                    }
                    MemberOut::Event(e) => self.events.push((to, e)),
                }
            }
        }
    }

    pub fn join(&mut self, peer: PeerId, room: RoomId) {
        let msg = self.members.get_mut(&peer).unwrap().join(room);
        self.send(peer, msg);
    }

    pub fn say(&mut self, peer: PeerId, text: &str) {
        let msg = self
            .members
            .get_mut(&peer)
            .unwrap()
            .text(text)
            .expect("can write here");
        self.send(peer, msg);
    }

    /// Returns who heard the frame.
    pub fn speak(&mut self, peer: PeerId, opus: &[u8]) -> Vec<PeerId> {
        let Some(packet) = self.members.get_mut(&peer).unwrap().voice(opus) else {
            return vec![];
        };
        let Some((targets, stamped)) = self.hub.voice(peer, &packet) else {
            return vec![];
        };
        targets
            .into_iter()
            .filter(|t| {
                let heard = self.members.get_mut(t).unwrap().open_voice(&stamped);
                heard.is_some_and(|h| h.from == peer && h.opus == opus)
            })
            .collect()
    }

    pub fn events_of(&self, peer: PeerId) -> Vec<MemberEvent> {
        self.events
            .iter()
            .filter(|(p, _)| *p == peer)
            .map(|(_, e)| e.clone())
            .collect()
    }

    pub fn texts_of(&self, peer: PeerId) -> Vec<String> {
        self.events_of(peer)
            .into_iter()
            .filter_map(|e| match e {
                MemberEvent::Text { said, .. } => match said.say {
                    Say::Text { text, .. } => Some(text),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    pub fn state(&self) -> &Snapshot {
        self.members[&self.host].snapshot().unwrap()
    }

    pub fn members_of(&self, room: RoomId) -> Vec<PeerId> {
        self.state().room(room).unwrap().members.clone()
    }
}
