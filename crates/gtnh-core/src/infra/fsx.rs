//! Porta verso il filesystem. Esiste come trait solo per la fault injection della M4
//! (`FaultyFs` che fallisce alla N-esima operazione); l'implementazione reale arriva in M3.

use gtnh_domain::txn::Observed;
use std::io;
use std::path::{Path, PathBuf};

/// Operazioni sincrone: il motore transazionale gira in `spawn_blocking`, senza `await`
/// tra la registrazione dell'Intent e l'operazione.
#[allow(
    dead_code,
    reason = "implementato e usato dal motore transazionale in M3/M4"
)]
pub(crate) trait Fs {
    fn observe(&self, path: &Path) -> io::Result<Observed>;
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    fn read_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>>;
    /// `rename` atomico sullo stesso filesystem; `ErrorKind::CrossesDevices` altrimenti.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn copy_file(&self, from: &Path, to: &Path) -> io::Result<u64>;
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    fn remove_dir_all(&self, path: &Path) -> io::Result<()>;
    /// Scrive in `tmp`, esegue fsync, poi rinomina su `path`.
    fn write_atomic(&self, path: &Path, tmp: &Path, bytes: &[u8]) -> io::Result<()>;
    /// No-op dove la piattaforma non lo supporta (Windows).
    fn fsync_dir(&self, path: &Path) -> io::Result<()>;
}
