use std::path::{Path, PathBuf};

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

    pub fn replaced_by(
        &self,
        client: &Client,
        saved: &Path,
        bin: impl FnOnce(&Path) -> Result<(), trash::Error>,
    ) -> Result<bool, SourceError> {
        let kept = self.origin.is_none() || saved == self.path || !saved.is_file();
        if kept || !client.settings()?.delete_source_on_save {
            return Ok(false);
        }
        self.discard(client, bin)?;
        Ok(true)
    }
}
