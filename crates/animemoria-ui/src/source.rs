use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use thiserror::Error;

use crate::{Client, ClientError};

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("ゴミ箱へ移動できません: {0}")]
    Bin(#[from] trash::Error),
    #[error(transparent)]
    Client(#[from] ClientError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub path: PathBuf,
    pub origin: Option<i64>,
}

impl Source {
    pub fn discard(
        &self,
        client: &Client,
        bin: impl FnOnce(&Path) -> Result<(), trash::Error>,
    ) -> Result<(), SourceError> {
        bin(&self.path)?;
        if let Some(capture) = self.origin {
            client.delete_capture(capture)?;
        }
        Ok(())
    }

    pub fn replaced_by(&self, client: &Client, saved: &Path) -> Result<bool, ClientError> {
        let kept = self.origin.is_none() || saved == self.path || !saved.is_file();
        Ok(!kept && client.settings()?.delete_source_on_save)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Reservation(Arc<Mutex<Option<Source>>>);

impl Reservation {
    fn source(&self) -> MutexGuard<'_, Option<Source>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn saved(&self, client: &Client, source: &Source, saved: &Path) -> Result<(), ClientError> {
        if source.replaced_by(client, saved)? {
            *self.source() = Some(source.clone());
        }
        Ok(())
    }

    pub fn cancel(&self) {
        *self.source() = None;
    }

    pub fn opening(
        &self,
        client: &Client,
        path: &Path,
        bin: impl FnOnce(&Path) -> Result<(), trash::Error>,
    ) -> Result<(), SourceError> {
        if self
            .source()
            .as_ref()
            .is_some_and(|source| source.path == path)
        {
            return Ok(());
        }
        self.discard(client, bin)
    }

    pub fn discard(
        &self,
        client: &Client,
        bin: impl FnOnce(&Path) -> Result<(), trash::Error>,
    ) -> Result<(), SourceError> {
        let reserved = self.source().take().filter(|source| source.path.is_file());
        match reserved {
            Some(source) => source.discard(client, bin),
            None => Ok(()),
        }
    }
}
