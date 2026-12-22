//! Voice packets, sent as unreliable datagrams.

use crate::msg::RoomId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoicePacket {
    /// Who speaks. The host fills this in, so nobody can speak as someone else.
    pub slot: u8,
    pub room: RoomId,
    pub seq: u32,
    /// 0 for rooms that are not private.
    pub key_id: u32,
    pub payload: Vec<u8>,
}

impl VoicePacket {
    pub const HEADER: usize = 11;

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(Self::HEADER + self.payload.len());
        out.push(self.slot);
        out.extend(self.room.to_le_bytes());
        out.extend(self.seq.to_le_bytes());
        out.extend(self.key_id.to_le_bytes());
        out.extend(&self.payload);
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let (head, payload) = bytes.split_first_chunk::<{ Self::HEADER }>()?;
        Some(Self {
            slot: head[0],
            room: u16::from_le_bytes([head[1], head[2]]),
            seq: u32::from_le_bytes([head[3], head[4], head[5], head[6]]),
            key_id: u32::from_le_bytes([head[7], head[8], head[9], head[10]]),
            payload: payload.to_vec(),
        })
    }
}
