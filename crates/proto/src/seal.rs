//! Keys and sealing for private rooms.
//!
//! The first member of a room makes a random key for exactly the people who are
//! in it and wraps it for each of them. Whenever the list changes, a new key is
//! made. The host passes the messages on but cannot open them.

use std::collections::HashMap;

use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit,
    aead::{Aead, Payload},
};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::{
    PeerId, SecretKey,
    msg::{KxCard, RoomId, RoomKeyMsg, Snapshot},
    random_bytes,
};

const CARD: &[u8] = b"gamerune 2026 key exchange card v1";

/// Key exchange keys of one session. A new session gets new ones, so an old
/// key message can never be opened again.
pub struct KxKeys {
    secret: StaticSecret,
    pub card: KxCard,
}

impl KxKeys {
    pub fn new(device: &SecretKey) -> Self {
        let secret = StaticSecret::from(random_bytes::<32>());
        let public = PublicKey::from(&secret).to_bytes();
        let signature = device.sign(&card_text(&public));
        Self {
            secret,
            card: KxCard { public, signature },
        }
    }

    /// The key that wraps a room key between us and `other`.
    fn wrap_key(&self, other: &KxCard, maker: &KxCard, salt: &[u8; 32]) -> Option<[u8; 32]> {
        let shared = self.secret.diffie_hellman(&PublicKey::from(other.public));
        if !shared.was_contributory() {
            return None;
        }
        let mut h = blake3::Hasher::new_derive_key("gamerune 2026 room key wrap v1");
        h.update(shared.as_bytes());
        h.update(&maker.public);
        h.update(salt);
        Some(*h.finalize().as_bytes())
    }
}

fn card_text(public: &[u8; 32]) -> Vec<u8> {
    [CARD, public].concat()
}

pub fn card_is_genuine(owner: PeerId, card: &KxCard) -> bool {
    owner
        .verify(&card_text(&card.public), &card.signature)
        .is_ok()
}

/// Fingerprint of a room and everyone in it, including their session keys.
pub fn roster(state: &Snapshot, room: RoomId) -> Option<[u8; 32]> {
    let mut h = blake3::Hasher::new_derive_key("gamerune 2026 room roster v1");
    h.update(&room.to_le_bytes());
    for id in &state.room(room)?.members {
        h.update(id.as_bytes());
        h.update(&state.peer(*id)?.kx.public);
    }
    Some(*h.finalize().as_bytes())
}

fn key_msg_text(m: &RoomKeyMsg) -> Vec<u8> {
    crate::msg::encode(&(
        "gamerune 2026 room key v1",
        m.room,
        m.salt,
        m.roster,
        &m.sealed,
    ))
}

/// Makes a key for everyone in `room` whose card is genuine.
pub fn make_room_key(
    device: &SecretKey,
    kx: &KxKeys,
    state: &Snapshot,
    room: RoomId,
) -> Option<(RoomKey, RoomKeyMsg)> {
    let key = random_bytes::<32>();
    let salt = random_bytes::<32>();
    let sealed = state
        .room(room)?
        .members
        .iter()
        .filter(|id| **id != device.public())
        .filter_map(|id| {
            let card = &state.peer(*id)?.kx;
            if !card_is_genuine(*id, card) {
                return None;
            }
            let wrap = kx.wrap_key(card, &kx.card, &salt)?;
            // The wrapping key is used once: the salt is new every time.
            let bytes = cipher(&wrap).encrypt(&[0; 12].into(), &key[..]).ok()?;
            Some((*id, bytes))
        })
        .collect();
    let mut msg = RoomKeyMsg {
        room,
        salt,
        roster: roster(state, room)?,
        sealed,
        signature: device.sign(&[]),
    };
    msg.signature = device.sign(&key_msg_text(&msg));
    Some((RoomKey::new(key), msg))
}

