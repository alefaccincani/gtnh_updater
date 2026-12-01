//! Motivi tipizzati degli errori del dominio. Il testo di `Display` è quello mostrato
//! all'utente; il core decide le azioni confrontando le varianti, non il testo.

use thiserror::Error;

/// Motivo per cui un identificativo di mod non è valido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ModIdReason {
    #[error("vuoto")]
    Empty,
    #[error("più di 128 byte")]
    TooLong,
    #[error("segmento speciale")]
    SpecialSegment,
    #[error("separatore di percorso o carattere di controllo")]
    PathSeparatorOrControl,
}

/// Motivo per cui un nome di profilo non è valido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ProfileNameReason {
    #[error("lunghezza fuori da 1–64")]
    LengthOutOfRange,
    #[error("spazio iniziale o finale")]
    EdgeSpace,
    #[error("ammessi solo lettere ASCII, cifre, spazio, `_` e `-`")]
    DisallowedChars,
}

/// Motivo per cui un digest non è valido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum HashReason {
    #[error("lunghezza errata")]
    WrongLength,
    #[error("carattere non esadecimale")]
    NotHex,
}

/// Motivo per cui un UUID non è valido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum UuidReason {
    #[error("UUID nullo")]
    Nil,
    #[error("formato non riconosciuto")]
    UnrecognizedFormat,
}

/// Motivo per cui una versione GTNH non è valida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum VersionReason {
    #[error("attesi tre numeri separati da punti")]
    NotThreeNumbers,
    #[error("suffisso diverso da beta/rc")]
    UnknownSuffix,
}

/// Motivo per cui un'etichetta di release o una release non è coerente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ReleaseLabelReason {
    #[error("attesa `Stable` o `Beta`")]
    UnknownLabel,
    #[error("etichetta Stable su una versione pre-release")]
    StableOnPrerelease,
    #[error("tipo incoerente con il suffisso della versione")]
    KindMismatch,
}

/// Motivo per cui un tag nightly non è valido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum NightlyTagReason {
    #[error("manca `-nightly-`")]
    MissingMarker,
    #[error("versione base non valida")]
    BaseVersionInvalid,
    #[error("versione base con suffisso pre-release")]
    BaseHasPrerelease,
    #[error("data diversa da YYYY-MM-DD")]
    DateFormat,
}

/// Motivo per cui un'istanza non è valida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InstanceReason {
    #[error("game_dir deve essere un solo segmento non riservato")]
    GameDirNotSingleSegment,
    #[error("la radice dell'istanza deve essere un percorso assoluto")]
    RootNotAbsolute,
}

/// Motivo per cui un profilo non è valido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ProfileReason {
    #[error("una mod non può essere sia custom sia override")]
    CustomAndOverride,
}

/// Motivo per cui i metadati di una mod non sono validi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ModMetadataReason {
    #[error("versione vuota o con spazi")]
    VersionEmptyOrSpaces,
}

/// Motivo per cui una voce di cronologia non è valida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum HistoryEntryReason {
    #[error("canale diverso da quello della versione di arrivo")]
    ChannelMismatch,
}

/// Motivo per cui un manifest non è valido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ManifestReason {
    #[error("id di mod duplicato")]
    DuplicateModId,
}

/// Motivo per cui un record di errore non è valido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ErrorRecordReason {
    #[error("tipo di errore vuoto")]
    EmptyKind,
}

/// Motivo per cui l'identità della radice non è valida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RootIdentityReason {
    #[error("il path canonico deve essere assoluto")]
    CanonicalPathNotAbsolute,
}

/// Motivo per cui un piano non è valido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlanReason {
    #[error("nessuna operazione")]
    NoOperations,
    #[error("versione già installata (serve il force clean sync)")]
    AlreadyInstalled,
}

/// Motivo per cui un journal non è valido. Ogni regola verificata da `Journal` ha la sua variante.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum JournalReason {
    #[error("operazione non ammessa in questa fase")]
    OpNotAllowedInPhase,
    #[error("timestamp decrescente")]
    TimestampDecreasing,
    #[error("passaggio di stato non ammesso")]
    HistoryStepNotAllowed,
    #[error("commit con operazioni non completate")]
    CommitWithPendingOps,
    #[error("rollback concluso con operazioni non annullate")]
    RollbackWithUnundoneOps,
    #[error("operazione inesistente")]
    OpNotFound,
    #[error("nessuno snapshot precedente")]
    NoPreviousSnapshot,
    #[error("cambio di stato dello snapshot precedente non ammesso")]
    PreviousSnapshotStatusNotAllowed,
    #[error("purge dello snapshot precedente prima del commit")]
    PurgeBeforeCommit,
    #[error("numero di sequenza esaurito")]
    SeqExhausted,
    #[error("fase non ammessa nello stato attuale")]
    PhaseNotAllowedInState,
    #[error("lo snapshot deve finire nella propria snapshot/")]
    SnapshotNotInOwnDir,
    #[error("l'apply deve partire dalla propria staging/")]
    ApplyNotFromOwnStaging,
    #[error("purge senza snapshot precedente")]
    PurgeWithoutPreviousSnapshot,
    #[error("il purge riguarda solo lo snapshot precedente")]
    PurgeOutsidePreviousSnapshot,
    #[error("il cleanup riguarda solo staging/ e tmp/")]
    CleanupOutsideOwnDirs,
    #[error("cambio di stato dell'operazione non ammesso")]
    OpStatusChangeNotAllowed,
    #[error("una cancellazione definitiva non si annulla")]
    PurgeNotUndoable,
    #[error("annullamento fuori dal rollback")]
    UndoOutsideRollback,
    #[error("operazione sull'istanza fuori da Applying")]
    InstanceOpOutsideApplying,
    #[error("errore su operazione inesistente")]
    ErrorOnMissingOp,
    #[error("errore in uno stato mai attraversato")]
    ErrorStateNotTraversed,
    #[error("schema_version non supportata")]
    UnsupportedSchemaVersion,
    #[error("cronologia degli stati vuota")]
    HistoryEmpty,
    #[error("la cronologia deve iniziare da Created")]
    HistoryNotStartingAtCreated,
    #[error("timestamp anteriore alla creazione")]
    TimestampBeforeCreation,
    #[error("cronologia degli stati incoerente")]
    HistoryInconsistent,
    #[error("numeri di sequenza non consecutivi")]
    SeqGap,
    #[error("la baseline sta nella propria baseline/ (P-B1)")]
    BaselineNotOwn,
    #[error("snapshot precedente della stessa transazione")]
    PreviousSnapshotSameTxn,
    #[error("operazione sull'istanza incoerente con lo stato")]
    InstanceOpInconsistentWithState,
    #[error("purge senza conferma dello snapshot precedente")]
    PurgeNotConfirmed,
    #[error("cancellazione definitiva fuori da uno stato terminale")]
    DeleteOutsideTerminal,
    #[error("snapshot annullato prima di un apply che ne dipende")]
    SnapshotUndoneBeforeDependentApply,
}
