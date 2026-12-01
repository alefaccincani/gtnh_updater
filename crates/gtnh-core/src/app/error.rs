//! Tassonomia degli errori del core (design M2 §7). Ogni errore ha un codice stabile,
//! usato nei log, nel journal (`TxnErrorRecord`) e dalla TUI per scegliere le azioni.

use gtnh_domain::error::{DomainError, ValidationError};
use gtnh_domain::ids::{RelPath, TxnId};
use gtnh_domain::time::Timestamp;
use gtnh_domain::txn::{Phase, TxnErrorRecord, TxnState};
use std::io;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsOp {
    Metadata,
    Read,
    Write,
    Rename,
    Copy,
    CreateDir,
    Remove,
    Sync,
}

/// Codici Windows `ERROR_SHARING_VIOLATION` e `ERROR_LOCK_VIOLATION`.
#[cfg(windows)]
const WINDOWS_SHARING_CODES: [i32; 2] = [32, 33];

#[derive(Debug, Error)]
pub enum FsError {
    #[error("{op:?} su `{path}` fallita")]
    Io {
        op: FsOp,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// U6: `rename` tra filesystem diversi; il motore ripiega su `CopyThenDelete`.
    #[error("`{path}` è su un filesystem diverso")]
    CrossDevice {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// Windows: file aperto da un altro processo (antivirus, indexer, gioco). Ritentabile.
    #[error("`{path}` è in uso da un altro processo")]
    SharingViolation {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("spazio su disco esaurito scrivendo `{path}`")]
    DiskFull {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

impl FsError {
    pub fn from_io(op: FsOp, path: PathBuf, source: io::Error) -> Self {
        match source.kind() {
            io::ErrorKind::CrossesDevices => Self::CrossDevice { path, source },
            io::ErrorKind::StorageFull => Self::DiskFull { path, source },
            _ if is_sharing_violation(&source) => Self::SharingViolation { path, source },
            _ => Self::Io { op, path, source },
        }
    }

    pub fn os_code(&self) -> Option<i32> {
        match self {
            Self::Io { source, .. }
            | Self::CrossDevice { source, .. }
            | Self::SharingViolation { source, .. }
            | Self::DiskFull { source, .. } => source.raw_os_error(),
        }
    }

    fn code(&self) -> &'static str {
        match self {
            Self::Io { .. } => "fs.io",
            Self::CrossDevice { .. } => "fs.cross_device",
            Self::SharingViolation { .. } => "fs.sharing_violation",
            Self::DiskFull { .. } => "fs.disk_full",
        }
    }
}

#[cfg(windows)]
fn is_sharing_violation(error: &io::Error) -> bool {
    error
        .raw_os_error()
        .is_some_and(|code| WINDOWS_SHARING_CODES.contains(&code))
}

#[cfg(not(windows))]
fn is_sharing_violation(_error: &io::Error) -> bool {
    false
}

/// URL senza query string né frammento: può finire in log, messaggi e journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafeUrl(String);

impl SafeUrl {
    pub fn new(raw: &str) -> Self {
        let end = raw.find(['?', '#']).unwrap_or(raw.len());
        Self(raw[..end].to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SafeUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Error)]
pub enum HttpError {
    #[error("timeout contattando {url}")]
    Timeout { url: SafeUrl },
    #[error("{url} ha risposto {code}")]
    Status { url: SafeUrl, code: u16 },
    #[error("connessione a {url} fallita")]
    Connect { url: SafeUrl },
    #[error("{url} ha restituito una pagina HTML al posto di un file")]
    HtmlInsteadOfBinary { url: SafeUrl },
    #[error("download da {url} interrotto")]
    Body { url: SafeUrl },
}

impl HttpError {
    fn code(&self) -> &'static str {
        match self {
            Self::Timeout { .. } => "http.timeout",
            Self::Status { .. } => "http.status",
            Self::Connect { .. } => "http.connect",
            Self::HtmlInsteadOfBinary { .. } => "http.html_instead_of_binary",
            Self::Body { .. } => "http.body",
        }
    }

    /// U1/U2: errori di rete e 5xx si ritentano; 4xx no.
    fn is_retryable(&self) -> bool {
        match self {
            Self::Timeout { .. } | Self::Connect { .. } | Self::Body { .. } => true,
            Self::Status { code, .. } => *code >= 500,
            Self::HtmlInsteadOfBinary { .. } => false,
        }
    }
}

/// Il pack senza `.sha256` (D4) è un avviso del piano, non un errore.
#[derive(Debug, Error)]
pub enum IntegrityError {
    #[error("hash di `{artifact}` errato: atteso {expected}, ottenuto {actual}")]
    Mismatch {
        artifact: String,
        expected: String,
        actual: String,
    },
    /// U1/U2: hash irraggiungibile dopo i retry → blocco.
    #[error("hash di `{artifact}` non disponibile dopo {after_retries} tentativi")]
    HashUnavailable {
        artifact: String,
        after_retries: u32,
    },
}

impl IntegrityError {
    fn code(&self) -> &'static str {
        match self {
            Self::Mismatch { .. } => "integrity.mismatch",
            Self::HashUnavailable { .. } => "integrity.hash_unavailable",
        }
    }
}

#[derive(Debug, Error)]
pub enum TxnError {
    #[error("scrittura del journal fallita")]
    Journal(#[source] FsError),
    #[error("operazione {seq} della transazione fallita")]
    Op {
        seq: u64,
        #[source]
        source: FsError,
    },
    #[error("un'altra istanza del tool sta aggiornando questa istanza")]
    Locked,
}

impl TxnError {
    fn code(&self) -> &'static str {
        match self {
            Self::Journal(_) => "txn.journal",
            Self::Op { .. } => "txn.op",
            Self::Locked => "txn.locked",
        }
    }
}

#[derive(Debug, Error)]
pub enum RecoveryError {
    /// U7: radice diversa da quella registrata nel journal.
    #[error("la radice dell'istanza non corrisponde a `{expected}`")]
    IdentityMismatch {
        expected: PathBuf,
        found: Option<PathBuf>,
        instance_id_matches: bool,
    },
    #[error("conflitto sull'operazione {seq} della transazione {txn_id}: `{path}`")]
    Conflict {
        txn_id: TxnId,
        seq: u64,
        path: RelPath,
    },
    #[error("dati mancanti per l'operazione {seq} della transazione {txn_id}: `{path}`")]
    MissingData {
        txn_id: TxnId,
        seq: u64,
        path: RelPath,
    },
}

impl RecoveryError {
    fn code(&self) -> &'static str {
        match self {
            Self::IdentityMismatch { .. } => "recovery.identity_mismatch",
            Self::Conflict { .. } => "recovery.conflict",
            Self::MissingData { .. } => "recovery.missing_data",
        }
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("config `{path}` non leggibile (riga {line:?}): {message}")]
    Parse {
        path: PathBuf,
        line: Option<u32>,
        message: String,
    },
    #[error("campo `{field}` non valido nella config")]
    Schema { field: String },
    #[error("schema_version {found} non supportata")]
    UnsupportedSchemaVersion { found: u32 },
    #[error(transparent)]
    Io(FsError),
}

impl ConfigError {
    fn code(&self) -> &'static str {
        match self {
            Self::Parse { .. } => "config.parse",
            Self::Schema { .. } => "config.schema",
            Self::UnsupportedSchemaVersion { .. } => "config.unsupported_schema_version",
            Self::Io(_) => "config.io",
        }
    }
}

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("l'istanza è in esecuzione")]
    InstanceRunning,
    #[error("spazio insufficiente su `{mount}`: servono {needed} byte, liberi {available}")]
    InsufficientSpace {
        needed: u64,
        available: u64,
        mount: PathBuf,
    },
    #[error("lock del tool già acquisito da un altro processo")]
    LockHeld,
    #[error("operazione non supportata su questa piattaforma: {what}")]
    Unsupported { what: &'static str },
}

