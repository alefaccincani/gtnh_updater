# Analisi dei test di M2 (commit 7342913)

Ambito: `crates/gtnh-domain/tests/*.rs`, `crates/gtnh-core/tests/*.rs`, codice in `crates/*/src/**`.
Verifiche eseguite: `cargo test --workspace` (tutti verdi), `cargo llvm-cov -p gtnh-domain --summary-only`,
probe temporanei in `crates/gtnh-domain/tests/txn.rs` (ripristinato dopo ogni probe, nessun probe committato).

## 1. Stato del gate

| # | Punto del gate | Stato | Prova |
|---|---|---|---|
| 1 | Test per ogni invariante dei tipi, casi validi e invalidi | Coperto (lacune minori) | `ids.rs` (`rel_path_*`, `mod_id_rules`, `file_name_is_single_valid_segment`, `profile_name_rules`), `hash_ids_time.rs` (`hashes_reject_wrong_length_and_non_hex`, `uuid_ids_parse_and_reject_nil`), `version.rs` (`rejects_non_versions`), `instance_profile.rs` (`profile_serde_rejects_overlapping_mod_sets`), `manifest.rs` (`manifest_rejects_duplicate_ids`), `plan.rs` (`headless_approval_needs_a_flag_for_every_confirmation`), `txn.rs` (punto 4). Lacune: accessor di `TxnErrorRecord` non testati; nessun test per `kind` di soli spazi (il codice usa `trim`). |
| 2 | Proptest: RelPath, ordinamento GtnhVersion, round-trip hash, round-trip serde Journal | Parziale (3 su 4 coperti) | RelPath: `ids.rs::props` (round-trip, mai `..`, parse non panica). GtnhVersion: `version.rs::props` (round-trip, coerenza uguaglianza/ordinamento, antisimmetria, prerelease < release). **Manca la transitività.** Hash: `hash_ids_time.rs::proptest` (sha256, sha1). Journal: `txn.rs::props::journal_with_many_snapshot_ops_roundtrips` genera **solo** `Move` di fase Snapshot. Apply, Write, Delete, Purge, CopyThenDelete, errori e baseline non entrano nel round-trip. |
| 3 | `TxnState::transition` su tutte le coppie | Coperto | `txn.rs::transition_table_is_exhaustive` (8 stati x 7 eventi, confronto con oracolo `expected`), `random_event_sequences_follow_the_table` (proptest), `failed_is_reachable_only_before_applying`, `terminal_and_blocking_states`. |
| 4 | Validazione journal: apply non protetto, Delete prima del commit, path sotto `.gtnh-updater`, Failed con operazioni | Coperto in scrittura (`push_op`/`mark`); **in lettura (deserializzazione) verificato con probe ma senza test**; un bug nella cronologia (sez. 3) | Vedi sotto. |
| 5 | Copertura gtnh-domain >= 80% come comportamento | Soglia rispettata; copertura di comportamento buona sul journal, debole su accessor | `cargo llvm-cov`: linee 89,70%, regioni 90,47%, funzioni 85,55%. Vedi sezione 2. |

### Dettaglio punto 4

- **Apply non protetto (scrittura): coperto.** `txn.rs::apply_over_existing_content_needs_an_earlier_snapshot` (Move e Write su path esistente senza snapshot → `UnprotectedOp`; path nuovo accettato). `apply_done_requires_its_snapshot_done` (Done prima dello snapshot Done → rifiutato).
- **Delete prima del commit (scrittura): coperto.** `txn.rs::delete_only_after_terminal_states` (Cleanup di `staging` in `Applying` e Purge prima del commit rifiutati), `purge_requires_previous_snapshot_marked_pending`, `purge_of_previous_snapshot_after_commit`.
- **Stesse regole in lettura: non testate, ma verificate con probe.** Un journal JSON con `ops` alterati e rivalidati da `serde_json::from_value::<Journal>`:
  - (control) journal valido: accettato;
  - op di snapshot con `status: intent` e apply `done` su `mods` esistente → rifiutato (`operazione su \`mods\` non protetta dallo snapshot`);
  - op `Delete` di `staging` (Cleanup) aggiunta a un journal `Applying` → rifiutata (`cancellazione definitiva fuori da uno stato terminale`).
  Il comportamento è corretto, ma nessun test della suite lo asserisce: i rami corrispondenti in `validate` / `validate_op_against_state` (righe 480, 518-537 circa) non sono mai eseguiti dai test.
