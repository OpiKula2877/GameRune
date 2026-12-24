//! What people send to a room.

use serde::{Deserialize, Serialize};

use crate::{PeerId, msg::MAX_TEXT};

/// Bytes of one picture.
pub const MAX_PICTURE: usize = 400 * 1024;
pub const MAX_SIDE: u16 = 1600;
pub const MAX_OPTIONS: usize = 6;
pub const MAX_OPTION: usize = 80;
/// How many reactions there are to choose from.
pub const FACES: u8 = 8;

/// Points at a message. The host vouches for the sender, so nobody can take
/// over a mark that belongs to someone else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mark {
    pub from: PeerId,
    pub n: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Say {
    Text {
        text: String,
        reply: Option<Mark>,
        /// Covered until the reader uncovers it.
        covered: bool,
    },
    /// A JPEG.
    Picture {
        jpeg: Vec<u8>,
        width: u16,
        height: u16,
    },
    Poll {
        question: String,
        options: Vec<String>,
    },
    Roll {
        sides: u16,
        value: u16,
    },
    React {
        to: Mark,
        face: u8,
        on: bool,
    },
    /// `None` takes the vote back.
    Vote {
        to: Mark,
        option: Option<u8>,
    },
    /// Takes back a message of one's own.
    Unsay(u64),
}

impl Say {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text {
            text: text.into(),
            reply: None,
            covered: false,
        }
    }

    /// Checked by the host and again by every reader, because the host cannot
    /// look into private rooms.
    pub fn is_fine(&self) -> bool {
        let written =
            |text: &str, most: usize| !text.trim().is_empty() && text.chars().count() <= most;
        match self {
            Self::Text { text, .. } => written(text, MAX_TEXT),
            Self::Picture {
                jpeg,
                width,
                height,
            } => {
                let side = 1..=MAX_SIDE;
                !jpeg.is_empty()
                    && jpeg.len() <= MAX_PICTURE
                    && side.contains(width)
                    && side.contains(height)
            }
            Self::Poll { question, options } => {
                written(question, 200)
                    && (2..=MAX_OPTIONS).contains(&options.len())
                    && options.iter().all(|o| written(o, MAX_OPTION))
            }
            Self::Roll { sides, value } => *sides >= 2 && (1..=*sides).contains(value),
            Self::React { face, .. } => *face < FACES,
            Self::Vote { option, .. } => option.is_none_or(|o| usize::from(o) < MAX_OPTIONS),
            Self::Unsay(_) => true,
        }
    }
}

/// A message with the number its sender gave it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub n: u64,
    pub say: Say,
}

/// How someone looks to others: a carved sign and its colour. The app maps the
/// numbers to its own list, so any number is allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Badge {
    pub sign: u8,
    pub color: u8,
}

impl Badge {
    /// For people who have not chosen one.
    pub fn of(id: PeerId) -> Self {
        let bytes = id.as_bytes();
        Self {
            sign: bytes[0],
            color: bytes[1],
        }
    }
}
