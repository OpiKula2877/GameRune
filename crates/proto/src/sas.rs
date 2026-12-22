//! The four symbols two people compare when their devices meet first.
//!
//! The guest commits to a random number, the host answers with its own, and
//! only then does the guest reveal the first one. Someone sitting between them
//! must therefore choose blindly, and has one chance in 16 million that both
//! screens show the same symbols.

use crate::PeerId;

/// How many different symbols there are.
pub const SYMBOLS: usize = 64;

pub fn commit(nonce: &[u8; 32]) -> [u8; 32] {
    blake3::derive_key("gamerune 2026 symbols commit v1", nonce)
}

pub struct SasInput<'a> {
    pub code: &'a str,
    pub host: PeerId,
    pub guest: PeerId,
    pub host_nonce: [u8; 32],
    pub guest_nonce: [u8; 32],
}

pub fn symbols(input: &SasInput) -> [u8; 4] {
    let mut h = blake3::Hasher::new_derive_key("gamerune 2026 symbols v1");
    h.update(input.host.as_bytes());
    h.update(input.guest.as_bytes());
    h.update(&input.host_nonce);
    h.update(&input.guest_nonce);
    // Last, because it is the only part without a fixed length.
    h.update(input.code.as_bytes());
    let hash = h.finalize();
    std::array::from_fn(|i| hash.as_bytes()[i] % SYMBOLS as u8)
}
