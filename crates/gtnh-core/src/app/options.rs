//! Opzioni di avvio del core.

use gtnh_domain::plan::{Approval, ApprovalSource, ConfirmationKind};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartOptions {
    /// Nessun TTY: le conferme possono arrivare solo dai flag CLI (U8).
    pub headless: bool,
    /// Conferme date con i flag CLI espliciti, registrate nel log.
    pub cli_approvals: BTreeSet<ConfirmationKind>,
}

impl StartOptions {
    /// Approvazione derivata dai flag in modalità headless; in modalità interattiva
    /// restituisce un'approvazione vuota che la TUI completa con le scelte dell'utente.
    pub fn approval(&self) -> Approval {
        if self.headless {
            Approval::new(ApprovalSource::CliFlags, self.cli_approvals.clone())
        } else {
            Approval::new(ApprovalSource::Interactive, BTreeSet::new())
        }
    }
}
