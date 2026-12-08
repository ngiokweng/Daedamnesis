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
        let directory = self.destination.parent().unwrap();
        let published = match mode {
            Publication::Create => self.pending.persist_noclobber(&self.destination),
            Publication::Replace => self.pending.persist(&self.destination),
        }
        .map_err(|error| error.error)?;
        // Flush the published file as well as the prepared bytes. On Unix the directory
        // entry also needs a sync before a journal decision can authorize later effects.
        published.sync_all()?;
        #[cfg(unix)]
        std::fs::File::open(directory)?.sync_all()?;
        #[cfg(not(unix))]
        let _ = directory;
        Ok(())
    }
}

pub(crate) fn write(path: &Path, value: &impl Serialize, mode: Publication) -> io::Result<()> {
    PreparedJson::prepare(path, value)?.publish(mode)
}
