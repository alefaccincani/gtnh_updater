# ADR 0002 — Domain puro e API `core::app`

**Stato**: Accettata (2026-12-01; P-A2)

## Problema

La TUI non deve toccare filesystem o rete; la logica non deve dipendere da Ratatui.

## Contesto

La TUI va testata con snapshot `insta` (M7) e il core deve funzionare anche senza TTY (U8).

## Alternative considerate

- La TUI chiama direttamente i servizi.
- La TUI dipende anche da `gtnh-domain`.

## Decisione

Il core espone solo `gtnh_core::app`: `Command` in ingresso, `Event` in uscita, re-export dei tipi del dominio. La TUI non dichiara `gtnh-domain`.

## Conseguenze

- **+** TUI testabile con eventi finti; un solo punto d'ingresso.
- **−** Ogni tipo del dominio usato dalla UI va re-esportato.

## Aggiornamento 2026-12-01 (revisione M2)

Decisione dell'utente (RR#15): `CoreError`, `ErrorKind`, `Command` ed `Event` sono marcati `#[non_exhaustive]`.
Gli enum d'errore di area sono il contenuto delle varianti di `CoreError`, quindi sono marcati anche loro: altrimenti
una variante nuova romperebbe comunque i `match` della TUI. Lo stesso vale per `IdentityCheck` e `ProgressPhase`,
contenuti negli `Event`.

- **Marcati:** `CoreError`, `ErrorKind`, `FsError`, `HttpError`, `IntegrityError`, `TxnError`, `RecoveryError`, `ConfigError`, `PlatformError`, `Command`, `Event`, `IdentityCheck`, `ProgressPhase`.
- **Non marcati:**
  - `PlanId` e `OpId` sono struct: su una struct `#[non_exhaustive]` impedirebbe alla TUI di costruirle.
  - `FsOp` e `VersionChoice` sono insiemi chiusi, usati come descrittore e come input: è voluto che una variante
    nuova rompa la compilazione della TUI.
- `DomainError` resta esaustivo di proposito. `CoreError::code` lo copre con un `match` esaustivo: una variante nuova di `DomainError` obbliga ad aggiornare la tabella dei codici.

**Conseguenze**

- Ogni `match` della TUI su un tipo marcato deve avere un braccio `_`. Il braccio decide cosa fare con una variante sconosciuta: un messaggio generico e il log del codice dell'errore.
- Il compilatore non avvisa più la TUI quando nasce una variante di un tipo marcato.
- Rinvio a M3 (L-2): `PlanId::new` e `OpId::new` restano pubblici, e `ProfileDraft` ha campi pubblici, finché il `Core` non emette gli ID.
