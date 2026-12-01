# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Stato del progetto

Riscrittura in Rust di **GTNH Updater v0.5.2-beta** (PowerShell 7, 18 file, ~15k righe). Il sorgente di
riferimento è in `../GTNH-Updater-main` (fuori da questo repo, sola lettura, con grafo graphify locale).

- `ROADMAP.md`: fonte di verità per milestone, decisioni (D1–D12, U1–U9), difetti dell'originale (R1–R15) e
  matrice delle funzionalità (F01–F54). Le decisioni datate in §5 prevalgono sul resto; §10 registra le modifiche.
- `docs/design/M2-design.md`: design approvato di M2 (decisioni M2-A…E e proposte P-*), con le note di
  implementazione in fondo. `docs/ARCHITECTURE.md`, `docs/TRANSACTION_MODEL.md` e `docs/adr/` ne sono la sintesi.
- I deliverable di M1 (`docs/FEATURE_MATRIX.md`, `fixtures/`, …) **non esistono**: il progetto è stato ricreato
  da zero. Non cercarli.
- **M2** è implementata sul branch `m2-architecture`. Nessuna milestone parte finché la precedente non ha
  superato il suo gate (ROADMAP §6). U9 (aggiornata il 2026-12-01): ogni commit sul branch di milestone viene
  pushato subito, e il push avvia la CI. Niente PR, mai merge verso `main`.
- La revisione di M2 e il suo triage sono in `docs/reviews/M2/`.

## Comandi

Toolchain e MSRV fissati a 1.99.1 in `rust-toolchain.toml` (edition 2024, resolver 3).

```bash
cargo build
cargo test --workspace
cargo test -p gtnh-domain --test txn             # un file di test di integrazione
cargo test -p gtnh-domain --test txn commit      # solo i test il cui nome contiene "commit"
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo deny check
bash ci/arch-check.sh                            # regole di dipendenza tra crate
bash ci/toolchain-check.sh                       # toolchain = rust-version = 1.99.1
cargo llvm-cov -p gtnh-domain --fail-under-lines 80
```

La CI (`.github/workflows/ci.yml`) esegue fmt, clippy e test su Ubuntu, Windows e macOS, più deny, toolchain e
architettura.

## Architettura

Workspace a tre crate con dipendenze `gtnh-tui → gtnh-core → gtnh-domain`, verificate da `ci/arch-check.sh`:

- `gtnh-domain`: tipi puri. Dipendenze dirette ammesse **esattamente** `hex serde thiserror uuid`: aggiungerne una
  richiede di aggiornare `ci/arch-check.sh` e l'ADR 0011. Nessun I/O, orologio o generazione di UUID.
- `gtnh-core`: unica API pubblica `gtnh_core::app` (`Command`, `Event`, `StartOptions`, errori, re-export del
  dominio). `infra` è privato. Non deve dipendere da `ratatui`/`crossterm`. In M2 contiene solo tipi; `Core`
  (avvio, lock, recovery) arriva in M3.
- `gtnh-tui`: binario `gtnh-updater`. Non dipende direttamente da `gtnh-domain`: usa i re-export di `app`.

Convenzioni del dominio:

- Campi privati; costruttori fallibili (`parse`, `new`); `serde(try_from = …)` così anche la deserializzazione
  rivalida; le modifiche restituiscono valori nuovi (`with_*`, `declare_*`, `push_op`, `mark`).
- Errori: `ValidationError` per i singoli valori, `DomainError` per le regole tra valori.
- `RelPath` applica le stesse regole su tutte le piattaforme. `.gtnh-updater` è la directory riservata del tool
  (confronto case-insensitive). È riservata solo alla radice dell'istanza, cioè come primo segmento di un
  `RelPath` (M2-A, confermato nella revisione di M2). In un segmento più profondo, come `mods/.gtnh-updater`,
  è un nome qualsiasi.

### Modello transazionale (`gtnh-domain::txn`, motore in M4)

Dettagli in `docs/TRANSACTION_MODEL.md`. Punti che il codice deve rispettare:

- Directory di lavoro `<radice>/.gtnh-updater/txn/<TxnId UUID>/` (snapshot, staging, baseline, tmp); identità
  della radice = path canonico + `instance_id` del marker `instance.json` (U7).
- Stati: `Created → Preparing → Prepared → Applying → Committed`. `Abort` prima di `Applying` → `Failed`
  (istanza intatta, nessun rollback); durante `Applying` → `RollingBack`. Un errore nel rollback lascia
  `RollingBack` (recuperabile). Lo snapshot è la prima sotto-fase di `Applying`.
- Togliere dati dall'istanza = spostarli nello snapshot. `Delete` solo in stati terminali: Purge dello snapshot
  precedente dopo `Committed`, Cleanup di `staging/` e `tmp/` propri. Nessun completamento in avanti al recovery.
- Ogni mutatore del journal controlla le regole della parte che modifica, e la lettura riesegue la verifica
  completa (`validate`): il motore non può scrivere un journal che violi queste regole. I proptest di round-trip
  verificano che i journal costruiti con i mutatori superino `validate`.

## Test

- TDD: prima il test che fallisce, poi il codice.
- I test di integrazione stanno in `crates/<crate>/tests/`. Ogni file inizia con
  `#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]`: l'esenzione di `clippy.toml` copre solo
  `#[test]` e `#[cfg(test)]`, non le funzioni helper.
- Fixture reali in `crates/gtnh-domain/tests/data/` (es. le 42 versioni della version history ufficiale).

## Vincoli da non violare

- Ogni difetto R1–R15 dell'originale diventa un test di regressione: non riprodurre quei comportamenti.
- Integrità (D4, U1, U2): pack senza `.sha256` → avviso; hash errato → blocco; rete o 5xx sull'hash → retry poi
  blocco; `.sha1` Maven 404 → conferma esplicita. Senza TTY le conferme arrivano solo da flag CLI (U8).
- Config legacy della v0.5 ignorata (D3): nessuna importazione di config, profili, cronologia, mod custom,
  override o patch. Gli artefatti legacy si rilevano senza cancellarli.
- Le versioni GTNH non sono SemVer: usare `GtnhVersion`, mai il crate `semver`.
- Ogni nuova dipendenza va introdotta nella milestone che la usa e motivata (ADR 0011).
