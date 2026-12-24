//! What the window knows about the server it is in.

use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use gamerune_net::{Event, Phase};
use gamerune_proto::{
    PeerId,
    code::Code,
    member::MemberEvent,
    msg::*,
    say::{Badge, Mark, Said, Say},
};

/// Messages kept for each room.
pub const MAX_LINES: usize = 500;
/// Bytes of pictures kept for the whole call. The oldest go first.
pub const MAX_PICTURES: usize = 48 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub n: u64,
    pub from: PeerId,
    /// The name and badge at that time, because people leave.
    pub name: String,
    pub badge: Badge,
    pub at_ms: u64,
    pub what: What,
    /// Reactions in the order they first came, and who gave them.
    pub faces: Vec<(u8, Vec<PeerId>)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Text {
        text: String,
        reply: Option<Quote>,
        covered: bool,
    },
    Picture {
        jpeg: Arc<[u8]>,
        width: u16,
        height: u16,
    },
    Poll {
        question: String,
        options: Vec<String>,
        votes: HashMap<PeerId, u8>,
    },
    Roll {
        sides: u16,
        value: u16,
    },
    /// This device has no key for it.
    Unreadable,
}

/// The message that a reply answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    pub name: String,
    pub badge: Badge,
    pub gist: Gist,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gist {
    Words(String),
    Picture,
    Covered,
}

impl Line {
    pub fn mark(&self) -> Mark {
        Mark {
            from: self.from,
            n: self.n,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match &self.what {
            What::Text { text, .. } => Some(text),
            _ => None,
        }
    }

    pub fn quote(&self) -> Quote {
        let gist = match &self.what {
            What::Text { covered: true, .. } => Gist::Covered,
            What::Text { text, .. } => Gist::Words(text.clone()),
            What::Picture { .. } => Gist::Picture,
            What::Poll { question, .. } => Gist::Words(question.clone()),
            What::Roll { sides, value } => Gist::Words(format!("{value} / {sides}")),
            What::Unreadable => Gist::Words("?".into()),
        };
        Quote {
            name: self.name.clone(),
            badge: self.badge,
            gist,
        }
    }

    fn weight(&self) -> usize {
        match &self.what {
            What::Picture { jpeg, .. } => jpeg.len(),
            _ => 0,
        }
    }
}

/// Something to do outside the call.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    SaveServer {
        host: PeerId,
        name: String,
        relay: Option<gamerune_net::RelayUrl>,
        look: u8,
    },
    SaveFriend {
        id: PeerId,
        name: String,
    },
    SaveRooms(Vec<(String, RoomMode)>),
    /// Someone is at the door.
    Attention,
    /// Put this back where it was written.
    GiveBack(Say),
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
    saved_name: Option<(String, u8)>,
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
            Event::NotSent(say) => return vec![Effect::GiveBack(say)],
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
                said,
            } => self.said(room, from, at_ms, said),
            MemberEvent::Unreadable { room, from } => {
                let now = chrono::Utc::now().timestamp_millis();
                self.add(room, from, 0, now.unsigned_abs(), What::Unreadable);
            }
            MemberEvent::State(state) => return self.update(state),
        }
        vec![]
    }

    pub fn line(&self, room: RoomId, mark: Mark) -> Option<&Line> {
        self.lines(room).find(|l| l.mark() == mark)
    }

    fn line_mut(&mut self, room: RoomId, mark: Mark) -> Option<&mut Line> {
        let lines = self.lines.get_mut(&room)?;
        lines.iter_mut().find(|l| l.mark() == mark)
    }

    fn said(&mut self, room: RoomId, from: PeerId, at_ms: u64, said: Said) {
        let what = match said.say {
            Say::React { to, face, on } => return self.react(room, from, to, face, on),
            Say::Vote { to, option } => return self.vote(room, from, to, option),
            Say::Unsay(n) => {
                if let Some(lines) = self.lines.get_mut(&room) {
                    lines.retain(|l| l.mark() != Mark { from, n });
                }
                return;
            }
            Say::Text {
                text,
                reply,
                covered,
            } => What::Text {
                text,
                reply: reply.and_then(|m| Some(self.line(room, m)?.quote())),
                covered,
            },
            Say::Picture {
                jpeg,
                width,
                height,
            } => What::Picture {
                jpeg: jpeg.into(),
                width,
                height,
            },
            Say::Poll { question, options } => What::Poll {
                question,
                options,
                votes: HashMap::new(),
            },
            Say::Roll { sides, value } => What::Roll { sides, value },
        };
        // Two messages with one mark would share their reactions.
        if self.line(room, Mark { from, n: said.n }).is_none() {
            self.add(room, from, said.n, at_ms, what);
        }
    }

    fn react(&mut self, room: RoomId, from: PeerId, to: Mark, face: u8, on: bool) {
        let Some(line) = self.line_mut(room, to) else {
            return;
        };
        let found = line.faces.iter().position(|(f, _)| *f == face);
        match found {
            Some(at) => {
                let who = &mut line.faces[at].1;
                who.retain(|p| *p != from);
                if on {
                    who.push(from);
                } else if who.is_empty() {
                    line.faces.remove(at);
                }
            }
            None if on => line.faces.push((face, vec![from])),
            None => {}
        }
    }

    fn vote(&mut self, room: RoomId, from: PeerId, to: Mark, option: Option<u8>) {
        let Some(line) = self.line_mut(room, to) else {
            return;
        };
        if let What::Poll { options, votes, .. } = &mut line.what {
            match option {
                Some(o) if usize::from(o) < options.len() => {
                    votes.insert(from, o);
                }
                Some(_) => {}
                None => {
                    votes.remove(&from);
                }
            }
        }
    }

    fn add(&mut self, room: RoomId, from: PeerId, n: u64, at_ms: u64, what: What) {
        let peer = self.state.as_ref().and_then(|s| s.peer(from));
        let lines = self.lines.entry(room).or_default();
        lines.push_back(Line {
            n,
            from,
            name: peer.map_or("?".into(), |p| p.name.clone()),
            badge: peer.map_or(Badge::of(from), |p| p.badge),
            at_ms,
            what,
            faces: vec![],
        });
        if lines.len() > MAX_LINES {
            lines.pop_front();
        }
        self.drop_old_pictures();
    }

    fn drop_old_pictures(&mut self) {
        loop {
            let all = self.lines.values().flatten();
            if all.map(Line::weight).sum::<usize>() <= MAX_PICTURES {
                return;
            }
            let pictures = self
                .lines
                .iter()
                .flat_map(|(room, lines)| lines.iter().map(move |l| (*room, l)));
            let oldest = pictures
                .filter(|(_, l)| l.weight() > 0)
                .min_by_key(|(_, l)| l.at_ms)
                .map(|(room, l)| (room, l.mark()));
            let Some((room, mark)) = oldest else { return };
            if let Some(lines) = self.lines.get_mut(&room) {
                lines.retain(|l| l.mark() != mark);
            }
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
            && self.saved_name != Some((state.server.clone(), state.look))
        {
            self.saved_name = Some((state.server.clone(), state.look));
            effects.push(Effect::SaveServer {
                host: *host,
                name: state.server.clone(),
                relay: relay.clone(),
                look: state.look,
            });
        }
        self.lines.retain(|id, _| state.room(*id).is_some());
        self.state = Some(state);
        effects
    }
}
