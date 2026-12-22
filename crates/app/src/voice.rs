//! Joins the sound devices, the push-to-talk key and the current session.

use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use gamerune_audio::{
    capture::Talk,
    engine::{Choice, Engine, Who},
};
use gamerune_net::{Command, Session};
use gamerune_proto::member::Heard;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TalkMode {
    /// While the key is held.
    #[default]
    Hold,
    /// Whenever speech is heard.
    Voice,
}

/// Everything that decides whether the microphone is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TalkState {
    pub mode: TalkMode,
    pub key_down: bool,
    /// Whether the key also writes a character.
    pub key_types: bool,
    /// A text field of ours has the focus.
    pub typing: bool,
    pub muted: bool,
    pub deafened: bool,
    pub room_has_voice: bool,
}

impl Default for TalkState {
    fn default() -> Self {
        Self {
            mode: TalkMode::Hold,
            key_down: false,
            key_types: true,
            typing: false,
            muted: false,
            deafened: false,
            room_has_voice: false,
        }
    }
}

impl TalkState {
    pub fn talk(self) -> Talk {
        let writing = self.typing && self.key_types;
        if self.muted || self.deafened || !self.room_has_voice {
            Talk::Muted
        } else if self.mode == TalkMode::Voice {
            Talk::Voice
        } else if self.key_down && !writing {
            Talk::Open
        } else {
            Talk::Released
        }
    }
}

#[derive(Default)]
struct Inner {
    engine: Option<Engine>,
    session: Option<Session>,
    state: TalkState,
    /// When the last packet of ours went out.
    spoke: Option<Instant>,
}

/// Shared by the window, the network and the key listener.
#[derive(Clone, Default)]
pub struct Voice(Arc<Mutex<Inner>>);

impl Voice {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn state(&self) -> TalkState {
        self.lock().state
    }

    pub fn change(&self, f: impl FnOnce(&mut TalkState)) {
        let mut inner = self.lock();
        let before = inner.state;
        f(&mut inner.state);
        if inner.state != before
            && let Some(e) = &inner.engine
        {
            e.set_talk(inner.state.talk());
            e.set_deafened(inner.state.deafened);
        }
    }

    pub fn set_session(&self, session: Option<Session>) {
        self.lock().session = session;
    }

    pub fn is_on(&self) -> bool {
        self.lock().engine.is_some()
    }

    /// Opens the sound devices. `spoken` is called after every packet sent.
    pub fn switch_on(&self, choice: Choice, denoise: bool, spoken: impl Fn() + Send + 'static) {
        if self.is_on() {
            return;
        }
        let shared = Arc::downgrade(&self.0);
        let engine = Engine::start(choice, move |opus| {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let mut inner = shared.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(s) = &inner.session {
                s.send(Command::Voice(opus));
                inner.spoke = Some(Instant::now());
                drop(inner);
                spoken();
            }
        });
        engine.set_denoise(denoise);
        let mut inner = self.lock();
        engine.set_talk(inner.state.talk());
        engine.set_deafened(inner.state.deafened);
        inner.engine = Some(engine);
    }

    pub fn switch_off(&self) {
        // Closing waits for the sound thread, which may need the lock.
        let engine = self.lock().engine.take();
        drop(engine);
    }

    pub fn hear(&self, heard: Heard) {
        if let Some(e) = &self.lock().engine {
            e.push(*heard.from.as_bytes(), heard.seq, heard.opus);
        }
    }

    /// Runs `f` if the sound devices are open.
    pub fn with<R>(&self, f: impl FnOnce(&Engine) -> R) -> Option<R> {
        self.lock().engine.as_ref().map(f)
    }

    /// How loud we are for the others. Zero while the microphone is closed.
    pub fn my_level(&self) -> f32 {
        let inner = self.lock();
        let heard = inner
            .spoke
            .is_some_and(|at| at.elapsed() < Duration::from_millis(150));
        match &inner.engine {
            Some(e) if heard => e.my_level(),
            _ => 0.0,
        }
    }

    pub fn levels(&self) -> Vec<(Who, f32)> {
        self.with(Engine::levels).unwrap_or_default()
    }
}