- **Path sotto `.gtnh-updater`: coperto in parte.** Coperti: snapshot verso `.gtnh-updater` non previsto (`reserved_src`, `other_txn`), baseline fuori dalla propria txn dir (`baseline_lives_in_own_txn_dir`), cleanup di `snapshot` rifiutato (`cleanup_of_staging_and_tmp_allowed_in_any_terminal_state`). Probe: Cleanup `Delete` di `txn_dir(PREV)` (altra txn) in `Failed` → rifiutato (`il cleanup riguarda solo staging/ e tmp/`). Nota di design: `RelPath` accetta `.gtnh-updater` come percorso (`is_reserved()` lo segnala, testato in `ids.rs::rel_path_reserved_tool_dir_is_case_insensitive`); il journal applica il controllo su Apply `Move`/`Write` tramite `reserved(...)`. Quel ramo però non ha test (vedi M3).
- **Failed con operazioni: coperto ma debole.** `txn.rs::failed_journal_cannot_contain_instance_ops` fa un tamper JSON (`"applying"` → `"failed"`) e asserisce solo `is_err()`. Probe: il rifiuto avviene per il motivo giusto (`operazione sull'istanza incoerente con lo stato`).

## 2. Copertura (cargo llvm-cov, gtnh-domain)

| File | Linee | Funzioni | Nota |
|---|---|---|---|
| txn/journal.rs | 86,32% | 83,93% | Righe scoperte concentrate nella rivalidazione in lettura (cronologia, `validate_op_against_state` per Committed/RolledBack/RollingBack) e in accessor (`txn_id`, `root`, `kind`, `plan_digest`, `state_history`). |
| txn/error_record.rs | 61,54% | 16,67% | Accessor non testati (`state`, `phase`, `op_seq`, `kind`, `detail`). |
| result.rs | 82,35% | 62,50% | Accessor `txn_id`, `outcome`, `warnings` non testati. |
| plan.rs | 85,35% | 73,08% | Accessor di `UpdatePlan` / `ApprovedPlan` non testati. |
| instance.rs | 88,54% | 81,25% | Funzioni minori non esercitate. |

La soglia dell'80% è rispettata. Molte righe scoperte sono accessor triviali; i rami di sicurezza del journal sono coperti in scrittura ma non in lettura.

## 3. BUG nel codice (da segnalare a rust-review / security)

**[HIGH] La cronologia degli stati non è validata transizione per transizione.**
In `crates/gtnh-domain/src/txn/journal.rs`, `validate` (riga ~475) verifica solo che il primo elemento di `state_history` sia `Created` e che l'ultimo coincida con `state`. Le transizioni intermedie non passano dalla tabella di `TxnState::transition`.

Probe confermato: partendo da `journal()` si sostituisce il JSON con `state: committed` e `state_history: [created, committed]`. Risultato: **accettato** da `serde_json::from_str::<Journal>`. Un journal che salta `Preparing`, `Prepared` e `Applying` passa la rivalidazione, contro quanto scrive `docs/TRANSACTION_MODEL.md` (rivalidazione a ogni lettura).

Impatto potenziale: un journal forgiato in `committed` può contenere op di `Purge` sullo snapshot precedente, valide per lo stato `Committed`. Il recovery potrebbe quindi cancellare lo snapshot di rollback senza che il commit sia mai avvenuto. È un'ipotesi di impatto da confermare nel motore (M3/M4), non un exploit verificato. Il test `transition_table_is_exhaustive` non lo copre, perché testa solo `transition()` in memoria.

Fix suggerito: verificare ogni coppia consecutiva della cronologia contro la tabella di transizione (senza duplicarla) e aggiungere il test H1.

## 4. Test mancanti, per rischio

Il tool SendMessage non è disponibile in questa sessione: il bug della sezione 3 va comunicato dal lead ai teammate competenti. Questo report è l'unico canale di consegna.

### HIGH

**H1. Cronologia forgiata rifiutata (bug confermato).**
- Comportamento: deserializzazione di un journal con `state_history` che salta stati.
- Perché conta: è l'invariante della macchina a stati alla frontiera di lettura da disco.
- Abbozzo: `forged_history_skipping_states_is_rejected`, costruisce `journal()`, sostituisce la cronologia con `[created, committed]` e stato `committed`, asserisce `is_err()`. Variante con `[created, applying]` per verificare che il controllo guardi ogni coppia.

