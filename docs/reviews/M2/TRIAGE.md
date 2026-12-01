# Triage della revisione di M2

Base: commit `7342913` (branch `m2-architecture`). Quattro revisioni indipendenti, ciascuna su un proprio branch:

| Report | Revisore (agente ECC) | Branch |
|---|---|---|
| [rust-review.md](rust-review.md) | `ecc:rust-reviewer` | `review/rust-review` |
| [security.md](security.md) | `ecc:security-reviewer` | `review/security` |
| [failure-hunter.md](failure-hunter.md) | `ecc:silent-failure-hunter` | `review/failure-hunter` |
| [test-analyzer.md](test-analyzer.md) | `ecc:pr-test-analyzer` | `review/test-analyzer` |

Nessun finding CRITICAL. Dopo la deduplica restano **7 difetti HIGH**. Le voci H1–H3 del test-analyzer sono test
mancanti, non difetti separati.

Sigle delle fonti: RR = rust-review, SEC = security, FH = failure-hunter, TA = test-analyzer.

## Destinazione

- **fase 1**: correzione su branch isolati, uno per area di file:
  - `fix/m2-journal`: `txn/*`
  - `fix/m2-core`: `gtnh-core`, `gtnh-tui`
  - `fix/m2-ids`: `ids/*`
  - `fix/m2-domain-misc`: piano, cronologia, mod, istanze
- **fase 2**: refactor dopo il merge della fase 1, perché tocca quasi tutti i file del dominio.
- **M3** o **M4**: rinviata alla milestone indicata e registrata nel ROADMAP §10.
- **decisione utente**: scelta presa dall'utente il 2026-12-01.

## HIGH

| ID | Difetto | Fonti | Destinazione |
|---|---|---|---|
| H-1 | La cronologia degli stati non viene rivalidata transizione per transizione: un journal `[created, committed]` è accettato | FH#1, SEC F12, TA §3 e H1 | fase 1, journal |
| H-2 | `TxnErrorRecord` si deserializza senza `try_from`: accetta `kind` vuoto | RR#1, FH#2 | fase 1, journal |
| H-3 | Gli `errors` del journal non vengono validati: `op_seq` inesistente, `state` incoerente | FH#3 | fase 1, journal |
| H-4 | In lettura un'op di Purge è accettata con lo snapshot precedente `Retained` (viola U5) | FH#4 | fase 1, journal |
| H-5 | `SafeUrl` conserva `user:password@` | SEC F1, FH#7 | fase 1, core |
| H-6 | Mancano nomi riservati di Windows: `COM0`, `COM¹²³`, `LPT¹²³`, `CONIN$`, `CONOUT$`, `CON .txt` | SEC F2 | fase 1, ids |
| H-7 | Nomi corti 8.3 (`GTNH-U~1`) che puntano a `.gtnh-updater` | SEC F3 | **decisione utente**: fase 1, ids, con rifiuto conservativo; più verifica del path risolto in M4 |

## MEDIUM

| ID | Difetto | Fonti | Destinazione |
|---|---|---|---|
| M-1 | `HistoryEntry`: `channel` e `unverified` non vengono rivalidati in lettura | RR#2 | fase 1, domain-misc |
| M-2 | Campi `pub` e tipi senza `try_from` (`ManifestEntry`, `StateChange`, `JournalOp`) | RR#3 | fase 1, journal |
| M-3 | Ogni mutazione del journal copia i `Vec` (O(n²)) | RR#4 | fase 1, journal |
| M-4 | Il controllo di copertura dello snapshot è duplicato in tre punti | RR#5 | fase 1, journal |
| M-5 | Catch-all `_` su coppie di enum (`journal.rs`, `state.rs`, `with_downgrade`) | RR#6 | fase 1, journal e domain-misc |
| M-6 | Motivi d'errore come `&'static str` | RR#7 | **decisione utente**: fase 2 |
| M-7 | Manca `#[must_use]` sui `with_*` | RR#8 | fase 1, domain-misc |
| M-8 | `ModMetadata::new` scarta la causa dell'errore di `FileName` | RR#9 | fase 1, domain-misc |
| M-9 | Il journal si fida di `pre` per le destinazioni assenti | SEC F4, FH#9 | **M3/M4**: il core osserva la destinazione prima dell'Intent e al recovery. Il contratto è documentato |
| M-10 | `.gtnh-updater` è riservato solo come primo segmento | SEC F5 | **decisione utente**: si conferma M2-A (solo alla radice); si corregge il testo di `journal.rs` e del CLAUDE.md |
| M-11 | È accettato il Purge dello snapshot della transazione stessa | SEC F6 | fase 1, journal |
| M-12 | Nessuna normalizzazione Unicode (NFC e NFD) | SEC F7 | **decisione utente**: M3 |
| M-13 | Tutti i `DomainError` diventano `domain.rule` | FH#5 | fase 1, core (codice stabile per variante, ADR 0009) |
| M-14 | `TxnErrorRecord` non ha getter per `at` e `os_code` | FH#6 | fase 1, journal |
| M-15 | Il downgrade non viene rilevato tra canali diversi | FH#10 | **decisione utente**: fase 1, domain-misc (`PlanWarning::ChannelSwitch`) |

## LOW

