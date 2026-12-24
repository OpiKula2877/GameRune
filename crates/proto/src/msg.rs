//! Messages on the reliable stream between a member and the host.

use iroh_base::Signature;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use unicode_segmentation::UnicodeSegmentation;

use crate::{
    PeerId,
    say::{Badge, MAX_PICTURE, Said},
};

pub const VERSION: u16 = 2;
pub const MAX_MESSAGE: usize = MAX_PICTURE + 16 * 1024;
pub const MAX_NAME: usize = 24;
pub const MAX_TEXT: usize = 2000;

pub type RoomId = u16;
/// Everyone arrives here. It has text but no voice.
pub const LOBBY: RoomId = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoomMode {
    Voice,
    /// Nobody can speak.
    Silent,
    /// Voice and text are sealed with a key only the members have.
    Private,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Room {
    pub id: RoomId,
    /// Empty for the lobby, which the window names in the user's language.
    pub name: String,
    pub mode: RoomMode,
    /// In order of arrival. The first one hands out the key in private rooms.
    pub members: Vec<PeerId>,
}

/// A key exchange key, signed by the device it belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KxCard {
    pub public: [u8; 32],
    pub signature: Signature,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub id: PeerId,
    /// Short number that marks this person's voice packets.
    pub slot: u8,
    pub name: String,
    pub muted: bool,
    pub deafened: bool,
    pub kx: KxCard,
    pub badge: Badge,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub server: String,
    /// The scenery the host chose, as a number from the app's own list.
    pub look: u8,
    pub host: PeerId,
    pub rooms: Vec<Room>,
    pub peers: Vec<Peer>,
}

impl Snapshot {
    pub fn room(&self, id: RoomId) -> Option<&Room> {
        self.rooms.iter().find(|r| r.id == id)
    }

    pub fn room_of(&self, peer: PeerId) -> Option<&Room> {
        self.rooms.iter().find(|r| r.members.contains(&peer))
    }

    pub fn peer(&self, id: PeerId) -> Option<&Peer> {
        self.peers.iter().find(|p| p.id == id)
    }
}

/// Someone at the door, with the symbols both sides must see.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Knock {
    pub id: PeerId,
    pub name: String,
    pub symbols: [u8; 4],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Body {
    Plain(Said),
    Sealed {
        key_id: u32,
        count: u64,
        bytes: Vec<u8>,
    },
}

/// A new key for a private room, wrapped separately for each member.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomKeyMsg {
    pub room: RoomId,
    pub salt: [u8; 32],
    /// Fingerprint of exactly who the key is for.
    pub roster: [u8; 32],
    pub sealed: Vec<(PeerId, Vec<u8>)>,
    pub signature: Signature,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    Declined,
    /// Declined recently, or too many people are knocking.
    TryLater,
    Full,
    /// The two apps are too far apart in version.
    Version,
    Removed,
    HostLeft,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMsg {
    Hello {
        version: u16,
        name: String,
        kx: KxCard,
        commit: [u8; 32],
    },
    Reveal([u8; 32]),
    Join(RoomId),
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
    Text {
        room: RoomId,
        body: Body,
    },
    RoomKey(RoomKeyMsg),
    Admit(PeerId),
    Decline(PeerId),
    Remove(PeerId),
    Badge(Badge),
    Look(u8),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostMsg {
    Challenge([u8; 32]),
    Admitted,
    /// The connection ends after this message.
    Refused(Refusal),
    State(Snapshot),
    /// Only the host's own window receives this.
    Knocks(Vec<Knock>),
    Text {
        room: RoomId,
        from: PeerId,
        at_ms: u64,
        body: Body,
    },
    RoomKey {
        from: PeerId,
        key: RoomKeyMsg,
    },
}

pub fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    postcard::to_allocvec(message).expect("messages always serialize")
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    let (message, rest) = postcard::take_from_bytes(bytes).ok()?;
    rest.is_empty().then_some(message)
}

/// Makes a name safe to show on one line: no control or invisible direction
/// characters, single spaces, at most [`MAX_NAME`] visible characters.
pub fn clean_name(raw: &str) -> Option<String> {
    let visible: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !is_invisible(*c))
        .collect();
    let words: Vec<&str> = visible.split_whitespace().collect();
    let name: String = words
        .join(" ")
        .graphemes(true)
        // A single visible character can hide any number of combining marks.
        .map(|g| {
            if g.len() <= 40 {
                g
            } else {
                &g[..g.chars().next().map_or(0, char::len_utf8)]
            }
        })
        .take(MAX_NAME)
        .collect();
    let name = name.trim_end();
    name.chars()
        .any(|c| c != '\u{200D}' && !('\u{FE00}'..='\u{FE0F}').contains(&c))
        .then(|| name.to_string())
}

/// Zero-width and text-direction characters. The zero-width joiner stays,
/// because emoji need it.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200B}' | '\u{200C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{00AD}' | '\u{061C}' | '\u{180E}')
}
