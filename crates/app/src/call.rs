//! What the window knows about the server it is in.

use std::collections::{HashMap, VecDeque};

use gamerune_net::{Event, Phase};
use gamerune_proto::{PeerId, code::Code, member::MemberEvent, msg::*};

/// Messages kept for each room.
pub const MAX_LINES: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub from: PeerId,
    /// The name at that time, because people leave.
    pub name: String,
    pub at_ms: u64,
    /// `None` if this device has no key for it.
    pub text: Option<String>,
}

/// Something to do outside the call.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    SaveServer {
        host: PeerId,
        name: String,
        relay: Option<gamerune_net::RelayUrl>,
    },
    SaveFriend {
        id: PeerId,
        name: String,
    },
    SaveRooms(Vec<(String, RoomMode)>),
    /// Someone is at the door.
    Attention,
    /// Put this text back where it was written.
    GiveBack(String),
}

pub struct Call {
    pub me: PeerId,
    pub hosting: bool,
    pub phase: Phase,
    pub code: Option<Code>,
    /// Someone else answers for our code.
    pub code_lost: bool,
    pub symbols: Option<[u8; 4]>,
    pub knocks: Vec<Knock>,
    pub state: Option<Snapshot>,
    /// Whether the connection is direct, and its round trip.
    pub link: Option<(bool, u32)>,
    pub privacy_lost: bool,
    /// Shown until the host tells us the real name.
    label: String,
    lines: HashMap<RoomId, VecDeque<Line>>,
    address: Option<(PeerId, Option<gamerune_net::RelayUrl>)>,
    saved_name: Option<String>,
    saved_rooms: Vec<(String, RoomMode)>,
    friends: HashMap<PeerId, String>,
}

impl Call {
    pub fn new(me: PeerId, hosting: bool, label: String) -> Self {
        Self {
            me,
            hosting,
            phase: Phase::Searching,
            code: None,
            code_lost: false,
            symbols: None,
            knocks: vec![],
            state: None,
            link: None,
            privacy_lost: false,
            label,
            lines: HashMap::new(),
            address: None,
            saved_name: None,
            saved_rooms: vec![],
            friends: HashMap::new(),
        }
    }

    pub fn title(&self) -> &str {
        self.state.as_ref().map_or(&self.label, |s| &s.server)
    }

    pub fn room(&self) -> Option<&Room> {
        self.state.as_ref()?.room_of(self.me)
    }

    pub fn has_voice(&self) -> bool {
        self.phase == Phase::Inside && self.room().is_some_and(|r| r.mode != RoomMode::Silent)
    }

    pub fn lines(&self, room: RoomId) -> impl Iterator<Item = &Line> {
        self.lines.get(&room).into_iter().flatten()
    }

    pub fn apply(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Phase(phase) => {
                if phase != Phase::Inside {
                    self.link = None;
                }
                self.phase = phase;
            }
            Event::Code(code) => {
                self.code = Some(code);
                self.code_lost = false;
            }
            Event::CodeLost => self.code_lost = true,
            Event::Address { host, relay } => {
                self.address = Some((host, relay));
                self.saved_name = None;
            }
            Event::Link { direct, rtt_ms } => self.link = Some((direct, rtt_ms)),
            Event::NotSent(text) => return vec![Effect::GiveBack(text)],
            // Goes straight to the speakers.
            Event::Voice(_) => {}
            Event::Member(event) => return self.member(event),
        }
        vec![]
    }

    fn member(&mut self, event: MemberEvent) -> Vec<Effect> {
        match event {
            MemberEvent::Symbols(symbols) => self.symbols = Some(symbols),
            MemberEvent::Admitted => self.symbols = None,
            MemberEvent::PrivacyLost => self.privacy_lost = true,
            MemberEvent::Refused(_) => {}
            MemberEvent::Knocks(list) => {
                let new = list
                    .iter()
                    .any(|k| self.knocks.iter().all(|old| old.id != k.id));
                self.knocks = list;
                if new {
                    return vec![Effect::Attention];
                }
            }
            MemberEvent::Text {
                room,
                from,
                at_ms,
                text,
            } => self.add(room, from, at_ms, Some(text)),
            MemberEvent::Unreadable { room, from } => {
                let now = chrono::Utc::now().timestamp_millis();
                self.add(room, from, now.unsigned_abs(), None);
            }
            MemberEvent::State(state) => return self.update(state),
        }
        vec![]
    }

    fn add(&mut self, room: RoomId, from: PeerId, at_ms: u64, text: Option<String>) {
        let peer = self.state.as_ref().and_then(|s| s.peer(from));
        let name = peer.map_or("?".into(), |p| p.name.clone());
        let lines = self.lines.entry(room).or_default();
        lines.push_back(Line {
            from,
            name,
            at_ms,
            text,
        });
        if lines.len() > MAX_LINES {
            lines.pop_front();
        }
    }

    fn update(&mut self, state: Snapshot) -> Vec<Effect> {
        let mut effects = vec![];
        if self.hosting {
            let rooms = state.rooms.iter().filter(|r| r.id != LOBBY);
            let rooms: Vec<_> = rooms.map(|r| (r.name.clone(), r.mode)).collect();
            if rooms != self.saved_rooms {
                self.saved_rooms.clone_from(&rooms);
                effects.push(Effect::SaveRooms(rooms));
            }
            for p in state.peers.iter().filter(|p| p.id != self.me) {
                if self.friends.insert(p.id, p.name.clone()).as_ref() != Some(&p.name) {
                    effects.push(Effect::SaveFriend {
                        id: p.id,
                        name: p.name.clone(),
                    });
                }
            }
        } else if let Some((host, relay)) = &self.address
            && self.saved_name.as_ref() != Some(&state.server)
        {
            self.saved_name = Some(state.server.clone());
            effects.push(Effect::SaveServer {
                host: *host,
                name: state.server.clone(),
                relay: relay.clone(),
            });
        }
        self.lines.retain(|id, _| state.room(*id).is_some());
        self.state = Some(state);
        effects
    }
}