| ID | Difetto | Fonti | Destinazione |
|---|---|---|---|
| L-1 | `filter_map(...ok())` sulle costanti da preservare | RR#10, FH#12 | fase 1, domain-misc |
| L-2 | `PlanId::new`/`OpId::new` pubblici e `ProfileDraft` con campi `pub` | RR#11 | **M3**: gli ID li emette il `Core`, che arriva in M3. Oggi un test di integrazione costruisce `PlanId` |
| L-3 | Clonazioni evitabili nel confronto dei mod | RR#12 | fase 1, domain-misc |
| L-4 | `from_bytes` alloca solo per un messaggio d'errore | RR#13 | fase 1, ids |
| L-5 | Sentinella `u64::MAX` e `seq + 1` senza `checked_add` | RR#14, FH#11 | fase 1, journal |
| L-6 | Enum pubblici senza `#[non_exhaustive]` | RR#15 | **decisione utente**: fase 1, core |
| L-7 | `covering_snapshot` prende il primo snapshot coprente anche se è `Intent` | FH#8 | fase 1, journal |
| L-8 | `recoverable` coincide con `is_retryable()` | FH#13 | **decisione utente**: fase 1, core (`retryable` separato) |
| L-9 | Nessun limite di lunghezza | SEC F8 | **decisione utente**: fase 1, ids (255 byte per segmento, 4096 per percorso) |
| L-10 | Accettati caratteri invisibili e fullwidth | SEC F9 | **decisione utente**: M3, insieme a M-12 |
| L-11 | Caratteri di controllo in `SafeUrl` | SEC F10 | fase 1, core |
| L-12 | `FileName` accetta `.gtnh-updater` | SEC F11 | fase 1, ids |

## Test mancanti (test-analyzer)

| ID | Test | Destinazione |
|---|---|---|
| TA-H1 | Rifiuto di una cronologia forgiata | fase 1, journal (con H-1) |
| TA-H2 | In lettura, Delete prima del commit rifiutato | fase 1, journal |
| TA-H3 | In lettura, apply con snapshot non `Done` rifiutato | fase 1, journal |
| TA-M1 | Round-trip proptest del journal su tutte le fasi | fase 1, journal |
| TA-M2 | Transitività dell'ordinamento di `GtnhVersion` | dopo il merge della fase 1 |
| TA-M3 | Apply o Write verso `.gtnh-updater` | fase 1, journal |
| TA-M4 | Protezione per segmento, non per prefisso (`mods-old`) | fase 1, journal |
| TA-M5 | Timestamp della cronologia non decrescenti | fase 1, journal (dopo una sonda) |
| TA-L1 | Asserire la variante in `failed_journal_cannot_contain_instance_ops` | fase 1, journal |
| TA-L2 | `kind` composto da soli spazi | fase 1, journal |
| TA-L3 | Getter non testati (`TxnErrorRecord`, `UpdateResult`) | fase 1, journal; per `UpdateResult`, dopo il merge della fase 1 |

## Raccomandazioni per M3 e M4 (non sono difetti di M2)

Sono registrate nel ROADMAP §10 e nei gate di M3 e M4.

1. **Symlink, junction e reparse point.** Va verificato che il padre canonico resti sotto la radice prima di ogni operazione (SEC, raccomandazione 1).
2. **Contenimento dopo la join.** `root.join(rel)` deve restare sotto il prefisso canonico (SEC, raccomandazione 2).
3. **Osservazione prima dell'Intent e al recovery.** È la conseguenza di M-9 (SEC, raccomandazione 3; FH#9).
4. **Redazione dei log.** Ogni URL passa da `SafeUrl`. Serve anche un test che fallisca quando si formatta un URL non sanificato (SEC, raccomandazione 4).
5. **Verifica su Windows.** H-6 e H-7 vanno rieseguiti sul runner Windows della CI (SEC, raccomandazione 7). Per H-7 serve anche `GetFinalPathNameByHandle` in M4.
6. **`Journal::transition(Abort)` da `Applying`.** Questa transizione non registra l'errore: lo deve fare il core (FH, nota finale).

## Revisione finale delle correzioni

Revisore: `ecc:rust-reviewer`, sul delta `7342913..b3f6001`. Sei dei sette HIGH risultano chiusi; H-5 è chiuso
solo in parte. La revisione ha trovato anche sette difetti nuovi (F1–F7):

| ID | Severità | Difetto | Esito |
|---|---|---|---|
| F1 | HIGH | In lettura un apply `Intent` che sovrascrive un percorso non coperto viene accettato | corretto in `9ca714b`: regola unica per stato in `journal/coverage.rs` |
| F2 | HIGH | Un mutatore accetta l'annullamento di uno snapshot prima dell'apply che protegge; il journal risultante non si rilegge | corretto in `9ca714b`. Un proptest verifica che i mutatori non producano journal rifiutati da `validate` |
| F3 | MEDIUM | Con una password contenente `/` non codificato, `SafeUrl` non toglie le credenziali (H-5 parziale) | corretto in `581a2d0`: redazione fail-closed fino all'ultimo `@` |
| F4 | MEDIUM | Braccio `_` in `is_retryable` e `os_code` | corretto in `581a2d0` |
| F5 | LOW | `HistoryEntry.unverified` non viene rivalidato in lettura | limite accettato, registrato nel ROADMAP §10 |
| F6 | LOW | `COM0` riservato e `LPT0` no | verificato sulla fonte Microsoft: coerente, commento aggiornato in `581a2d0` |
| F7 | LOW | Falsi positivi della regola 8.3 (`backup~1.cfg`) | costo accettato dall'utente con la decisione su F3 |
