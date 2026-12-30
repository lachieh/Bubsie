#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs, io,
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[cfg(not(target_arch = "wasm32"))]
use rune::{credentials::Credentials, dirs::AppDirs};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::{
    journal::Journal,
    model::{Id, User},
};

#[cfg(target_arch = "wasm32")]
pub use crate::browser::Vault;

#[cfg(not(target_arch = "wasm32"))]
const SERVICE: &str = "app.bubsie.mobile";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub web: Url,
    pub api: Url,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub token: String,
    pub refresh_token: String,
    pub user: User,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    #[serde(default)]
    pub id: Id,
    pub server: Server,
    pub tokens: Tokens,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    pub server: Server,
    pub user: Id,
}

// On native devices the journal is replaced as a single file. If a session
// expires, keep only its unsent work until that caregiver signs in again.
// Browsers already keep separate per-owner, per-tab queues.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Serialize, Deserialize)]
pub struct Suspended {
    owner: Owner,
    entries: Vec<crate::journal::Pending>,
}

impl Session {
    pub fn owner(&self) -> Owner {
        Owner {
            server: self.server.clone(),
            user: self.tokens.user.id,
        }
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Local {
    pub web: Option<Url>,
    pub owner: Option<Owner>,
    pub journal: Journal,
    /// Belongs to the device. The journal and its preferences go at sign-out.
    #[serde(default)]
    pub voice_off: bool,
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suspended: Vec<Suspended>,
}

impl Local {
    pub fn select(&mut self, owner: Owner) {
        if self.owner.as_ref() != Some(&owner) {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(previous) = self.owner.take()
                && !self.journal.outbox.is_empty()
            {
                self.suspended.push(Suspended {
                    owner: previous,
                    entries: std::mem::take(&mut self.journal.outbox),
                });
            }
            self.journal = Journal::default();
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(index) = self.suspended.iter().position(|q| q.owner == owner) {
                self.journal.outbox = self.suspended.swap_remove(index).entries;
            }
        }
        self.web = Some(owner.server.web.clone());
        self.owner = Some(owner);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub struct Vault {
    generation: Arc<Mutex<u64>>,
    credentials: Credentials,
    directory: PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl Vault {
    pub fn system() -> Option<Self> {
        let dirs = AppDirs::new(SERVICE)?;
        #[cfg(target_os = "ios")]
        {
            fs::create_dir_all(dirs.data()).ok()?;
            crate::platform::exclude_journal_from_backup(dirs.data())?;
        }
        Some(Self {
            generation: Default::default(),
            credentials: Credentials::system(),
            directory: dirs.data().to_path_buf(),
        })
    }

    #[cfg(test)]
    pub fn isolated(directory: PathBuf) -> Self {
        Self {
            generation: Default::default(),
            credentials: Credentials::memory(),
            directory,
        }
    }

    pub fn read_session(&self) -> Result<Option<Session>, &'static str> {
        let value = self
            .credentials
            .read(SERVICE)
            .map_err(|_| "Unlock this device to restore your sign-in.")?;
        value
            .map(|v| {
                serde_json::from_slice(v.secret()).map_err(|_| "Could not restore your sign-in.")
            })
            .transpose()
    }

    pub fn save_session(&self, session: &Session) -> Result<(), &'static str> {
        let bytes = serde_json::to_vec(session).map_err(|_| "Could not prepare your sign-in.")?;
        self.credentials
            .write(SERVICE, "session", &bytes)
            .map_err(|_| "Could not save your sign-in securely.")
    }

    pub fn clear_session(&self) -> Result<(), &'static str> {
        self.credentials
            .delete(SERVICE)
            .map(|_| ())
            .map_err(|_| "Could not sign out. Unlock this device and try again.")
    }

    pub fn forget_deleted(&self, owner: &Owner) -> io::Result<()> {
        let credentials = self.clear_session().map_err(io::Error::other);
        let mut local = self.read()?;
        local.suspended.retain(|item| &item.owner != owner);
        if local.owner.as_ref() == Some(owner) {
            local.owner = None;
            local.journal = Journal::default();
        }
        self.save(&local)?;
        credentials
    }

    pub fn read(&self) -> io::Result<Local> {
        let store = offline_sync::store::Store::lock(&self.directory)?;
        let legacy = self.directory.join("journal.json");
        let (generation, local) = if let Some(bytes) = store.read()? {
            serde_json::from_slice::<(u64, Local)>(&bytes)?
        } else {
            let mut local: Local = match fs::read(&legacy) {
                Ok(bytes) => serde_json::from_slice(&bytes)?,
                Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Local::default()),
                Err(err) => return Err(err),
            };
            crate::journal::migrate(&mut local.journal.outbox);
            for suspended in &mut local.suspended {
                crate::journal::migrate(&mut suspended.entries);
            }
            store.commit(&serde_json::to_vec(&(1_u64, &local))?)?;
            (1, local)
        };
        *self.generation.lock().unwrap() = generation;
        if legacy.exists() {
            fs::remove_file(legacy)?;
        }
        Ok(local)
    }

    pub fn save(&self, local: &Local) -> io::Result<()> {
        let store = offline_sync::store::Store::lock(&self.directory)?;
        let mut generation = self.generation.lock().unwrap();
        let current = store
            .read()?
            .map(|bytes| serde_json::from_slice::<(u64, serde::de::IgnoredAny)>(&bytes))
            .transpose()?
            .map_or(0, |pair| pair.0);
        if current != *generation || (current == 0 && self.directory.join("journal.json").exists())
        {
            return Err(io::Error::other(
                "Queue changed in another process. Reopen before saving.",
            ));
        }
        let next = current + 1;
        store.commit(&serde_json::to_vec(&(next, local))?)?;
        *generation = next;
        Ok(())
    }
}
