//! Macchina a stati della transazione: tabella chiusa, nessun setter (M2-D).

use crate::error::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TxnState {
    Created,
    /// Preflight e staging: l'istanza non viene toccata.
    Preparing,
    Prepared,
    /// Snapshot → Apply → RestoreCustom → Patch → Verify (P-D3: lo snapshot è qui).
    Applying,
    Committed,
    /// Recuperabile: un errore durante il rollback lascia la transazione qui.
    RollingBack,
    RolledBack,
    /// Fallita prima dell'apply: istanza intatta, nessun rollback.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TxnEvent {
    BeginPrepare,
    PrepareDone,
    BeginApply,
    Commit,
    /// Errore, annullamento o crash rilevato al recovery.
    Abort,
    RollbackDone,
    RollbackError,
}

impl TxnState {
    pub fn transition(self, event: TxnEvent) -> Result<TxnState, DomainError> {
        use TxnEvent as E;
        use TxnState as S;
        match (self, event) {
            (S::Created, E::BeginPrepare) => Ok(S::Preparing),
            (S::Preparing, E::PrepareDone) => Ok(S::Prepared),
            (S::Prepared, E::BeginApply) => Ok(S::Applying),
            (S::Applying, E::Commit) => Ok(S::Committed),
            (S::Created | S::Preparing | S::Prepared, E::Abort) => Ok(S::Failed),
            (S::Applying, E::Abort) => Ok(S::RollingBack),
            (S::RollingBack, E::RollbackDone) => Ok(S::RolledBack),
            (S::RollingBack, E::RollbackError) => Ok(S::RollingBack),
            (from, event) => Err(DomainError::InvalidTransition { from, event }),
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Committed | Self::RolledBack | Self::Failed)
    }

    /// All'avvio, questi stati bloccano ogni modifica all'istanza finché l'utente non sceglie
    /// "Riprendi rollback" o "Ispeziona".
    pub fn blocks_operations(self) -> bool {
        matches!(self, Self::Applying | Self::RollingBack)
    }
}
