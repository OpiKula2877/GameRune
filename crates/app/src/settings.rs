//! What the user has chosen.

use std::collections::HashMap;

use gamerune_audio::engine::Choice;
use gamerune_proto::{PeerId, msg::RoomMode, say::Badge};
use serde::{Deserialize, Serialize};

use crate::{keys::Key, text::Lang, voice::TalkMode};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Empty until the first start asks for it.
    pub name: String,
    /// `None` until one is chosen. Then it follows from the device key.
    pub badge: Option<Badge>,
    pub lang: Lang,
    /// Sound devices. `None` follows the Windows default.
    pub input: Option<String>,
    pub output: Option<String>,
    pub mode: TalkMode,
    pub key: Key,
    pub denoise: bool,
    /// How loud each person plays, where it is not 1.
    pub volumes: HashMap<PeerId, f32>,
    /// Our own server. An empty name and no rooms mean the defaults.
    pub server: String,
    /// Its scenery.
    pub look: u8,
    pub rooms: Vec<(String, RoomMode)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: String::new(),
            badge: None,
            lang: Lang::En,
            input: None,
            output: None,
            mode: TalkMode::Hold,
            key: Key::Board(u16::from(b'V')),
            denoise: true,
            volumes: HashMap::new(),
            server: String::new(),
            look: 0,
            rooms: vec![],
        }
    }
}

impl Settings {
    pub fn devices(&self) -> Choice {
        Choice {
            input: self.input.clone(),
            output: self.output.clone(),
        }
    }

    pub fn server_name(&self) -> String {
        if self.server.trim().is_empty() {
            (self.lang.text().default_server)(&self.name)
        } else {
            self.server.clone()
        }
    }

    pub fn server_rooms(&self) -> Vec<(String, RoomMode)> {
        if !self.rooms.is_empty() {
            return self.rooms.clone();
        }
        let t = self.lang.text();
        vec![
            (t.first_room.into(), RoomMode::Voice),
            (t.quiet_room.into(), RoomMode::Silent),
            (t.private_room.into(), RoomMode::Private),
        ]
    }
}