/// Opens a key message from `maker`. The caller checks the roster.
pub fn open_room_key(
    me: PeerId,
    kx: &KxKeys,
    maker: PeerId,
    maker_card: &KxCard,
    msg: &RoomKeyMsg,
) -> Option<RoomKey> {
    maker.verify(&key_msg_text(msg), &msg.signature).ok()?;
    if !card_is_genuine(maker, maker_card) {
        return None;
    }
    let (_, bytes) = msg.sealed.iter().find(|(id, _)| *id == me)?;
    let wrap = kx.wrap_key(maker_card, maker_card, &msg.salt)?;
    let key = cipher(&wrap).decrypt(&[0; 12].into(), &bytes[..]).ok()?;
    Some(RoomKey::new(key.try_into().ok()?))
}

fn cipher(key: &[u8; 32]) -> ChaCha20Poly1305 {
    ChaCha20Poly1305::new(&(*key).into())
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Voice = 1,
    Text = 2,
}

pub struct RoomKey {
    /// Tells keys apart in packets. Never 0, which means "not sealed".
    pub id: u32,
    key: [u8; 32],
    ciphers: HashMap<PeerId, ChaCha20Poly1305>,
    seen: HashMap<(PeerId, Kind), Window>,
}

impl RoomKey {
    fn new(key: [u8; 32]) -> Self {
        let hash = blake3::derive_key("gamerune 2026 room key id v1", &key);
        let id = u32::from_le_bytes([hash[0], hash[1], hash[2], hash[3]]);
        Self {
            id: id.max(1),
            key,
            ciphers: HashMap::new(),
            seen: HashMap::new(),
        }
    }

    /// Every speaker has their own key, so counters never collide.
    fn cipher_of(&mut self, sender: PeerId) -> &ChaCha20Poly1305 {
        let key = &self.key;
        self.ciphers.entry(sender).or_insert_with(|| {
            let mut h = blake3::Hasher::new_derive_key("gamerune 2026 sender key v1");
            h.update(key);
            h.update(sender.as_bytes());
            cipher(h.finalize().as_bytes())
        })
    }

    /// `count` must never repeat for one kind within a session.
    pub fn seal(
        &mut self,
        me: PeerId,
        kind: Kind,
        room: RoomId,
        count: u64,
        text: &[u8],
    ) -> Vec<u8> {
        let aad = room.to_le_bytes();
        self.cipher_of(me)
            .encrypt(
                &nonce(kind, count).into(),
                Payload {
                    msg: text,
                    aad: &aad,
                },
            )
            .expect("messages are far below the size limit")
    }

    pub fn open(
        &mut self,
        from: PeerId,
        kind: Kind,
        room: RoomId,
        count: u64,
        bytes: &[u8],
    ) -> Option<Vec<u8>> {
        let aad = room.to_le_bytes();
        let text = self
            .cipher_of(from)
            .decrypt(
                &nonce(kind, count).into(),
                Payload {
                    msg: bytes,
                    aad: &aad,
                },
            )
            .ok()?;
        // Only genuine packets may move the window.
        self.seen
            .entry((from, kind))
            .or_default()
            .accept(count)
            .then_some(text)
    }
}

fn nonce(kind: Kind, count: u64) -> [u8; 12] {
    let mut n = [0; 12];
    n[0] = kind as u8;
    n[4..].copy_from_slice(&count.to_le_bytes());
    n
}

/// Remembers the last 64 counters, so nothing is accepted twice.
#[derive(Default)]
struct Window {
    /// Highest counter seen, plus one.
    next: u64,
    bits: u64,
}

impl Window {
    fn accept(&mut self, count: u64) -> bool {
        if count >= self.next {
            let shift = count - self.next + 1;
            self.bits = if shift >= 64 { 0 } else { self.bits << shift };
            self.bits |= 1;
            self.next = count + 1;
            return true;
        }
        let back = self.next - 1 - count;
        if back >= 64 || self.bits & (1 << back) != 0 {
            return false;
        }
        self.bits |= 1 << back;
        true
    }
}
