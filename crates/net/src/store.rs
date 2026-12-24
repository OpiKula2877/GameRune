//! What GameRune remembers between starts, in one folder.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gamerune_proto::{PeerId, SecretKey};
use iroh::RelayUrl;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// A host we were let in by. Reachable later without a code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedServer {
    pub host: PeerId,
    pub name: String,
    pub relay: Option<RelayUrl>,
    pub last_seen_ms: u64,
    /// Its scenery when we were last there.
    #[serde(default)]
    pub look: u8,
}

/// A device we let in. It may enter again without asking.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedFriend {
    pub id: PeerId,
    pub name: String,
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn open(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        Ok(Self { dir: dir.into() })
    }

    /// This device's identity. Made on first use, readable only by this
    /// Windows account.
    pub fn device_key(&self) -> io::Result<SecretKey> {
        let path = self.dir.join("device.key");
        if let Ok(bytes) = fs::read(&path) {
            let key = protect::open(&bytes).and_then(|k| <[u8; 32]>::try_from(k).ok());
            if let Some(key) = key {
                return Ok(SecretKey::from_bytes(&key));
            }
            fs::rename(&path, self.dir.join("device.key.bad"))?;
        }
        let key = SecretKey::generate();
        let sealed = protect::seal(&key.to_bytes())
            .ok_or_else(|| io::Error::other("Windows could not protect the device key"))?;
        self.write(&path, &sealed)?;
        Ok(key)
    }

    /// Returns the default if the file is missing or damaged.
    pub fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        fs::read(self.path(name))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        self.write(&self.path(name), &serde_json::to_vec_pretty(value)?)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.json"))
    }

    /// Never leaves a half-written file behind.
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, bytes)?;
        fs::rename(&temporary, path)
    }
}

#[cfg(windows)]
mod protect {
    //! The Windows data protection API (DPAPI), tied to the user's account.

    use std::ptr::{null, null_mut};

    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };

    fn blob(bytes: &[u8]) -> Option<CRYPT_INTEGER_BLOB> {
        Some(CRYPT_INTEGER_BLOB {
            cbData: bytes.len().try_into().ok()?,
            pbData: bytes.as_ptr().cast_mut(),
        })
    }

    /// Copies what Windows allocated, then frees it.
    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: on success Windows returns a buffer of `cbData` bytes that
        // the caller owns and must release with LocalFree.
        unsafe {
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData.cast());
            bytes
        }
    }

    pub fn seal(bytes: &[u8]) -> Option<Vec<u8>> {
        let input = blob(bytes)?;
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: `input` points at `bytes`, which outlives the call and is
        // only read. The optional pointers may be null.
        let ok = unsafe {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        (ok != 0).then(|| take(out))
    }

    pub fn open(bytes: &[u8]) -> Option<Vec<u8>> {
        let input = blob(bytes)?;
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: as in `seal`.
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        (ok != 0).then(|| take(out))
    }
}
