//! Invite codes (`143.54`) and the field they are typed into.

use std::{collections::HashSet, fmt, sync::Arc};

use crate::word_table::{FINALS, STEPS};

const DIGITS: usize = 5;

/// A complete invite code: five digits, or one of the hidden words.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Code(String);

impl Code {
    /// Reads `XXX.XX`. Hidden words are only ever typed, never parsed.
    pub fn parse(text: &str) -> Option<Self> {
        let (a, b) = text.split_once('.')?;
        let digits = |s: &str, n| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
        (digits(a, 3) && digits(b, 2)).then(|| Self(format!("{a}{b}")))
    }

    pub fn random(next: &mut impl FnMut() -> u32) -> Self {
        Self(format!("{:05}", next() % 100_000))
    }

    /// Secret key of the endpoint that answers for this code. Anyone who knows
    /// the code can derive it, so whatever it answers must not be trusted.
    pub fn seed(&self) -> [u8; 32] {
        blake3::derive_key("gamerune 2026 code lookup v1", self.0.as_bytes())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.starts_with(|c: char| c.is_ascii_digit()) {
            write!(f, "{}.{}", &self.0[..3], &self.0[3..])
        } else {
            f.write_str(&self.0)
        }
    }
}

/// Keeps codes out of logs.
impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Code(..)")
    }
}

/// The hidden words, stored as hashes of every prefix. This keeps them out of
/// sight in the source and the binary. It does not stop someone who runs the
/// check themselves, because each step has few possible letters.
#[derive(Clone)]
pub struct WordTable {
    steps: Arc<HashSet<[u8; 16]>>,
    finals: Arc<HashSet<[u8; 16]>>,
}

impl WordTable {
    pub fn built_in() -> Self {
        Self {
            steps: Arc::new(STEPS.iter().copied().collect()),
            finals: Arc::new(FINALS.iter().copied().collect()),
        }
    }

    pub fn from_words(words: &[&str]) -> Self {
        let prefixes = words.iter().flat_map(|w| {
            w.char_indices()
                .map(|(i, c)| Self::step(&w[..i + c.len_utf8()]))
        });
        Self {
            steps: Arc::new(prefixes.collect()),
            finals: Arc::new(words.iter().map(|w| Self::last(w)).collect()),
        }
    }

    /// The table as sorted lists, for `examples/hash_words.rs`.
    pub fn hashes(&self) -> [Vec<[u8; 16]>; 2] {
        [&self.steps, &self.finals].map(|set| {
            let mut list: Vec<_> = set.iter().copied().collect();
            list.sort();
            list
        })
    }

    fn step(prefix: &str) -> [u8; 16] {
        Self::hash("gamerune 2026 entry step v1", prefix)
    }

    fn last(text: &str) -> [u8; 16] {
        Self::hash("gamerune 2026 entry end v1", text)
    }

    fn hash(context: &str, text: &str) -> [u8; 16] {
        let full = blake3::derive_key(context, text.as_bytes());
        std::array::from_fn(|i| full[i])
    }
}

/// What has been typed so far. Every key goes through [`CodeEntry::press`],
/// which refuses anything that cannot lead to a valid code.
#[derive(Clone)]
pub struct CodeEntry {
    words: WordTable,
    text: String,
}

impl CodeEntry {
    pub fn new(words: WordTable) -> Self {
        Self {
            words,
            text: String::new(),
        }
    }

    pub fn press(&mut self, key: char) -> bool {
        let ok = if key.is_ascii_digit() && !self.merged() {
            self.text.len() < DIGITS
        } else if self.text.is_empty() || self.merged() {
            let next = format!("{}{key}", self.text);
            (self.merged() || key.is_ascii_uppercase())
                && self.words.steps.contains(&WordTable::step(&next))
        } else {
            false
        };
        if ok {
            self.text.push(key);
        }
        ok
    }

    pub fn backspace(&mut self) {
        self.text.pop();
    }

    pub fn clear(&mut self) {
        self.text.clear();
    }

    /// Replaces the content if `text` is exactly one `XXX.XX` code.
    pub fn paste(&mut self, text: &str) -> bool {
        let code = Code::parse(text.trim());
        if let Some(Code(digits)) = &code {
            self.text.clone_from(digits);
        }
        code.is_some()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// True while a hidden word is being typed: the dot is gone and the two
    /// boxes are one.
    pub fn merged(&self) -> bool {
        self.text.starts_with(|c: char| !c.is_ascii_digit())
    }

    pub fn code(&self) -> Option<Code> {
        let done = if self.merged() {
            self.words.finals.contains(&WordTable::last(&self.text))
        } else {
            self.text.len() == DIGITS
        };
        done.then(|| Code(self.text.clone()))
    }
}
