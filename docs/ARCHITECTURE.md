# Architettura

Riscrittura in Rust di GTNH Updater v0.5.2-beta (PowerShell). Decisioni e motivazioni: `docs/adr/`.
Design completo di M2: `docs/design/M2-design.md`.

## Prima: l'originale PowerShell

18 file `.ps1` (15.173 righe) caricati con dot-source nello stesso scope `$script:`: nessun confine tra
moduli, stato globale mutabile (R13). Gli snapshot e i rollback non sono transazionali (R1–R6, R15).

## Dopo: workspace a tre crate

```mermaid
flowchart LR
  tui[gtnh-tui<br/>binario gtnh-updater] -->|Command| core[gtnh-core<br/>pub mod app]
  core -->|Event| tui
  core --> domain[gtnh-domain<br/>tipi puri]
```

| Crate | Responsabilità | Dipendenze ammesse (M2) |
|---|---|---|
| `gtnh-domain` | Newtype validati, versioni, istanze, profili, manifest, piano e approvazione, tipi e regole della transazione. Nessun I/O, nessun runtime, nessun orologio | `serde`, `thiserror`, `hex`, `uuid` (senza generazione) |
| `gtnh-core` | Application layer (`app`), servizi e infrastruttura. Unica API pubblica: `gtnh_core::app` | `gtnh-domain`, `thiserror` (altre dalla milestone che le usa) |
| `gtnh-tui` | Interfaccia: in M2 stampa solo la versione; TUI ratatui in M7 | `gtnh-core` |

### Regole (verificate in CI da `ci/arch-check.sh`)

- `gtnh-domain` ha esattamente le dipendenze dirette elencate sopra.
- `gtnh-core` non dipende da `ratatui` né da `crossterm`, su nessuna piattaforma target.
- `gtnh-tui` non dipende direttamente da `gtnh-domain`: usa i re-export di `gtnh_core::app`.
- `unsafe` vietato; `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `dbg!` vietati fuori dai test.

### Confini

- **Domain**: ogni tipo valida i propri invarianti nel costruttore, anche in deserializzazione
  (`serde(try_from)`). Le modifiche restituiscono valori nuovi. Il tempo (`Timestamp`) e gli UUID
  arrivano dal core.
- **Core → UI**: `Command` in ingresso, `Event` in uscita. Gli errori arrivano alla UI come
  `UserFacingError` (categoria, codice stabile, messaggio, suggerimento, flag `retryable` e `recoverable`).
  `Command`, `Event`, `IdentityCheck` e `ProgressPhase` sono `#[non_exhaustive]`: la UI ha un braccio `_`
  nei `match`. `FsOp`, `VersionChoice`, `PlanId` e `OpId` non sono marcati (ADR 0002).
- **Porte**: esiste solo il trait `Fs` (sincrono), per la fault injection del motore transazionale (M4).
  HTTP si testa con `wiremock` contro il client reale; il tempo è un parametro.

### Concorrenza (dalla M3)

Runtime tokio nel core per la rete; motore transazionale sincrono eseguito in `spawn_blocking`, senza
`await` tra la registrazione dell'Intent e l'operazione; TUI sincrona che legge gli eventi con `try_recv`.
Un solo update alla volta: lock di processo fail-closed e comandi serializzati.

### Stato su disco

| Dato | Formato | Dove |
|---|---|---|
| Config e profili | TOML con `schema_version` | directory di piattaforma, oppure accanto all'eseguibile se c'è il file `portable` (D1) |
| Cronologia | JSON | come sopra |
| Marker dell'istanza | JSON (`instance_id` UUID) | `<radice>/.gtnh-updater/instance.json` |
| Journal, snapshot, staging, baseline | JSON + file | `<radice>/.gtnh-updater/txn/<TxnId>/` |

La config della v0.5 è ignorata (D3): si riparte dal setup wizard.

## Errori

Un enum per area (`FsError`, `HttpError`, `IntegrityError`, `TxnError`, `RecoveryError`, `ConfigError`,
`PlatformError`), tutti `#[non_exhaustive]`, aggregati in `CoreError`. `DomainError` è esaustivo e confluisce
in `CoreError::Domain`. Ogni errore ha un codice `area.dettaglio` stabile:

| Area | Codici |
|---|---|
| Dominio | `domain.validation`, `domain.unprotected_op`, `domain.reserved_path`, `domain.invalid_plan`, `domain.plan_not_approvable`, `domain.invalid_transition`, `domain.invalid_journal` |
| Filesystem | `fs.io`, `fs.cross_device`, `fs.sharing_violation`, `fs.disk_full` |
| Rete | `http.timeout`, `http.status`, `http.connect`, `http.html_instead_of_binary`, `http.body` |
| Integrità | `integrity.mismatch`, `integrity.hash_unavailable` |
| Transazione | `txn.journal`, `txn.op`, `txn.locked` |
| Recovery | `recovery.identity_mismatch`, `recovery.conflict`, `recovery.missing_data` |
| Config | `config.parse`, `config.schema`, `config.unsupported_schema_version`, `config.io` |
| Piattaforma | `platform.instance_running`, `platform.insufficient_space`, `platform.lock_held`, `platform.unsupported` |

`UserFacingError` ha due flag: `retryable` (il core riprova da solo) e `recoverable` (l'utente può agire
per proseguire). Ogni errore `retryable` è anche `recoverable`. Le regole per area sono in ADR 0009.
Gli errori di una transazione finiscono nel journal come `TxnErrorRecord` con codice, fase, operazione,
catena completa delle cause e codice del sistema operativo.

## Comandi

```bash
cargo build
cargo test --workspace
cargo test -p gtnh-domain --test txn             # un file di test
cargo test -p gtnh-domain --test txn commit      # test il cui nome contiene "commit"
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo deny check
bash ci/arch-check.sh && bash ci/toolchain-check.sh
cargo llvm-cov -p gtnh-domain --fail-under-lines 80
```
