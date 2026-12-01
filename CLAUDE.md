# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Stato del progetto

Riscrittura in Rust di **GTNH Updater v0.5.2-beta** (PowerShell 7, ~15k righe), il cui sorgente di riferimento
è in `../GTNH-Updater-main` (fuori da questo repo, sola lettura).

Per ora il repo contiene solo `README.md` e `ROADMAP.md`: **non c'è ancora codice Rust**. `ROADMAP.md` è la
fonte di verità per architettura, decisioni (D1–D12, U1–U9), difetti dell'originale (R1–R14), matrice delle
funzionalità (F01–F54) e milestone. Le decisioni datate in §5 prevalgono sul resto del documento.

- Il progetto viene ricreato da zero: i deliverable di M1 citati in `ROADMAP.md` (`docs/*.md`, `fixtures/`)
  **non esistono** in questo repo. Non darli per presenti e non cercarli; le decisioni U1–U9 valgono come
  riportate in ROADMAP §5.
- Prossimo passo: **M2**, prima la specifica di design (da far approvare), poi piano e codice.
- Nessuna milestone parte finché la precedente non ha superato il suo **gate** (ROADMAP §6).
- U9: la CI si ottiene con push del solo branch di milestone e PR in **bozza** verso `main`, mai merge.

## Comandi (previsti, da M2 in poi)

Toolchain fissata in `rust-toolchain.toml`: edition 2024, MSRV 1.99.1 (D12).

```bash
cargo build
cargo test                          # tutto il workspace
cargo test -p gtnh-domain <nome>    # singolo test in un crate
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo deny check                    # licenze e advisory
```

CI bloccante su Windows, Linux e macOS (D9). Lint di workspace: niente `unwrap`/`expect` fuori dai test.
Il progetto deve restare compilabile e con test verdi a ogni merge.

## Architettura (to-be, ROADMAP §3)

Workspace Cargo a 3 crate, con dipendenze `tui → core → domain` imposte dal compilatore:

- `crates/gtnh-domain`: tipi puri con invarianti e costruttori validati (newtype `RelPath`, `ModId`,
  `Sha256`, `Sha1`, `GtnhVersion`). Solo `serde`, `thiserror`, `semver`: niente tokio, reqwest o filesystem.
- `crates/gtnh-core`: `app/` (casi d'uso, `Command` in ingresso, `ProgressEvent` in uscita), `services/`
  (detection, stable, nightly, mod_sync, preservation, config_patcher, verification, …), `infra/`
  (network, fs, archive, cache, config, lock, txn, log, platform). Non deve dipendere da `ratatui`
  (verificato in CI con `cargo tree`).
- `crates/gtnh-tui`: binario ratatui + crossterm. Non tocca mai il filesystem: parla solo con `gtnh-core::app`.

Trait di porta (`Http`, `Fs`, `Clock`) solo dove servono implementazioni diverse nei test (es. `Fs` con
fault injection in M4).

### Modello transazionale (il punto critico)

Ogni modifica distruttiva all'istanza GTNH passa dal Transaction Engine (`core::infra::txn`):

- Journal `txn.json` scritto in modo atomico con fsync, nella directory di transazione sullo **stesso
  filesystem dell'istanza**; ogni operazione registrata come `Intent` prima di eseguirla, `Done` dopo.
- Stati `Created → Preparing → Prepared → Applying → Committed` (+ `RollingBack → RolledBack`, `Failed`),
  transizioni validate dal tipo.
- Snapshot **prima** di ogni modifica, con ambito calcolato dal piano (non da un elenco fisso). Se lo
  snapshot fallisce si annulla e si interrompe: non esiste "continua senza snapshot".
- Rollback idempotente (ripercorre il journal al contrario controllando lo stato reale). Lo snapshot
  precedente si elimina solo dopo il commit del nuovo.
- All'avvio un journal non `Committed` blocca tutto finché l'utente non sceglie *Riprendi rollback* o
  *Ispeziona*.
- Cross-filesystem: copia + fsync + verifica + delete, marcato `non_atomic`. L'update è recuperabile, non
  atomico: non dichiararlo atomico.

La pipeline Release è a fasi tipizzate (`Discovery → … → [Approval] → Prepare → Snapshot → Apply → … →
Commit`): ogni fase consuma il tipo prodotto dalla precedente, così `Apply` richiede un `ApprovedPlan`.

## Vincoli da non violare

- Ogni difetto R1–R13 dell'originale diventa un test di regressione: non riprodurre quei comportamenti
  (lock fail-open, "forza anche se l'istanza è in esecuzione", cancella-poi-copia nel rollback, ecc.).
- Integrità (D4, U1, U2): ZIP senza `.sha256` → installato con avviso visibile e nel log; hash presente ma
  errato → blocco sempre; errore di rete o 5xx sull'hash → retry, poi blocco. `.sha1` Maven 404 → avviso
  e conferma esplicita.
- Estrazione ZIP solo con `enclosed_name()`, symlink rifiutati. Lock con `std::fs::File::try_lock`, fail-closed.
- Stato in directory di piattaforma (`directories`); modalità portable solo se accanto all'eseguibile c'è
  un file `portable` (D1).
- La config legacy dell'originale viene ignorata, si riparte dal setup wizard (D3), che deve far dichiarare
  le mod custom prima del primo aggiornamento.
- Canali: `Channel { Release, Daily, Experimental }` + `ReleaseKind { Stable, Beta, Rc }` (D2).
- Senza TTY e senza i flag CLI espliciti di approvazione, un aggiornamento che richiede conferma viene
  annullato e lo snapshot conservato (U8).
- Ogni dipendenza dello stack (ROADMAP §3.2) va confermata quando viene introdotta.
