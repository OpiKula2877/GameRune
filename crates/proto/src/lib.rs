//! GameRune's rules, without any network, audio or window code.

pub mod code;
pub mod hub;
pub mod member;
pub mod msg;
pub mod sas;
pub mod say;
pub mod seal;
pub mod voice;
mod word_table;

/// A device, identified by its public key. iroh proves it on every connection.
pub type PeerId = iroh_base::PublicKey;
pub use iroh_base::SecretKey;

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the operating system provides random numbers");
    bytes
}
