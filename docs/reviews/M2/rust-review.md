# Review Rust di M2 (commit 7342913)

Ambito: `gtnh-domain/src`, `gtnh-core/src`, `gtnh-tui/src/main.rs`, `Cargo.toml`. Nessuna modifica al codice.
Verifiche: lettura integrale del perimetro; `cargo clippy --workspace --all-targets -- -W clippy::pedantic`
(output filtrato: i lint pedantic `missing_errors_doc` e `must_use_candidate` sono rumore e non sono riportati,
tranne dove indicano un problema reale).

Riepilogo: CRITICAL 0 · HIGH 1 · MEDIUM 8 · LOW 6.

## HIGH

**1. `TxnErrorRecord` si deserializza senza rivalidare** — `crates/gtnh-domain/src/txn/error_record.rs:7-8`
- Problema: il costruttore `new` rifiuta `kind` vuoto (riga 29), ma il derive `Deserialize` non passa da `try_from`.
  `Journal::validate` (`journal.rs:472-497`) non controlla `errors`. Un `txn.json` con `"kind": ""` viene accettato,
  quindi "il journal viene rivalidato a ogni lettura" (CLAUDE.md) non è vero per gli errori.
- Evidenza: `#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)] pub struct TxnErrorRecord { ... kind: String, ... }`
- Correzione: `#[serde(try_from = "TxnErrorRecordRepr", into = "TxnErrorRecordRepr")]` con repr privato che chiama `new`
  (stesso schema di `ModMetadata`), oppure controllo di `kind` in `Journal::validate`.

## MEDIUM

**2. `HistoryEntry` duplica dati derivati e non li valida in deserializzazione** — `crates/gtnh-domain/src/result.rs:57-68, 83`
- Problema: `channel` è copiato da `result.to.channel()` alla costruzione; `unverified` è derivato dai `warnings`.
  Entrambi sono campi privati ma il derive `Deserialize` (riga 57) li accetta indipendenti da `to`.
  Una cronologia modificata a mano può avere `channel` incoerente con `to`.
- Correzione: rimuovere `channel` (calcolarlo da `to`) oppure aggiungere `try_from` che verifichi la coerenza.

**3. Campi pubblici e tipi serializzati senza `try_from` contro la convenzione del progetto** — `crates/gtnh-domain/src/txn/op.rs:26-31`, `op.rs:106-107`, `crates/gtnh-domain/src/txn/journal.rs:96-99`
- Problema: `ManifestEntry` ha campi `pub path/size/sha256`; `StateChange` ha campi `pub state/at`; `JournalOp` deriva
  `Deserialize` senza `try_from` (le sue invarianti `seq`/`status`/`phase` sono controllate solo dentro `Journal`).
  CLAUDE.md chiede "campi privati" e "`serde(try_from)` così anche la deserializzazione rivalida".
- Correzione: rendere privati i campi con getter; per `JournalOp`, `StateChange` e `ManifestEntry` usare `try_from`
  o documentare esplicitamente che la validazione sta solo nel `Journal`.

**4. Copia dell'intero `Vec` a ogni mutazione del journal** — `crates/gtnh-domain/src/txn/journal.rs:228, 254, 268, 275`
- Problema: i metodi consumano `self` ma clonano `ops`, `state_history` ed `errors` prima di riassegnarli.
  Ogni `push_op` costa O(n), quindi registrare n operazioni costa O(n²) con copie inutili.
- Evidenza: `let mut ops = self.ops.clone(); ops.push(JournalOp::new(seq, phase, op, pre)); Ok((Self { ops, ..self }, seq))`
- Correzione: spostare invece di clonare, senza perdere il valore di `self`:
  `let mut ops = self.ops; ops.push(...); Ok((Self { ops, ..self }, seq))` (la struct update funziona con campi già
  spostati). Stesso schema in `mark`, `record_error`, `transition`.

**5. Controllo di copertura dello snapshot duplicato in tre punti** — `crates/gtnh-domain/src/txn/journal.rs:246-252`, `446-456`, `528-538`
- Problema: la regola "apply su percorso esistente coperto da snapshot `Done`" è ripetuta in `push_op`,
  `check_status_change` e `validate_op_against_state`. Una futura modifica può cambiarne una e non le altre.
- Correzione: un unico `fn ensure_covered(&self, op: &JournalOp, seq: Option<u64>) -> Result<(), DomainError>`
  usato dai tre punti. (Nota: `check_op_shape` è già condiviso, quindi il pattern esiste.)

**6. Catch-all `_` su coppie di enum di business** — `crates/gtnh-domain/src/txn/journal.rs:405`
- Problema: `match (phase, op) { ... _ => Err(invalid("operazione non ammessa in questa fase", ..)) }`.
  Aggiungere a `Phase` o `JournalOpKind` una combinazione valida compila senza warning e viene rifiutata a runtime.
  Il lint clippy `wildcard_enum_match_arm` non è attivo di default, quindi non lo segnala.
- Correzione: elencare esplicitamente le combinazioni rifiutate (`(Phase::Snapshot, JournalOpKind::Write{..})`, ...)
  e togliere `_`. Lo stesso vale, con minore gravità, per `TxnState::transition` (`state.rs:48`).

