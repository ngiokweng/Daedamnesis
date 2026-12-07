//! Durable JSON preparation and atomic publication, independent of cache recovery policy.

use std::{
    io,
    path::{Path, PathBuf},
};

use serde::Serialize;

pub(crate) enum Publication {
    Create,
    Replace,
}

pub(crate) struct PreparedJson {
    pending: tempfile::NamedTempFile,
    destination: PathBuf,
}

impl PreparedJson {
    /// Serializes and syncs a pending record before the caller invalidates derived state.
    pub(crate) fn prepare(path: &Path, value: &impl Serialize) -> io::Result<Self> {
        let mut pending = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        serde_json::to_writer(pending.as_file_mut(), value)?;
        pending.as_file().sync_all()?;
        Ok(Self {
            pending,
            destination: path.into(),
        })
    }

    /// Publishes prepared bytes atomically, honoring immutable creation or deliberate replacement.
    pub(crate) fn publish(self, mode: Publication) -> io::Result<()> {
        match mode {
            Publication::Create => self.pending.persist_noclobber(self.destination),
            Publication::Replace => self.pending.persist(self.destination),
        }
        .map(|_| ())
        .map_err(|error| error.error)
    }
}

pub(crate) fn write(path: &Path, value: &impl Serialize, mode: Publication) -> io::Result<()> {
    PreparedJson::prepare(path, value)?.publish(mode)
}