**H2. Rivalidazione in lettura: Delete prima del commit rifiutato.**
- Comportamento: JSON con op `Cleanup Delete` di `staging` aggiunta a un journal `Applying` → `from_value` fallisce con `InvalidJournal`.
- Perché conta: la cancellazione è irreversibile; oggi il comportamento è corretto ma non è protetto da nessun test.
- Abbozzo: `read_rejects_delete_before_commit` (serializza un journal `Applying` valido, inserisce l'op di Cleanup con `seq` successivo, asserisce `InvalidJournal`).

**H3. Rivalidazione in lettura: apply non protetto rifiutato.**
- Comportamento: JSON con op snapshot `intent` e apply `done` su path esistente → `UnprotectedOp`.
- Perché conta: stesso motivo di H2, ma sul percorso che l'apply usa per il recupero.
- Abbozzo: `read_rejects_apply_when_snapshot_not_done` (modifica `status` dell'op di snapshot in `"intent"` su un journal con `snapshot_mods` + `apply_mods` + `mark(Done)`, asserisce `UnprotectedOp`).

### MEDIUM

**M1. Round-trip serde del Journal su tutte le fasi.** `journal_with_many_snapshot_ops_roundtrips` genera solo `Move` di snapshot. Estendere a Apply, Write, Cleanup, CopyThenDelete, errori e baseline. Abbozzo: `journal_with_random_ops_roundtrips` con sequenze valide per fase, asserisce `serde_json` round-trip uguale.

**M2. Transitività dell'ordinamento GtnhVersion.** La proptest verifica coerenza e antisimmetria, non la transitività. Abbozzo: `ordering_is_transitive`, tre versioni generate, asserisce `a <= b && b <= c => a <= c`.

**M3. Apply o Write verso destinazione riservata.** Il ramo `reserved(to)` / `reserved(path)` in `check_op_shape` non è esercitato da alcun test. Abbozzo: `apply_cannot_target_tool_dir`, `Apply Move{from: own("staging/x"), to: rel(".gtnh-updater/x")}` → `ReservedPath`.

**M4. Protezione per segmento, non per prefisso (regressione).** Probe: `push_op` di un apply `Dir→Dir` su `mods-old` con snapshot Done di `mods` → `UnprotectedOp` (corretto); su `mods/x` → accettato (corretto). Il comportamento è giusto ma non è testato. Abbozzo: `snapshot_of_mods_does_not_protect_sibling_with_common_prefix`. Nota: `existed()` è `PreState(Dir, Absent)`, quindi il controllo di protezione è saltato per tutti i test che lo usano; per un apply su destinazione esistente serve `PreState(Dir, Dir)`.

**M5. Cronologia con timestamp non monotoni.** Non verificato se `validate` controlla `at`. Da confermare con probe prima di segnalare un bug. Abbozzo: `history_timestamps_must_not_decrease`.

### LOW

**L1. `failed_journal_cannot_contain_instance_ops` asserisce solo `is_err()`.** Asserire la variante `InvalidJournal` e il motivo, per distinguere il rifiuto voluto da altri errori di deserializzazione.

**L2. `TxnErrorRecord::new` con `kind` di soli spazi.** Il codice usa `trim()`, il test copre solo la stringa vuota. Abbozzo: `error_record_rejects_whitespace_only_kind` con `"   "`.

**L3. Accessor non testati** (`TxnErrorRecord::{state,phase,op_seq,kind,detail}`, `PlanResult::{txn_id,outcome,warnings}`). Copertura di comodo, rischio basso.

## 5. Osservazioni positive

- La tabella di transizione è verificata in modo esaustivo con un oracolo indipendente (`expected`), non con una copia dell'implementazione.
- I test d'errore usano variant specifiche (`UnprotectedOp`, `InvalidJournal`, `ReservedPath`, `InvalidTransition`) nella maggior parte dei casi.
- I nomi dei test descrivono il comportamento e i commenti citano le decisioni (M2-D, P-D3, U5).
- `journal_serde_roundtrip_revalidates` verifica `schema_version` alterato e `seq` non consecutivi.
- Nessun test flaky: nessun I/O, nessun orologio reale (`Timestamp` fisso in `at()`).
