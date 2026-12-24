//! The app without its window: settings, the current call, sound and keys.

use std::{
    collections::HashSet,
    io,
    path::Path,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

use gamerune_net::{
    Command, End, Event, HostCode, HostOptions, JoinOptions, Net, Phase, Session, Target,
    store::{SavedFriend, SavedServer, Store},
};
use gamerune_proto::{
    PeerId, SecretKey,
    code::Code,
    msg::*,
    random_bytes,
    say::{Badge, Mark, Say},
};

use crate::{
    call::{Call, Effect, What},
    keys::Keys,
    settings::Settings,
    voice::Voice,
};

/// How often the voice meters move.
pub const METER: Duration = Duration::from_millis(50);

/// The parts that tests replace, so they need neither internet nor devices.
pub struct Wiring {
    pub net: Box<dyn Fn(SecretKey) -> io::Result<Net>>,
    /// Use the sound devices and the push-to-talk key.
    pub sound: bool,
    pub target: Box<dyn Fn(Target) -> Target>,
    pub code: Box<dyn Fn(HostCode) -> HostCode>,
}

impl Wiring {
    pub fn real() -> Self {
        Self {
            net: Box::new(Net::online),
            sound: true,
            target: Box::new(|t| t),
            code: Box::new(|c| c),
        }
    }
}

/// What the start screen has to explain.
#[derive(Clone, Debug, PartialEq)]
pub struct Ended {
    pub why: End,
    /// The code that was asked for.
    pub code: Option<Code>,
}

/// Every side is equally likely, so the last incomplete round is thrown again.
pub fn roll(sides: u16, mut random: impl FnMut() -> u16) -> u16 {
    let fair = u16::MAX - u16::MAX % sides;
    loop {
        let n = random();
        if n < fair {
            return n % sides + 1;
        }
    }
}

pub struct Core {
    store: Store,
    pub settings: Settings,
    pub servers: Vec<SavedServer>,
    pub friends: Vec<SavedFriend>,
    pub call: Option<Call>,
    pub ended: Option<Ended>,
    /// The last attempt to write to the disk failed.
    pub not_saved: bool,
    /// Someone new is at the door. The window clears it.
    pub attention: bool,
    /// Something that could not be sent. The window takes it.
    pub give_back: Option<Say>,
    pub voice: Voice,
    keys: Option<Keys>,
    session: Option<Session>,
    wanted_code: Option<Code>,
    wiring: Wiring,
    device: SecretKey,
    net: Option<Net>,
    /// Which call an event belongs to, so an old one cannot end a new one.
    number: u32,
    events: Receiver<(u32, Event)>,
    on_event: Sender<(u32, Event)>,
    /// Asks for a new picture within the given time.
    wake: Arc<dyn Fn(Duration) + Send + Sync>,
}

impl Core {
    pub fn open(
        dir: &Path,
        wiring: Wiring,
        wake: impl Fn(Duration) + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let store = Store::open(dir)?;
        let device = store.device_key()?;
        let settings: Settings = store.load("settings");
        let (on_event, events) = channel();
        let wake: Arc<dyn Fn(Duration) + Send + Sync> = Arc::new(wake);
        let voice = Voice::default();
        let keys = wiring.sound.then(|| {
            let (voice, wake) = (voice.clone(), wake.clone());
            Keys::start(move |down| {
                voice.change(|s| s.key_down = down);
                wake(METER);
            })
        });
        // Opened early, because finding a relay takes a moment. Without a
        // network it is tried again when needed.
        let net = (wiring.net)(device.clone()).ok();
        let core = Self {
            servers: store.load("servers"),
            friends: store.load("friends"),
            store,
            settings,
            call: None,
            ended: None,
            not_saved: false,
            attention: false,
            give_back: None,
            voice,
            keys,
            session: None,
            wanted_code: None,
            wiring,
            device,
            net,
            number: 0,
            events,
            on_event,
            wake,
        };
        core.apply_talk_settings();
        Ok(core)
    }

    pub fn local_addr(&self) -> Option<iroh::EndpointAddr> {
        self.net.as_ref()?.local_addr()
    }

    pub fn host(&mut self, code: HostCode) {
        self.wanted_code = match &code {
            HostCode::Own(code) => Some(code.clone()),
            _ => None,
        };
        let options = HostOptions {
            name: self.settings.name.clone(),
            badge: self.badge(),
            look: self.settings.look,
            server: self.settings.server_name(),
            rooms: self.settings.server_rooms(),
            code: (self.wiring.code)(code),
            trusted: self.friends.iter().map(|f| f.id).collect::<HashSet<_>>(),
        };
        let label = options.server.clone();
        self.start(true, label, |net, on_event| net.host(options, on_event));
    }

    pub fn join_code(&mut self, code: Code) {
        let label = code.to_string();
        self.wanted_code = Some(code.clone());
        self.join(Target::Code(code), label);
    }

    pub fn join_saved(&mut self, host: PeerId) {
        let Some(server) = self.servers.iter().find(|s| s.host == host).cloned() else {
            return;
        };
        self.wanted_code = None;
        let relay = server.relay;
        self.join(Target::Saved { host, relay }, server.name);
    }

    fn join(&mut self, target: Target, label: String) {
        let options = JoinOptions {
            name: self.settings.name.clone(),
            badge: self.badge(),
            target: (self.wiring.target)(target),
        };
        self.start(false, label, |net, on_event| net.join(options, on_event));
    }

    fn start(
        &mut self,
        hosting: bool,
        label: String,
        go: impl FnOnce(&Net, Box<dyn Fn(Event) + Send + Sync>) -> Session,
    ) {
        self.leave();
        self.ended = None;
        if self.net.is_none() {
            self.net = (self.wiring.net)(self.device.clone()).ok();
        }
        let Some(net) = &self.net else {
            self.ended = Some(Ended {
                why: End::Offline,
                code: None,
            });
            return;
        };
        let number = self.number;
        let (voice, wake) = (self.voice.clone(), self.wake.clone());
        let events = std::sync::Mutex::new(self.on_event.clone());
        let session = go(
            net,
            Box::new(move |event| {
                if let Event::Voice(heard) = event {
                    voice.hear(heard);
                    wake(METER);
                    return;
                }
                let events = events.lock().unwrap_or_else(|e| e.into_inner());
                let _ = events.send((number, event));
                wake(Duration::ZERO);
            }),
        );
        self.call = Some(Call::new(net.id(), hosting, label));
        self.voice.set_session(Some(session.clone()));
        self.session = Some(session);
    }

    pub fn leave(&mut self) {
        self.send(Command::Leave);
        self.forget_call();
    }

    fn forget_call(&mut self) {
        // Anything still on its way belongs to the old call.
        self.number += 1;
        self.session = None;
        self.call = None;
        self.attention = false;
        self.voice.set_session(None);
        self.voice.change(|s| s.room_has_voice = false);
        self.voice.switch_off();
    }

    /// Leaves properly before the program ends, so nobody waits for us.
    pub fn shut_down(&mut self) {
        if self.session.is_none() {
            return;
        }
        self.send(Command::Leave);
        let end = Instant::now() + Duration::from_secs(4);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.events.recv_timeout(left) {
                Ok((n, Event::Phase(Phase::Ended(_)))) if n == self.number => break,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        self.forget_call();
    }

    pub fn send(&self, command: Command) {
        if let Some(s) = &self.session {
            s.send(command);
        }
    }

    /// Takes in everything that happened since the last time.
    pub fn pump(&mut self) {
        while let Ok((number, event)) = self.events.try_recv() {
            if number != self.number {
                continue;
            }
            if let Event::Phase(Phase::Ended(end)) = event {
                self.ended = Some(Ended {
                    why: end,
                    code: self.wanted_code.clone(),
                });
                self.forget_call();
                continue;
            }
            let entered = event == Event::Phase(Phase::Inside);
            let Some(call) = &mut self.call else { continue };
            let room = call.room().map(|r| r.id);
            let effects = call.apply(event);
            let moved = call.room().map(|r| r.id) != room;
            let has_voice = call.has_voice();
            if moved {
                self.voice.with(gamerune_audio::engine::Engine::clear);
            }
            self.voice.change(|s| s.room_has_voice = has_voice);
            if entered {
                self.entered();
            }
            effects.into_iter().for_each(|e| self.carry_out(e));
        }
    }

    fn entered(&mut self) {
        self.sound_on();
        let s = self.voice.state();
        if s.muted || s.deafened {
            self.send_status();
        }
    }

    /// Opens the sound devices, also for the test in the settings.
    pub fn sound_on(&self) {
        if !self.wiring.sound {
            return;
        }
        let wake = self.wake.clone();
        let (devices, denoise) = (self.settings.devices(), self.settings.denoise);
        self.voice.switch_on(devices, denoise, move || wake(METER));
        self.voice.with(|engine| {
            for (who, volume) in &self.settings.volumes {
                engine.set_volume(*who.as_bytes(), *volume);
            }
        });
    }

    fn carry_out(&mut self, effect: Effect) {
        match effect {
            Effect::SaveServer {
                host,
                name,
                relay,
                look,
            } => {
                self.servers.retain(|s| s.host != host);
                let last_seen_ms = chrono::Utc::now().timestamp_millis().unsigned_abs();
                let server = SavedServer {
                    host,
                    name,
                    relay,
                    last_seen_ms,
                    look,
                };
                self.servers.insert(0, server);
                self.saved(self.store.save("servers", &self.servers));
            }
            Effect::SaveFriend { id, name } => self.remember_friend(id, name),
            Effect::SaveRooms(rooms) => {
                self.settings.rooms = rooms;
                self.save_settings();
            }
            Effect::Attention => self.attention = true,
            Effect::GiveBack(say) => self.give_back = Some(say),
        }
    }

    pub fn remember_friend(&mut self, id: PeerId, name: String) {
        match self.friends.iter_mut().find(|f| f.id == id) {
            Some(f) if f.name == name => return,
            Some(f) => f.name = name,
            None => self.friends.push(SavedFriend { id, name }),
        }
        self.saved(self.store.save("friends", &self.friends));
    }

    /// They have to knock again next time. Someone inside is also sent away.
    pub fn forget_friend(&mut self, id: PeerId) {
        self.friends.retain(|f| f.id != id);
        self.saved(self.store.save("friends", &self.friends));
        if self.call.as_ref().is_some_and(|c| c.hosting) {
            self.send(Command::Remove(id));
        }
    }

    pub fn forget_server(&mut self, host: PeerId) {
        self.servers.retain(|s| s.host != host);
        self.saved(self.store.save("servers", &self.servers));
    }

    pub fn save_settings(&mut self) {
        self.apply_talk_settings();
        self.saved(self.store.save("settings", &self.settings));
    }

    /// A failure is worth a word to the user, but not worth ending a call.
    fn saved(&mut self, result: io::Result<()>) {
        self.not_saved = result.is_err();
    }

    fn apply_talk_settings(&self) {
        let (mode, key) = (self.settings.mode, self.settings.key);
        self.voice.change(|s| {
            s.mode = mode;
            s.key_types = key.types();
        });
        if let Some(keys) = &self.keys {
            keys.watch(Some(key));
        }
    }

    pub fn keys(&self) -> Option<&Keys> {
        self.keys.as_ref()
    }

    pub fn toggle_mute(&mut self) {
        self.voice.change(|s| {
            // Unmuting while deafened means wanting to talk again.
            let on = s.muted || s.deafened;
            (s.muted, s.deafened) = (!on, false);
        });
        self.send_status();
    }

    pub fn toggle_deafen(&mut self) {
        self.voice.change(|s| s.deafened = !s.deafened);
        self.send_status();
    }

    fn send_status(&self) {
        let s = self.voice.state();
        self.send(Command::Status {
            muted: s.muted,
            deafened: s.deafened,
        });
    }

    pub fn admit(&mut self, id: PeerId) {
        self.send(Command::Admit(id));
    }

    pub fn go(&mut self, room: RoomId) {
        if let Some(call) = &mut self.call {
            call.privacy_lost = false;
        }
        self.send(Command::Join(room));
    }

    pub fn say(&self, say: Say) {
        self.send(Command::Say(say));
    }

    /// Sides are at least 2.
    pub fn roll(&self, sides: u16) {
        let value = roll(sides, || u16::from_le_bytes(random_bytes()));
        self.say(Say::Roll { sides, value });
    }

    /// Gives a reaction, or takes it back.
    pub fn react(&self, room: RoomId, to: Mark, face: u8) {
        let Some(call) = &self.call else { return };
        let Some(line) = call.line(room, to) else {
            return;
        };
        let mine = |(f, who): &(u8, Vec<PeerId>)| *f == face && who.contains(&call.me);
        let on = !line.faces.iter().any(mine);
        self.say(Say::React { to, face, on });
    }

    /// Votes, or takes the vote back when it is the same again.
    pub fn vote(&self, room: RoomId, to: Mark, option: u8) {
        let Some(call) = &self.call else { return };
        if let Some(What::Poll { votes, .. }) = call.line(room, to).map(|l| &l.what) {
            let option = (votes.get(&call.me) != Some(&option)).then_some(option);
            self.say(Say::Vote { to, option });
        }
    }

    pub fn badge(&self) -> Badge {
        let own = || Badge::of(self.device.public());
        self.settings.badge.unwrap_or_else(own)
    }

    pub fn wear(&mut self, badge: Badge) {
        self.settings.badge = Some(badge);
        self.save_settings();
        self.send(Command::Badge(badge));
    }

    /// The scenery of the server we are in, or of our own.
    pub fn look(&self) -> u8 {
        let state = self.call.as_ref().and_then(|c| c.state.as_ref());
        state.map_or(self.settings.look, |s| s.look)
    }

    pub fn set_look(&mut self, look: u8) {
        self.settings.look = look;
        self.save_settings();
        if self.call.as_ref().is_some_and(|c| c.hosting) {
            self.send(Command::Look(look));
        }
    }

    /// Finds a room by its name or how the name starts, in any letter case.
    pub fn room_named(&self, name: &str) -> Option<RoomId> {
        let state = self.call.as_ref()?.state.as_ref()?;
        let lobby = self.settings.lang.text().lobby;
        let wanted = name.trim().to_lowercase();
        let names = || {
            state.rooms.iter().map(|r| {
                let name = if r.id == LOBBY { lobby } else { &r.name };
                (r.id, name.to_lowercase())
            })
        };
        names()
            .find(|(_, n)| *n == wanted)
            .or_else(|| names().find(|(_, n)| n.starts_with(&wanted)))
            .map(|(id, _)| id)
    }

    pub fn set_volume(&mut self, who: PeerId, volume: f32) {
        self.voice.with(|e| e.set_volume(*who.as_bytes(), volume));
        if (volume - 1.0).abs() < 0.01 {
            self.settings.volumes.remove(&who);
        } else {
            self.settings.volumes.insert(who, volume);
        }
    }

    pub fn volume(&self, who: PeerId) -> f32 {
        self.settings.volumes.get(&who).copied().unwrap_or(1.0)
    }
}
