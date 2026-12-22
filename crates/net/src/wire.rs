//! Messages on a stream, and the reasons for closing a connection.

use std::{sync::Arc, time::Duration};

use gamerune_proto::msg::{MAX_MESSAGE, decode, encode};
use iroh::endpoint::{ConnectionError, QuicTransportConfig, RecvStream, SendStream, VarInt};
use serde::{Serialize, de::DeserializeOwned};

pub const ALPN: &[u8] = b"gamerune/1";

pub type OnEvent = Arc<dyn Fn(crate::Event) + Send + Sync>;

/// Why a connection was closed on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Bye {
    Left = 0,
    Refused = 1,
    /// The same device connected again.
    Replaced = 2,
    BadMessage = 3,
    TooSlow = 4,
}

impl Bye {
    pub fn code(self) -> VarInt {
        VarInt::from_u32(self as u32)
    }

    pub fn is_reason_of(self, e: &ConnectionError) -> bool {
        matches!(e, ConnectionError::ApplicationClosed(c) if c.error_code == self.code())
    }
}

/// Notices a dead connection within 15 seconds.
pub fn transport() -> QuicTransportConfig {
    let idle = Duration::from_secs(15).try_into().ok();
    QuicTransportConfig::builder()
        .max_idle_timeout(idle)
        .keep_alive_interval(Duration::from_secs(4))
        .build()
}

pub async fn send<T: Serialize>(stream: &mut SendStream, message: &T) -> Option<()> {
    let bytes = encode(message);
    let len = u32::try_from(bytes.len()).ok()?;
    stream.write_all(&len.to_le_bytes()).await.ok()?;
    stream.write_all(&bytes).await.ok()
}

/// `None` when the stream has ended or carries something we do not understand.
pub async fn receive<T: DeserializeOwned>(stream: &mut RecvStream) -> Option<T> {
    let mut len = [0; 4];
    stream.read_exact(&mut len).await.ok()?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_MESSAGE {
        return None;
    }
    let mut bytes = vec![0; len];
    stream.read_exact(&mut bytes).await.ok()?;
    decode(&bytes)
}