**7. Errori tipizzati come stringhe `&'static str`** — `crates/gtnh-domain/src/error.rs:24-60, 68-82`
- Problema: quasi tutte le varianti di `ValidationError` (`Instance`, `Manifest`, `Profile`, `RootIdentity`,
  `ErrorRecord`, `ModMetadata`, ...) e `DomainError::InvalidJournal`/`InvalidPlan` portano un `reason: &'static str`.
  Il core non può reagire a un motivo specifico senza confrontare il testo, e le modifiche al testo rompono i test.
- Correzione: enum di motivo tipizzati (es. `InstanceReason::RelativeRoot`, `JournalReason::SeqGap`), con `Display`
  che produce il testo italiano. Gli `&'static str` restano un'opzione solo per i messaggi di sola visualizzazione.

**8. Metodi che consumano `self` e restituiscono `Self` senza `#[must_use]`** — `crates/gtnh-domain/src/profile.rs:72, 76`
- Problema: `with_channel(self, ..) -> Self` e `with_installed(self, ..) -> Self`. Chiamarli senza assegnare il risultato
  consuma il `Profile` e lo scarta in silenzio (il `Result`-returning `declare_*` è già protetto).
  Clippy pedantic segnala lo stesso pattern in `plan.rs:22, 28, 59, 69, 140-156` e `manifest.rs:53-69`.
- Correzione: `#[must_use]` sui `with_*` e sui getter che restituiscono valori non banali.

**9. Errore di validazione sostituito senza contesto** — `crates/gtnh-domain/src/mod_info.rs:103-107`
- Problema: `FileName::parse(...).map_err(|_| ValidationError::ModMetadata { .. })` scarta la causa reale (es. quale
  carattere non è valido) e non include l'input.
- Correzione: propagare `ValidationError::FileName` oppure includere `issue`/`input` nel motivo.
- Nota per il failure-hunter: pattern di errore silenziato, da confermare nel suo ambito.

## LOW

**10. Percorsi di preservazione scartati in silenzio** — `crates/gtnh-domain/src/instance.rs:246-247`
- Problema: `.filter_map(|p| RelPath::parse(p).ok())` elimina una costante non valida. I test sui conteggi lo coprono,
  quindi il rischio è basso, ma l'errore sarebbe silenzioso in produzione.
- Correzione: `RelPath::from_trusted` con debug_assert, oppure `expect` motivato in un test costruito sulla costante.

**11. ID opachi costruibili da chiunque e DTO con campi pubblici** — `crates/gtnh-core/src/app/command.rs:15, 25, 41-46`
- Problema: `PlanId::new(u64)` e `OpId::new(u64)` sono `pub`: la TUI può fabbricare identificatori che solo il core
  dovrebbe emettere. `ProfileDraft` ha campi `pub` (convenzione del progetto: campi privati).
- Correzione: `pub(crate)` per i costruttori degli ID; valutare getter per `ProfileDraft`.

**12. Clonazioni evitabili nel confronto dei mod** — `crates/gtnh-domain/src/manifest.rs:147-148`, `mod_info.rs:134-136`
- Problema: `installed.iter().cloned().partition(...)` clona ogni `FileName`; `expected_file_name` clona il `FileName`
  a ogni chiamata e `diff` la chiama due volte per mod (righe 137 e 142).
- Correzione: partizionare per riferimento (`Vec<&FileName>`) e restituire `&FileName` dove serve, clonando solo alla fine.

**13. `from_bytes` alloca per un errore quasi impossibile** — `crates/gtnh-domain/src/ids/uuid_ids.rs:24-27, 29`
- Problema: `from_bytes` calcola `uuid.to_string()` solo per passarlo a `from_uuid`, che lo usa solo nel ramo UUID nil.
  Il parametro `input: &str` di `from_uuid` esiste solo per il messaggio di errore.
- Correzione: rimuovere `input` da `from_uuid` e generare la stringa solo nel ramo di errore.

**14. Sentinella silenziosa su overflow** — `crates/gtnh-domain/src/txn/journal.rs:483`
- Problema: `u64::try_from(index).map_or(u64::MAX, |i| i + 1)` trasforma un errore di conversione in `u64::MAX`
  invece di un `Err`. Su piattaforme supportate la conversione non fallisce, ma il codice non lo esprime.
- Correzione: `u64::try_from(index).map_err(...)?` con motivo `invalid(...)`, oppure `u64::try_from(op_index + 1)`.

**15. Enum pubblici senza `#[non_exhaustive]`** — `crates/gtnh-core/src/app/error.rs:304, 316`, `command.rs:49`, `event.rs`
- Problema: `CoreError`, `ErrorKind`, `Command` ed `Event` sono enum pubblici senza `#[non_exhaustive]`. Aggiungere una
  variante è una modifica breaking per tutti i consumatori, TUI compresa.
- Correzione: `#[non_exhaustive]` sui tipi del modulo `app` (la TUI deve quindi avere un braccio `_` esplicito
  e documentato, oppure il crate va trattato come interno e la scelta va motivata nell'ADR).

## Note
- Nessun `unsafe`, `unwrap`, `expect` o `panic` in produzione; `unsafe_code = forbid` e i lint del workspace sono coerenti.
- Derive order (`Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize`) rispettato dove presente.
- `GtnhVersion` implementa correttamente `Eq`/`Ord`/`Hash` sulla chiave senza `raw`, coerente con il design §4.2.
- `UpdatePlan` e `ApprovedPlan` derivano solo `Serialize`: la scelta impedisce di fabbricare un piano approvato da JSON. Corretta.
- Il grafo Graphify è stato interrogato per il perimetro; i file sono stati letti per intero perché le righe da verificare
  erano sparse su tutto il modulo.
