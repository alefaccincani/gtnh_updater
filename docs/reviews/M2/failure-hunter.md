# Silent failure review — M2 (commit 7342913)

Revisore: failure-hunter. Nessun file sorgente modificato. Probe temporanei (`tests/zz_probe.rs`)
eseguiti e rimossi prima del commit. Verificati con test: #1, #2, #3, #4, #5, #7. Gli altri sono
verificati per lettura del codice e marcati come tali.

## Riepilogo

| Severità | N. | Finding |
|----------|----|---------|
| CRITICAL | 0  | — |
| HIGH     | 5  | #1, #2, #3, #4, #7 |
| MEDIUM   | 4  | #5, #6, #9, #10 |
| LOW      | 4  | #8, #11, #12, #13 |

I 3 più importanti: #1 e #4 (il journal accetta stati che le regole vietano, e il journal è la fonte
di verità del recovery), #7 (credenziali negli URL finiscono in log e journal).

---

### #1 — HIGH — `crates/gtnh-domain/src/txn/journal.rs:477-481` (`validate`)

**Problema.** La cronologia degli stati è controllata solo sul primo elemento (`Created`) e
sull'ultimo (== `state`). Non si verifica che ogni passaggio sia una transizione legale di
`TxnState::transition`, né che i timestamp siano monotoni.

**Scenario (verificato).** JSON con `"state": "committed"` e `state_history = [Created, Committed]`,
nessuna operazione → `serde_json::from_str::<Journal>` restituisce `Ok`. Un journal che salta
`Applying` e `Commit` viene accettato come `Committed`.

**Correzione.** Rivalidare la catena: `fold` su `state_history` con `TxnState::transition(event)`,
oppure ricostruire la sequenza di eventi. Verificare anche `created_at <= at` per ogni `StateChange`.

---

### #2 — HIGH — `crates/gtnh-domain/src/txn/error_record.rs:7` (`TxnErrorRecord`)

**Problema.** `TxnErrorRecord` deriva `Deserialize` senza `#[serde(try_from = …)]`. Il costruttore
`new` rifiuta `kind` vuoto, ma la deserializzazione lo bypassa. Viola la convenzione del CLAUDE.md
("`serde(try_from = …)` così anche la deserializzazione rivalida").

**Scenario (verificato).** `serde_json::from_value::<TxnErrorRecord>` con `"kind": ""` → `Ok`.

**Correzione.** Aggiungere `#[serde(try_from = "TxnErrorRecordRepr")]` con un repr che passa da `new`.

---

### #3 — HIGH — `crates/gtnh-domain/src/txn/journal.rs:274-278` (`record_error`) e `:482-492` (`validate`)

**Problema.** `record_error` accetta qualsiasi `TxnErrorRecord`: `op_seq` può non esistere e `state`
può non coincidere con lo stato del journal. `validate` non controlla `errors` affatto, quindi un
journal persistito con questi dati viene riletto come valido.

**Scenario (verificato).** `journal().record_error(rec)` con `op_seq = Some(99)` e `state = Committed`
(il journal è in `Created`), serializzazione e rilettura → `Ok`.

**Correzione.** In `record_error`: `op_seq` deve esistere in `ops`, `state` deve essere lo stato
corrente o un antecedente della `state_history`. Stesse regole in `validate`.

---

### #4 — HIGH — `crates/gtnh-domain/src/txn/journal.rs:381-394` e `:518-520` (purge senza `PurgePending`)

**Problema.** `push_op` controlla `previous_snapshot.status == PurgePending` solo al momento
dell'inserimento (`check_phase_allowed`, riga 328-333). `validate` controlla solo che lo stato sia
`Committed`. Un journal con un'operazione `Purge` `Done` e snapshot precedente `Retained` viene
accettato alla rilettura. Il caso `Retained` è la regola U5 ("senza conferma lo snapshot resta").