impl PlatformError {
    fn code(&self) -> &'static str {
        match self {
            Self::InstanceRunning => "platform.instance_running",
            Self::InsufficientSpace { .. } => "platform.insufficient_space",
            Self::LockHeld => "platform.lock_held",
            Self::Unsupported { .. } => "platform.unsupported",
        }
    }

    fn hint(&self) -> Option<&'static str> {
        match self {
            Self::InstanceRunning => Some("Chiudi il gioco o ferma il server, poi riprova."),
            Self::InsufficientSpace { .. } => Some("Libera spazio o rimuovi snapshot trattenuti."),
            Self::LockHeld => Some("Chiudi l'altra istanza di GTNH Updater."),
            Self::Unsupported { .. } => None,
        }
    }
}

/// Categoria stabile per la TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Validation,
    Filesystem,
    Network,
    Integrity,
    Transaction,
    Recovery,
    Config,
    Platform,
}

#[derive(Debug, Error)]
pub enum CoreError {
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error(transparent)]
    Fs(#[from] FsError),
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error(transparent)]
    Integrity(#[from] IntegrityError),
    #[error(transparent)]
    Txn(#[from] TxnError),
    #[error(transparent)]
    Recovery(#[from] RecoveryError),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Platform(#[from] PlatformError),
}

impl From<ValidationError> for CoreError {
    fn from(value: ValidationError) -> Self {
        Self::Domain(DomainError::Validation(value))
    }
}

impl CoreError {
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Domain(DomainError::Validation(_)) => ErrorKind::Validation,
            Self::Domain(_) | Self::Txn(_) => ErrorKind::Transaction,
            Self::Fs(_) => ErrorKind::Filesystem,
            Self::Http(_) => ErrorKind::Network,
            Self::Integrity(_) => ErrorKind::Integrity,
            Self::Recovery(_) => ErrorKind::Recovery,
            Self::Config(_) => ErrorKind::Config,
            Self::Platform(_) => ErrorKind::Platform,
        }
    }

    /// Codice stabile `area.dettaglio`: non cambia tra versioni.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Domain(DomainError::Validation(_)) => "domain.validation",
            Self::Domain(_) => "domain.rule",
            Self::Fs(e) => e.code(),
            Self::Http(e) => e.code(),
            Self::Integrity(e) => e.code(),
            Self::Txn(e) => e.code(),
            Self::Recovery(e) => e.code(),
            Self::Config(e) => e.code(),
            Self::Platform(e) => e.code(),
        }
    }

    /// Solo condizioni transitorie: rete, 5xx, file bloccati su Windows.
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Http(e) => e.is_retryable(),
            Self::Fs(FsError::SharingViolation { .. }) => true,
            _ => false,
        }
    }

    pub fn to_user(&self) -> UserFacingError {
        let hint = match self {
            Self::Platform(e) => e.hint(),
            Self::Recovery(RecoveryError::IdentityMismatch { .. }) => {
                Some("Ispeziona la transazione, oppure riprendi il rollback confermando.")
            }
            _ => None,
        };
        UserFacingError {
            kind: self.kind(),
            code: self.code(),
            message: self.to_string(),
            hint,
            recoverable: self.is_retryable(),
        }
    }

    /// Record persistito nel journal (M2-D) con la catena completa delle cause.
    pub fn to_record(
        &self,
        at: Timestamp,
        state: TxnState,
        phase: Option<Phase>,
        op_seq: Option<u64>,
    ) -> Result<TxnErrorRecord, ValidationError> {
        TxnErrorRecord::new(
            at,
            state,
            phase,
            op_seq,
            self.code().to_owned(),
            error_chain(self),
            self.os_code(),
        )
    }

    fn os_code(&self) -> Option<i32> {
        match self {
            Self::Fs(e)
            | Self::Txn(TxnError::Journal(e) | TxnError::Op { source: e, .. })
            | Self::Config(ConfigError::Io(e)) => e.os_code(),
            _ => None,
        }
    }
}

fn error_chain(error: &dyn std::error::Error) -> String {
    let mut parts = vec![error.to_string()];
    let mut source = error.source();
    while let Some(cause) = source {
        parts.push(cause.to_string());
        source = cause.source();
    }
    parts.join(": ")
}

/// Errore mostrato all'utente: categoria, codice, messaggio e suggerimento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserFacingError {
    pub kind: ErrorKind,
    pub code: &'static str,
    pub message: String,
    pub hint: Option<&'static str>,
    pub recoverable: bool,
}
