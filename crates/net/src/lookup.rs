//! Finds the host behind a code.
//!
//! A code is turned into a secret key. The host runs a second, relay-only
//! endpoint with that key; whoever knows the code can derive its public half
//! and call it through all relays at once. The first relay that knows the host
//! answers with the host's real address.
//!
//! The answer proves nothing, because anyone can derive the same key. Trust
//! comes from the symbols both people compare.

use std::time::Duration;

use gamerune_proto::{PeerId, SecretKey, code::Code};
use iroh::{Endpoint, EndpointAddr, RelayMode, RelayUrl, TransportAddr, endpoint::presets};
use serde::{Deserialize, Serialize};
use tokio::{task::JoinHandle, time::timeout};

use crate::wire::{receive, send, transport};

const ALPN: &[u8] = b"gamerune/find/1";
const ONLINE: Duration = Duration::from_secs(10);
/// Public relays answered within about one second in tests.
const ANSWER: Duration = Duration::from_secs(4);

/// Where the host really is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub host: PeerId,
    pub relay: Option<RelayUrl>,
}

/// No relay could be reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offline;

fn relays() -> Vec<RelayUrl> {
    RelayMode::Default.relay_map().urls()
}

/// Relay-only, so asking for a code never reveals an IP address.
async fn relay_only(key: SecretKey, alpns: Vec<Vec<u8>>) -> Result<Endpoint, Offline> {
    let endpoint = Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .alpns(alpns)
        .transport_config(transport())
        .relay_mode(RelayMode::Default)
        .clear_ip_transports()
        .bind()
        .await
        .map_err(|_| Offline)?;
    if timeout(ONLINE, endpoint.online()).await.is_err() {
        endpoint.close().await;
        return Err(Offline);
    }
    Ok(endpoint)
}

/// Asks who hosts a code. Uses a throwaway identity.
pub struct Finder(Endpoint);

impl Finder {
    pub async fn new() -> Result<Self, Offline> {
        relay_only(SecretKey::generate(), vec![]).await.map(Self)
    }

    /// `None` means nobody answered in time.
    pub async fn find(&self, code: &Code) -> Option<Ticket> {
        let id = SecretKey::from_bytes(&code.seed()).public();
        let all = relays().into_iter().map(TransportAddr::Relay);
        let ask = async {
            let connection = self
                .0
                .connect(EndpointAddr::from_parts(id, all), ALPN)
                .await
                .ok()?;
            let ticket = receive(&mut connection.accept_uni().await.ok()?).await;
            connection.close(0u32.into(), b"");
            ticket
        };
        timeout(ANSWER, ask).await.ok().flatten()
    }

    pub async fn close(self) {
        self.0.close().await;
    }
}

/// Answers for a code until it is dropped.
pub struct Claim {
    endpoint: Endpoint,
    answering: JoinHandle<()>,
}

impl Claim {
    pub async fn new(code: &Code, ticket: Ticket) -> Result<Self, Offline> {
        let endpoint = relay_only(SecretKey::from_bytes(&code.seed()), vec![ALPN.to_vec()]).await?;
        let door = endpoint.clone();
        let answering = tokio::spawn(async move {
            while let Some(incoming) = door.accept().await {
                let ticket = ticket.clone();
                tokio::spawn(timeout(ONLINE, async move {
                    let connection = incoming.await.ok()?;
                    let mut stream = connection.open_uni().await.ok()?;
                    send(&mut stream, &ticket).await?;
                    stream.finish().ok()?;
                    connection.closed().await;
                    Some(())
                }));
            }
        });
        Ok(Self {
            endpoint,
            answering,
        })
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.answering.abort();
        let endpoint = self.endpoint.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move { endpoint.close().await });
        }
    }
}