**Scenario (verificato).** Journal valido `Committed` con `Purge` `Done`, poi in JSON
`previous_snapshot.status = "retained"` → `Ok`.

**Correzione.** In `validate_op_against_state`, per `Phase::Purge` richiedere
`previous_snapshot.status() == PurgePending` (o `Purged`, se si vuole ammettere il ripristino
idempotente, da decidere esplicitamente).

---

### #5 — MEDIUM — `crates/gtnh-core/src/app/error.rs:359` (`CoreError::code`) e `:397-413` (`to_record`)

**Problema.** Tutti i `DomainError` (eccetto `Validation`) producono il codice generico
`domain.rule`. Nel journal finisce `kind = "domain.rule"`, quindi `ReservedPath`,
`UnprotectedOp`, `InvalidJournal` e `InvalidTransition` non sono distinguibili né in log né nel
journal. Il `detail` contiene il messaggio, ma il codice stabile (definito "non cambia tra
versioni") è perso per il recovery e per la TUI.

**Scenario (verificato).** `CoreError::Domain(DomainError::ReservedPath{..}).to_record(..)` →
`kind() == "domain.rule"`.

**Correzione.** Match esaustivo su `DomainError` con codici come `domain.reserved_path`,
`domain.unprotected_op`, `domain.invalid_journal`, `domain.invalid_transition`,
`domain.invalid_plan`, `domain.plan_not_approvable`.

---

### #6 — MEDIUM — `crates/gtnh-domain/src/txn/error_record.rs:7-64` (accessor mancanti)

**Problema (verificato per lettura).** `TxnErrorRecord` ha campi `at` e `os_code` senza getter.
`os_code` viene calcolato in `to_record` (error.rs:415-422) e persistito, ma non è leggibile da
nessun chiamante del crate. Il timestamp dell'errore è anch'esso non leggibile. Chi legge il
journal per la TUI o per il recovery perde il codice OS (es. `Input/output error (os error 5)`),
che resta solo dentro il testo di `detail`.

**Correzione.** Aggiungere `at()` e `os_code()` a `TxnErrorRecord`, o campo strutturato per il codice.

---

### #7 — HIGH — `crates/gtnh-core/src/app/error.rs:104-108` (`SafeUrl::new`)

**Problema.** `SafeUrl` rimuove solo query string e frammento. Lo schema, l'userinfo
(`user:password@`) e l'host restano. Il tipo è dichiarato "può finire in log, messaggi e journal",
quindi la promessa è falsa per le URL con credenziali. Questo è un finding di sicurezza: passare
a teammate **security**.

**Scenario (verificato).** `SafeUrl::new("https://user:s3cret@example.org/a/b?token=x")` →
`"https://user:s3cret@example.org/a/b"`. La password resta nel `Display`, quindi in
`HttpError::Connect { url }` e nel `detail` del journal.

**Correzione.** Rimuovere l'userinfo (tutto fino a `@` dopo `://`), oppure accettare solo URL
con host e path. Aggiungere un test di regressione.

---

### #8 — LOW — `crates/gtnh-domain/src/txn/journal.rs:410-418` (`covering_snapshot`)

**Problema (verificato per lettura, non con test).** `find` restituisce il primo snapshot non
`Undone` che copre il percorso. Se quel primo snapshot è ancora `Intent` e un secondo snapshot
coprente è `Done`, la verifica in `check_status_change` e `validate_op_against_state` rifiuta
un'operazione valida (falso rifiuto, non falsa accettazione).

**Correzione.** Considerare il primo snapshot coprente `Done`, oppure `any` su tutti gli
snapshot coprenti non `Undone`.

---

### #9 — MEDIUM — `crates/gtnh-domain/src/txn/journal.rs:247` e `:526-539` (fiducia in `pre.to()`)

**Problema (verificato per lettura).** La protezione dello snapshot scatta solo se `pre.to() != Absent`.
`PreState` è fornito dal chiamante e non viene verificato dal journal. Un chiamante che osserva
erroneamente `Absent` su un percorso occupato fa passare un'`Apply` non coperta, sia in `push_op`
sia in `validate`. Il journal non può rilevare l'errore, perché si fida della prima osservazione.

**Correzione.** Documentare il contratto. Nel core, rilevare gli errori di osservazione
(`Observed` deve essere ottenuto con `symlink_metadata` e un errore di metadata non può diventare
`Absent`). Verificare nel core che `Absent` derivi da `NotFound` esplicito, non da un errore
ignorato.

---

### #10 — MEDIUM — `crates/gtnh-domain/src/plan.rs:207-212` (`with_downgrade`)

**Problema (verificato per lettura).** Il downgrade è rilevato solo tra due `Release`. Il match
`_ => false` ignora le transizioni `Release → Nightly` e `Nightly → Release` e il confronto tra
nightly. Un piano che porta un'istanza `Release` a una nightly più vecchia non riceve
`PlanWarning::Downgrade` (F43).

**Correzione.** Gestire esplicitamente i casi misti, oppure restituire un errore di tipo "confronto
non definito" invece di `false`.

---

### #11 — LOW — `crates/gtnh-domain/src/txn/journal.rs:483` e `:313-315` (fallback e overflow)

**Problema.** `u64::try_from(index).map_or(u64::MAX, |i| i + 1)` maschera un errore di conversione
con un valore sentinella. `next_seq` usa `o.seq() + 1`, che può andare in overflow in release
(wrap a 0) su un journal con `seq == u64::MAX`, anche se la validazione dovrebbe già scartarlo.

**Correzione.** `u64::try_from(index).ok().and_then(|i| i.checked_add(1))` con errore esplicito
`invalid("numeri di sequenza non consecutivi")`. Usare `checked_add` in `next_seq`.

---

### #12 — LOW — `crates/gtnh-domain/src/instance.rs:247` (`filter_map(|p| RelPath::parse(p).ok())`)

**Problema.** Le voci non valide in `CLIENT_PRESERVE`/`SERVER_PRESERVE` vengono scartate in silenzio.
Il commento dice che un test sui conteggi (10/20) le intercetterebbe, ma la funzione in sé non
segnala nulla.

**Correzione.** Costruire le costanti con `expect` in un test dedicato, o usare un
`debug_assert!`, oppure validare le costanti una volta sola e restituire `Result`.

---

### #13 — LOW — `crates/gtnh-core/src/app/error.rs:379-394` (`to_user`)

**Problema (per lettura).** Il campo `recoverable` è impostato a `is_retryable()`. Sono due
concetti diversi: "ritentabile automaticamente" e "recuperabile dall'utente" (es. `RollingBack`
con `RollbackError`, `IdentityMismatch` con conferma). Un `IdentityMismatch` ha un hint che parla
di azione dell'utente ma `recoverable = false`. Questo confonde la TUI.

**Correzione.** Separare `retryable` e `recoverable`, o rinominare il campo.

---

## Non segnalati (fuori perimetro o corretti)

- Assenza di motore, I/O, HTTP: escluso come da contesto.
- `UserFacingError` e `TxnError::Op` mantengono la catena (`#[source]`, `error_chain`): corretto.
- `Journal::transition` su `Abort` da `Applying` non registra l'errore: è compito del core (M3/M4),
  da ricordare nel gate di M3.
- `PlanWarning` e `ConfirmationKind` sono coerenti con U2/U5/D4; `approve` per l'interattivo
  mantiene lo snapshot senza conferma come da U5.

## Finding per il lead

- #7 (SafeUrl, userinfo) è di competenza di **security**: `failure-hunter` non ha accesso a
  SendMessage in questa sessione, quindi va inoltrato dal lead.
- #1–#4 vanno coordinati con **test-analyzer**: i probe sono in `tests/zz_probe.rs`, da trasformare
  in test di regressione.
