# GTNH Updater — Roadmap della riscrittura in Rust

> Stato: **approvata** il 2026-11-30 (D1–D4 decise) · Bozza del 2026-11-28
> Revisione di coerenza del 2026-12-01: vedi §10 *Registro delle modifiche*
> Sorgente di riferimento: GTNH Updater **v0.5.2-beta** (PowerShell 7), in `../GTNH-Updater-main`
> Repository di destinazione: questo (`gtnh_updater`)

Questo documento pianifica la riscrittura per milestone. Si basa su una prima ricognizione del codice
PowerShell (inventario, flussi, operazioni distruttive). La Milestone 1 completerà l'analisi e produrrà la
documentazione formale. Nessuna milestone parte prima che la precedente abbia superato il suo **gate**.

---

## 1. Cosa stiamo riscrivendo

**15.173 righe** di PowerShell in 18 file (17 in `lib/` più `Update-GTNH.ps1`), tutti caricati con dot-source nello stesso scope `$script:`
(cioè nessun confine reale tra moduli).

| File | Righe | Responsabilità |
|---|---:|---|
| `lib/MenuSystem.ps1` | 3508 | Menu principale, impostazioni, profili, changelog, cronologia, self-update, version picker, main loop |
| `lib/NightlyEngine.ps1` | 3112 | Daily/Experimental: manifest DreamAssemblerXXL, diff delle mod, download paralleli da Maven, sync di config, snapshot e rollback, stato nightly |
| `lib/ConfigPatcher.ps1` | 1677 | Patch `.cfg`/`.properties` con supporto alle sezioni, browse, template, import/export, auto-rilevamento delle modifiche |
| `lib/StableEngine.ps1` | 1415 | Release (stable/beta/RC): download, staging, preview delle mod, installazione, rollback |
| `lib/BackupManager.ps1` | 926 | Backup ZIP completi, restore, retention, snapshot di rollback |
| `lib/NetworkApi.ps1` | 879 | HTTP, ETag di GitHub, scraping del sito GTNH, download con progresso, integrità, info self-update |
| `lib/SetupWizard.ps1` | 871 | Wizard al primo avvio (server/client/entrambi, Java, canale, secondo profilo) |
| `lib/Detection.ps1` | 624 | Rilevamento di Java, server (AMP, percorsi comuni), launcher (Prism/MultiMC/PolyMC/ATLauncher), versione installata |
| `lib/DisplayHelpers.ps1` | 562 | Output a colori, prompt, apertura cartelle, piano di aggiornamento |
| `lib/ConfigManager.ps1` | 407 | Config JSON (scrittura atomica tramite tmp+rename), repair, export/import, profili come file `gtnh-updater-config-<nome>.json` |
| `lib/CacheManager.ps1` | 311 | Cache dei download, pulizia all'avvio, pruning |
| `lib/Verification.ps1` | 265 | Verifiche post-update (directory, numero di mod, GregTech, duplicati, JAR vuoti) |
| `lib/FilePreservation.ps1` | 192 | Elenchi dei file da preservare per server e client, preserve/restore |
| `Update-GTNH.ps1` | 174 | Entry point, lock esclusivo, costanti globali, dot-source |
| `lib/Logging.ps1` | 100 | File di log con redazione dei dati personali (PII) |
| `lib/HistoryVersion.ps1` | 92 | Cronologia degli aggiornamenti, avviso di versione non corrispondente |
| `lib/CustomMods.ps1` | 57 | Normalizzazione del nome base delle mod |
| `lib/Version.ps1` | 1 | Versione del tool (`$script:UpdaterVersion`) |

**Fonti esterne usate** (tutte da verificare sulle fonti ufficiali in M1, come vuole la regola 12):

- `www.gtnewhorizons.com/downloads/` e `/version-history`: **scraping dell'HTML con regex**
- `downloads.gtnewhorizons.com/{ServerPacks,Multi_mc_downloads}/…zip` e sidecar `.sha256` (opzionale)
- `raw.githubusercontent.com/GTNewHorizons/DreamAssemblerXXL/master/releases/manifests/{daily,experimental}.json`
- `raw.githubusercontent.com/GTNewHorizons/DreamAssemblerXXL/…/gtnh-assets.json`
- `nexus.gtnewhorizons.com/repository/public/com/github/GTNewHorizons/{Mod}/{Ver}/{Mod}-{Ver}.jar` e `.sha1`
- `nexus.gtnewhorizons.com/service/rest/v1/search/assets/download?…lwjgl3ify…`
- `api.github.com/repos/GTNewHorizons/GT-New-Horizons-Modpack/releases[/tags/…]` (con ETag) e i config zip dei release
- `raw.githubusercontent.com/GTNewHorizons/GT-New-Horizons-Modpack/{ver}/README.md` (lista ufficiale delle mod)
- `api.github.com/repos/HELLSANGEL19/GTNH-Updater/releases` (self-update dell'originale)

**Stato su disco** (accanto allo script, cioè installazione portable): `gtnh-updater-config*.json`, `cache/`,
`logs/`, `.temp/`, `backups/`, `.gtnh-updater.lock`. Accanto all'istanza: `.gtnh-rollback-{server,client}`,
`.gtnh-rollback-nightly-*`, `.gtnh-custom-mods-*` (stash delle mod custom). Dentro l'istanza:
`.gtnh-nightly-state.json`, `.gtnh-config-baseline.zip` (copia dello ZIP di config dell'ultimo sync nightly, usata come
baseline dal re-scan manuale delle modifiche di config; vedi R15).

---

## 2. Difetti rilevati nell'originale (ognuno diventa un test di regressione)

Riferimenti a `../GTNH-Updater-main`. **C** = confermato leggendo il codice · **V** = da verificare in M1.

| ID | Difetto | Dove | Stato |
|---|---|---|---|
| R1 | Snapshot parziale: le cartelle vengono spostate una alla volta. Se uno spostamento fallisce, il `catch` restituisce `$null` **senza rimettere a posto le cartelle già spostate**, quindi l'istanza resta senza `mods/`/`config/`… (è il bug citato nella specifica) | `BackupManager.ps1:797-842` (`Save-RollbackSnapshot`) | C |
| R2 | Stesso problema nello snapshot nightly. In più, se lo snapshot fallisce, l'utente può scegliere **"Continua senza rete di sicurezza"**, e la transizione successiva cancella `mods/`/`config/`/`scripts/` | `NightlyEngine.ps1:490-545`, `:629-643` | C |
| R3 | Lo snapshot precedente viene cancellato **prima** di creare il nuovo: se il nuovo fallisce, si perde anche il rollback dell'aggiornamento precedente | `BackupManager.ps1:788`, `NightlyEngine.ps1:483-486` | C |
| R4 | Il rollback fa "cancella la destinazione, poi copia": non c'è un journal, quindi se viene interrotto non resta traccia che serva riprenderlo | `BackupManager.ps1:885-893`, `NightlyEngine.ps1:3053-3065` | C |
| R5 | Il rollback ripristina solo un elenco fisso di cartelle. `Move-StagingToInstance` invece sovrascrive **ogni** elemento di primo livello dello staging, quindi gli altri file sovrascritti non si possono ripristinare | `StableEngine.ps1:1289-1305` | V |
| R6 | La cancellazione degli elementi Java 17 alla radice dell'istanza client (`libraries/`, `patches/`, `mmc-pack.json`) è "non critica": se fallisce si va avanti, con un'istanza in stato misto | `StableEngine.ps1:1395-1410` | C |
| R7 | Integrità opzionale: senza sidecar `.sha256` lo ZIP viene installato **senza verifica**. Anche in caso di errore di rete sull'hash si procede ("unverified"). Se manca il `.sha1` su Maven, la verifica viene saltata | `StableEngine.ps1:342-366`, `NightlyEngine.ps1:1732`, `:1955` | C |
| R8 | Lock: se non riesce a creare il lock, avvisa e **prosegue senza protezione**. Al rilascio cancella il file di lock dopo averlo chiuso (race con un'altra istanza) | `Update-GTNH.ps1:113-147` | C |
| R9 | Istanza in esecuzione: l'utente può forzare l'aggiornamento ("RISK OF CORRUPTION") | `StableEngine.ps1:118-127` | C |
| R10 | Le versioni release si scoprono con scraping HTML e regex (fragile, senza contratto) | `NetworkApi.ps1:199-233`, `:721-770` | C |
| R11 | Il README dichiara l'auto-rilevamento di Pterodactyl, ma il codice cerca solo AMP e percorsi generici (`/opt`, `/srv`, `/home`) | `Detection.ps1:344-505` | V |
| R12 | Spazio su disco su Linux: `DriveInfo` legge il mount sbagliato, c'è solo un fallback approssimativo | `BackupManager.ps1:137-147` | C |
| R13 | Stato globale mutabile: `Switch-Profile` riassegna `$script:ConfigPath` e svuota a mano 6 cache globali | `ConfigManager.ps1:379-407` | C |
| R14 | `Get-LatestNightlyUpdater` e `Invoke-NightlyUpdaterJar` sono stub legacy che restituiscono sempre successo (codice morto) | `NightlyEngine.ps1:3082-3112` | C → da escludere |
| R15 | `.gtnh-config-baseline.zip` non è transazionale: viene sovrascritto **prima** dell'estrazione del config zip (se l'estrazione fallisce resta la baseline della versione nuova), non è incluso nello snapshot nightly e il rollback non lo ripristina, quindi dopo un rollback la baseline non corrisponde più alle config dell'istanza. Non viene mai cancellato, nemmeno passando a Release. Integrità: solo controllo dei byte `PK`, nessun hash | `NightlyEngine.ps1:2366-2373`, `:481`, `:3001-3075`; `ConfigPatcher.ps1:1273-1277` | C |

---

## 3. Architettura proposta

### 3.1 Workspace Cargo a 3 crate

La specifica vuole che il Domain non conosca HTTP, filesystem o UI e che la logica non dipenda da Ratatui.
Con i moduli di un unico crate questa regola resta una convenzione. Con crate separati la impone il
compilatore. Per questo il primo scostamento motivato dalla struttura della specifica è:

```text
gtnh_updater/
├── Cargo.toml                  # [workspace], lints condivisi, profili
├── crates/
│   ├── gtnh-domain/            # tipi puri: niente tokio, reqwest o fs. Dipendenze ammesse: vedi design M2 (semver escluso)
│   │   └── src/{instance,version,channel,mod_info,manifest,update_plan,snapshot,transaction,history,errors}.rs
│   ├── gtnh-core/              # application + services + infrastructure (dipende da domain)
│   │   └── src/
│   │       ├── app/            # casi d'uso, contesto, comandi, eventi di progresso (canale verso la UI)
│   │       ├── services/       # detection, stable, nightly, mod_sync, preservation, config_patcher,
│   │       │                   # verification, history, setup, migration
│   │       └── infra/          # network, fs (fsx), archive, cache, config, lock, txn (journal), log, platform
│   └── gtnh-tui/               # binario: ratatui + crossterm, consuma solo l'API di gtnh-core::app
├── tests/ (in ogni crate)      # integration + fault injection
├── docs/                       # ARCHITECTURE, UPDATE_FLOW, TRANSACTION_MODEL, MIGRATION, adr/
└── xtask/ (opzionale)          # compiti di CI e packaging
```

Regole di dipendenza: `tui → core → domain`. `domain` non dipende da nient'altro. La TUI non tocca mai il
filesystem: invia `Command` al core e riceve un flusso di `ProgressEvent`.

### 3.2 Stack (ogni voce va confermata all'introduzione, regola §3)

| Ambito | Scelta | Note |
|---|---|---|
| TUI | `ratatui`, `crossterm` | |
| Async e HTTP | `tokio`, `reqwest` (rustls), `futures` | I/O del filesystem in `spawn_blocking` |
| Hash | `sha2`, `sha1`, `hex` | SHA1 serve perché Maven pubblica solo `.sha1` |
| Archivi | `zip` (solo `enclosed_name()`, rifiuta i symlink) | Contro il path traversal |
| Lock | `std::fs::File::try_lock` (stabile da Rust 1.89) | Evita `fs2`, che non è mantenuto |
| Config | `serde`, `serde_json`, `toml` (nuovo formato: la scelta spetta al design di M2, non a D3), `directories` | |
| Errori e log | `thiserror` (domain/core), `anyhow` (solo nel binario), `tracing`, `tracing-subscriber`, `tracing-appender` | |
| Test | `proptest`, `insta`, mock HTTP (`wiremock`, adatto a tokio, oppure `mockito`), `tempfile`, `assert_fs` | |

### 3.3 Modello transazionale (sintesi, dettaglio in M2/M4)

- **Journal persistente** (`txn.json`, scritto in modo atomico e con fsync) in una directory di transazione
  **sullo stesso filesystem dell'istanza**. Ogni operazione (`Move`, `CopyThenDelete`, `Write`, `Delete`)
  viene registrata come `Intent` **prima** di essere eseguita e marcata `Done` dopo.
- **Stati**: `Created → Preparing → Prepared → Applying → Committed`, con `RollingBack → RolledBack` e `Failed`.
  Le transizioni sono validate dal tipo, e lo stato non si può impostare liberamente.
- **Snapshot prima di qualsiasi modifica distruttiva**: se lo snapshot fallisce si annullano le mosse già
  fatte e si **interrompe l'aggiornamento**. Non esiste "continua senza snapshot" (corregge R1 e R2).
- **Rollback idempotente**: ripercorre il journal al contrario. Ogni passo controlla lo stato reale prima di
  agire, quindi si può rieseguire all'infinito.
- **Recupero dopo un crash**: all'avvio, un journal in `Applying` o `RollingBack` blocca ogni operazione finché
  l'utente non sceglie *Riprendi rollback* oppure *Ispeziona*. Un journal `Created`, `Preparing` o `Prepared` (istanza
  intatta) diventa `Failed` senza bloccare (decisione M2-D, design M2 §6).
- **Commit esplicito**: lo snapshot del commit precedente viene rimosso **solo dopo** il commit di quello
  nuovo (corregge R3). Resta disponibile l'"ultimo snapshot per il rollback", come nell'originale.
- **Atomicità dichiarata con onestà**: `rename` sullo stesso filesystem è atomico per singola operazione.
  Tra filesystem diversi (`EXDEV` / `ERROR_NOT_SAME_DEVICE`) si fa copia + fsync + verifica + delete,
  marcato `non_atomic` nel journal. L'aggiornamento nel suo insieme è **recuperabile**, non atomico.
- **Ambito dello snapshot = tutto ciò che l'apply tocca**, calcolato dal piano e non da un elenco fisso
  (corregge R5 e R6).

---

## 4. Matrice di tracciabilità (preliminare)

Stato: `Da implementare` · `Esclusa` (con motivo) · `Da decidere` (vedi §5). La versione completa e definitiva
è un deliverable di M1 (`docs/FEATURE_MATRIX.md`).

| # | Funzionalità originale | Modulo PowerShell | Modulo Rust | M | Stato |
|---|---|---|---|---|---|
| F01 | Lock a istanza singola | `Update-GTNH.ps1` | `core::infra::lock` | 3 | Da implementare (fail-closed, R8) |
| F02 | Config JSON, repair, default, scrittura atomica | `ConfigManager` | `core::infra::config` | 3 | Da implementare |
| F03 | Profili multipli (file per profilo) | `ConfigManager`, `MenuSystem` | `core::infra::config` + `app::context` | 3 | Da implementare **solo nel nuovo formato**. Importazione dei profili legacy: **Esclusa (D3)** |
| F04 | Export/import della config | `ConfigManager` | `core::infra::config` | 8 | Da implementare **solo nel nuovo formato** (export e reimport della config Rust). Importazione della config legacy: **Esclusa (D3)** |
| F05 | Rilevamento di Java | `Detection` | `core::services::detection` | 3 | Da decidere (D8: serve ancora Java?) |
| F06 | Rilevamento server (AMP, generico) | `Detection` | `core::services::detection` | 3 | Da implementare (+ Pterodactyl reale, R11) |
| F07 | Rilevamento client (Prism, MultiMC, PolyMC, ATLauncher, cartella custom) | `Detection` | `core::services::detection` | 3 | Da implementare |
| F08 | Rilevamento della versione installata (changelog/stato) | `Detection` | `core::services::detection` | 3 | Da implementare |
| F09 | Wizard di setup | `SetupWizard` | `core::services::setup` + `tui::screens::setup` | 7 | Da implementare |
| F10 | Scoperta delle versioni release (stable/beta/RC) | `NetworkApi` | `core::infra::network` + `services::stable` | 3/5 | Da implementare (fonte da verificare, R10) |
| F11 | Download con progresso, velocità, ETA, timeout, proxy | `NetworkApi` | `core::infra::network` | 3 | Da implementare (+ retry con backoff) |
| F12 | ETag e cache delle API GitHub, uso offline | `NetworkApi` | `core::infra::cache` | 3 | Da implementare |
| F13 | Cache dei pack ZIP, pruning (5) | `CacheManager` | `core::infra::cache` | 3 | Da implementare (verifica dell'hash prima del riuso) |
| F14 | Cartella `manual/` per sostituire i download | `NetworkApi`/`StableEngine` | `core::infra::cache` | 5 | Da implementare |
| F15 | Verifica SHA256 dello ZIP | `NetworkApi`/`StableEngine` | `core::infra::network::integrity` | 5 | Da decidere (D4) |
| F16 | Estrazione in staging e flatten della cartella wrapper | `StableEngine` | `core::infra::archive` | 5 | Da implementare (anti-traversal) |
| F17 | Preview delle mod (aggiunte/rimosse/aggiornate/custom) | `StableEngine`, `DisplayHelpers` | `services::mod_sync` + `tui::screens::preview` | 5/7 | Da implementare |
| F18 | Marcare come custom una mod rimossa durante la preview | `StableEngine`, `NightlyEngine` | `services::mod_sync` | 5/6 | Da implementare |
| F19 | Mod custom: scan, browse, validate, stash persistente | `CustomMods`, `MenuSystem`, `NightlyEngine` | `services::mod_preservation` | 3/5 | Da implementare |
| F20 | Mod override (non sostituite dal pack) | `MenuSystem`, engine | `services::mod_preservation` | 5 | Da implementare |
| F21 | Preservazione dei file server/client (elenchi §README) | `FilePreservation` | `services::mod_preservation` (preserve set) | 5 | Da implementare (dentro la transazione) |
| F22 | Snapshot di rollback, persistente fino al prossimo update | `BackupManager` | `core::infra::txn` | 4 | Da implementare (riprogettato: R1–R6) |
| F23 | Rollback dell'ultimo update dalle impostazioni | `BackupManager`, `MenuSystem` | `core::infra::txn` + `tui` | 4/7 | Da implementare |
| F24 | Backup ZIP completo, retention, restore, delete | `BackupManager` | `services::backup` | 8 | Da implementare (leggere anche i backup legacy) |
| F25 | Patch di configurazione (`.cfg` con sezioni, `.properties`) | `ConfigPatcher` | `services::config_patcher` | 3 | Da implementare (proptest sul parser) |
| F26 | Browse delle chiavi di config, template, import/export delle patch | `ConfigPatcher` | `services::config_patcher` + `tui` | 7 | Da implementare |
| F27 | Rilevamento delle modifiche di config (re-scan manuale), patch stale | `ConfigPatcher` | `services::config_patcher` | 5 | Da implementare |
| F28 | Gestione Java 8 vs Java 17+ (file e radice dell'istanza) | `StableEngine`, `Update-GTNH.ps1` | `domain::instance` (`PackFlavor`) | 5 | Da implementare |
| F29 | Manifest nightly (daily/experimental) | `NightlyEngine` | `services::nightly` | 6 | Da implementare |
| F30 | Diff tra manifest e mod installate, URL Maven, nome file atteso | `NightlyEngine` | `services::nightly` + `domain::manifest` | 6 | Da implementare |
| F31 | Download parallelo delle mod (throttle 8), fallback su GitHub | `NightlyEngine` | `services::nightly` | 6 | Da implementare |
| F32 | SHA1 delle mod, ri-verifica delle mod "invariate" | `NightlyEngine` | `services::nightly` | 6 | Da implementare |
| F33 | Mod esterne da `gtnh-assets.json` | `NightlyEngine` | `services::nightly` | 6 | Da implementare |
| F34 | Sync di config, scripts e resources dal config zip | `NightlyEngine` | `services::nightly` | 6 | Da implementare |
| F35 | lwjgl3ify / multimc zip (`mmc-pack.json`, `libraries`, `patches`) | `NightlyEngine` | `services::nightly` | 6 | Da implementare |
| F36 | Transizione release ↔ nightly (clean install) | `NightlyEngine` | `services::nightly` | 6 | Da implementare (solo dentro una transazione) |
| F37 | Force clean sync | `MenuSystem` | `services::nightly` | 6 | Da implementare |
| F38 | Stato nightly `.gtnh-nightly-state.json` | `NightlyEngine` | `services::nightly` | 6 | Da implementare (formato compatibile) |
| F39 | Verifica post-update (directory, ≥150 JAR, GregTech, duplicati, JAR vuoti) | `Verification` | `services::verification` | 5 | Da implementare |
| F40 | Pulizia automatica dei duplicati (per nome e per mod ID) | `NightlyEngine`, `Verification` | `services::verification` | 6 | Da implementare |
| F41 | Rilevamento dell'istanza in esecuzione | `StableEngine`, `NightlyEngine` | `core::infra::platform` | 5 | Da decidere (D6: forzabile o no) |
| F42 | Controllo preliminare dello spazio su disco | `BackupManager`, engine | `core::infra::platform` | 5 | Da implementare (corretto anche su Linux, R12) |
| F43 | Avviso di downgrade | `MenuSystem`/engine | `domain::version` | 5 | Da implementare |
| F44 | Cronologia degli aggiornamenti | `HistoryVersion` | `services::history` | 5 | Da implementare (nuova cronologia; importazione legacy **Esclusa**, D3) |
| F45 | Visualizzatore del changelog GTNH | `MenuSystem` | `tui::screens::changelog` | 7 | Da implementare |
| F46 | Visualizzatore dei log | `MenuSystem` | `tui::screens::logs` | 7 | Da implementare (filtri, livelli, salvataggio) |
| F47 | Log su file con redazione dei PII, retention (20) | `Logging` | `core::infra::log` | 3 | Da implementare |
| F48 | Pulizia all'avvio (`.tmp`, staging, `.temp`, `*.broken-*.json`) | `CacheManager` | `core::infra::fs` | 3 | Da implementare (senza toccare journal attivi) |
| F49 | Self-update | `MenuSystem`, `NetworkApi` | `services::self_update` | 10 | Da implementare (asset verificati, D7) |
| F50 | Apertura della cartella di staging nel file manager | `DisplayHelpers` | `core::infra::platform` | 7 | Da implementare |
| F51 | Help e scorciatoie | `MenuSystem` | `tui::screens::help` | 7 | Da implementare |
| F52 | Stub legacy del jar Caedis, pulizia di `.nightly-updater/` | `NightlyEngine`, `CacheManager` | — | — | **Esclusa** (codice morto, R14). La pulizia di `.nightly-updater/` rientra nella migrazione |
| F53 | Launcher `.bat`/`.sh` con installazione di PowerShell 7 | launcher | — | — | **Esclusa** (diventa un binario nativo) |
| F54 | DevTools (`lib/DevTools.ps1`, se presente) | `Update-GTNH.ps1` | — | — | **Esclusa** (strumento di sviluppo) |

---

## 5. Decisioni da confermare

Per ogni decisione c'è una raccomandazione. Le decisioni bloccanti per M2 sono marcate ⛔.

**Decise il 2026-11-30** (prevalgono sul resto del documento):

- **D1**: directory di piattaforma; modalità portable solo se accanto all'eseguibile esiste il file `portable`.
- **D2**: `Channel { Release, Daily, Experimental }` più `ReleaseKind { Stable, Beta, Rc }`.
- **D3**: la configurazione legacy è **ignorata**, si riparte dal setup wizard. Conseguenze: niente import di
  config, profili, cronologia, mod custom, override e patch (F-rows e M8 ridotte). Il wizard deve far
  dichiarare le mod custom **prima** del primo aggiornamento, altrimenti rischiano di essere rimosse.
  Restano in M8, salvo diversa indicazione: lettura dei backup ZIP legacy (D10) e rilevamento, senza
  cancellazione, di `.gtnh-rollback-*` e `.gtnh-custom-mods-*`.
- **D4**: come l'originale, uno ZIP senza `.sha256` viene installato senza verifica, con un avviso visibile e
  registrato nel log. Un hash presente ma errato blocca sempre. R7 resta quindi accettato per il pack ZIP;
  il caso "errore di rete sull'hash" e il `.sha1` di Maven sono da definire in M2.
  Verificato il 2026-11-30: i 5 ZIP 2.9.2 elencati nella pagina download rispondono 404 sul `.sha256`.

**U3 e U4**: non riportate in questo documento. Il loro contenuto non è disponibile in nessuna fonte del repo
(stato: **sconosciuto**). Nessuna parte del piano vi fa affidamento finché non vengono ricostruite o dichiarate ritirate.

**Decise il 2026-12-01** (prevalgono sul resto del documento):

- **D9**: Windows, Linux e macOS sono piattaforme ufficiali e la CI di tutte e tre è bloccante. Sostituisce la
  raccomandazione precedente.
- **D12**: edition 2024; toolchain e MSRV 1.99.1.
- **U1**: `.sha256` del pack con errore di rete o 5xx: retry, poi blocco.
- **U2**: `.sha1` Maven: con 404 avviso e conferma esplicita; con errore di rete retry, poi blocco.
- **U5**: uno snapshot precedente con file estranei al pack si rimuove solo dopo conferma con elenco; senza
  conferma resta.
- **U6**: cross-filesystem in v1 (`CopyThenDelete`).
- **U7**: se l'identità della radice non coincide: Ispeziona, oppure "Riprendi rollback comunque" con conferma.
- **U8**: D5 decisa solo per le conferme. Due flag CLI separati ed espliciti, registrati nel log, approvano gli
  artefatti non verificati che richiedono conferma e il purge di uno snapshot con file estranei. Senza flag e
  senza TTY l'aggiornamento è annullato e lo snapshot è conservato. La TUI resta il default; il resto di D5 non è
  deciso.
- **U9**: la CI si ottiene con il push del solo branch M2 e una PR in bozza verso `main`, senza merge.
  "Bloccante" significa job verde obbligatorio, applicato a mano (nessuna branch protection).
  **Aggiornata il 2026-12-01**: niente PR. Ogni commit sul branch di milestone viene pushato subito: il push
  avvia la CI. Il merge verso `main` resta escluso.

| ID | Decisione | Raccomandazione |
|---|---|---|
| D1 ⛔ (decisa, vedi sopra) | **Dove vive lo stato**: portable accanto all'eseguibile (come l'originale) oppure nelle directory di piattaforma (`directories`) | Directory di piattaforma come default. Modalità portable se accanto all'eseguibile esiste un file `portable` o una config legacy |
| D2 ⛔ (decisa, vedi sopra) | **Modello dei canali**: l'enum della specifica (`Stable, Beta, ReleaseCandidate, Daily, Experimental`) oppure quello dell'originale (`Release` con versioni stable/beta/RC, poi `Daily`, `Experimental`) | `Channel { Release, Daily, Experimental }` più `ReleaseKind { Stable, Beta, Rc }` sulla versione. Segue la semantica reale del picker, e le stringhe legacy `stable`/`beta` si mappano senza perdita di informazione |
| D3 ⛔ (decisa, vedi sopra: config legacy **ignorata**, non importata) | **Coesistenza con la versione PowerShell**: il binario Rust riscrive la config legacy oppure la importa in un nuovo file | Importazione **in sola lettura** in un nuovo file con `schema_version`. I file legacy non vengono mai toccati, così si può tornare alla versione PowerShell |
| D4 ⛔ (decisa, vedi sopra) | **ZIP senza sidecar `.sha256`** (oggi viene installato senza verifica) | Prima verificare in M1 se `downloads.gtnewhorizons.com` pubblica gli hash. Se non li pubblica: validazione strutturale dello ZIP, conferma esplicita "non verificato" e flag nella cronologia. Mai un fallback silenzioso |
| D5 | **Superficie CLI**: solo TUI come l'originale, oppure anche sottocomandi non interattivi (`--dry-run`, `plan`, `rollback`, `recover`) | **Decisa in parte da U8 (2026-12-01)**: la TUI resta il default; esistono due flag CLI separati ed espliciti, registrati nel log, per approvare gli artefatti non verificati che richiedono conferma e il purge di uno snapshot con file estranei; senza flag e senza TTY l'aggiornamento è annullato e lo snapshot conservato. **Ancora aperto**: sottocomandi headless (`--dry-run`, `plan`, `rollback`, `recover`) e il punto d'ingresso per un aggiornamento senza TTY. Raccomandazione invariata: TUI più un set minimo di sottocomandi headless |
| D6 | **Istanza in esecuzione**: forzabile (originale) oppure blocco rigido | Blocco rigido nella TUI. Override solo con un flag CLI esplicito, registrato nel log |
| D7 | **Self-update**: repository sorgente (oggi `HELLSANGEL19/GTNH-Updater`) e meccanismo di firma | Release di questo repository con `SHA256SUMS` firmato (minisign). Sostituzione dell'eseguibile solo dopo la verifica |
| D8 | **Java**: il motore nativo non usa più Java (jar Caedis rimosso). Il rilevamento di Java serve ancora? | Conservarlo solo come informazione (lanciatore server/istanza). Non è un prerequisito |
| D9 | **Piattaforme**: specifica e originale dicono Windows + Linux, ma sviluppiamo su macOS | **Decisa il 2026-12-01**: Windows, Linux e macOS ufficiali e bloccanti in CI |
| D10 | **Formato dei backup completi**: ZIP come l'originale oppure un nuovo formato | ZIP compatibile, più un manifest con gli hash. Il reader legacy fa restore e verify dei backup v0.5.x |
| D11 | **Pterodactyl**: rilevamento reale (`/var/lib/pterodactyl/volumes/*`) oppure percorso manuale | Rilevamento reale, perché il README lo promette già |
| D12 | **MSRV / edition** | **Decisa il 2026-12-01**: edition 2024, toolchain e MSRV 1.99.1, fissata in `rust-toolchain.toml` |

---

## 6. Milestone

Ogni milestone ha un **gate** verificabile. La regola §17.10 vale sempre: nessuna milestone è chiusa senza
aver eseguito i test previsti. Il progetto deve restare compilabile (`cargo build` + `cargo test` verdi) a
ogni merge.

### M1 — Reverse engineering · *solo documentazione*
- **Attività**: lettura completa dei 18 file; grafo delle dipendenze tra funzioni (call graph); flussi
  Release e Nightly passo per passo; catalogo delle operazioni distruttive (ognuna con file:riga); schema
  della config v2 e di `.gtnh-nightly-state.json`; verifica di **ogni endpoint** sulle fonti ufficiali
  (formato del manifest DAXXL, `gtnh-assets.json`, layout di Maven, presenza dei `.sha256`); confronto
  tra README/CHANGELOG e codice reale (es. R11); comportamenti impliciti dovuti allo scope `$script:`.
- **Fixture**: raccogliere campioni reali e anonimizzati (manifest, assets, pagine di version history,
  config v2, stato nightly, layout delle istanze Prism/ATLauncher/server) in `fixtures/` per i test.
- **Deliverable**: `docs/ARCHITECTURE.md` (as-is + to-be), `docs/FEATURE_MATRIX.md`, `docs/UPDATE_FLOW.md`,
  `docs/RISK_ANALYSIS.md`, fixture.
- **Gate**: ogni riga della matrice ha uno stato; R5 e R11 risolti come confermati o smentiti; D1–D4
  decise; revisione approvata.

### M2 — Architettura Rust
- **Attività**: workspace a 3 crate; tipi di dominio con invarianti (`Instance`, `ClientInstall`,
  `ServerInstall`, `Profile`, `ModMetadata`, `ModManifest`, `Channel`, `UpdatePlan`, `Snapshot`,
  `Transaction`, `UpdateResult`, `HistoryEntry`); costruttori validati (newtype per `RelPath`, `ModId`,
  `Sha256`, `Sha1`, `GtnhVersion`); tassonomia degli errori; trait delle porte (`Http`, `Fs`, `Clock`)
  **solo dove servono test con implementazioni diverse**; specifica del journal e della state machine.
- **CI**: `fmt`, `clippy -D warnings`, `test` su Windows, Linux e macOS; `cargo deny` (licenze e advisory).
  Lint di workspace che vieta `unwrap`/`expect` fuori dai test.
- **Deliverable**: struttura Cargo che compila con gli stub, `docs/TRANSACTION_MODEL.md`, diagrammi
  (componenti, sequenza Release/Nightly, stati della transazione), ADR 0001–000N (workspace, async, canali,
  storage, journal, integrità).
- **Gate**: CI verde sulle 3 piattaforme; test unitari degli invarianti di dominio; ADR approvati.

### M3 — Core applicativo (senza TUI)
- **Attività**: config nel nuovo formato (default, `schema_version`, scrittura atomica, backup, campi
  sconosciuti preservati; nessuna lettura della config legacy, D3); detection; client HTTP (timeout, retry con backoff, proxy, ETag, rifiuto
  delle pagine HTML scambiate per binari); cache verificata; parser dei manifest e della version history;
  confronto tra mod (`Get-ModBaseName` → `mod_basename` con proptest); patcher di config; `fsx`
  (rename atomico, fsync, rilevamento cross-device, path Unicode/lunghi su Windows); lock fail-closed;
  logging con redazione dei PII.
- **Dalla revisione di M2** (`docs/reviews/M2/TRIAGE.md`):
  - normalizzazione Unicode dei percorsi (NFC/NFD) e caratteri invisibili o fullwidth (M-12, L-10);
  - redazione dei log: ogni URL passa da `SafeUrl`, con un test che fallisce se si formatta un URL non sanificato;
  - `PlanId::new` e `OpId::new` riservati al `Core` (L-2);
  - quando il core porta il journal in `Abort` da `Applying`, registra l'errore.
- **Gate**: copertura ≥ 80% su domain e servizi puri; test di parsing sulle fixture reali di M1; mock
  HTTP per ogni endpoint.

### M4 — Transaction Engine ⚠️ *milestone critica*
- **Attività**: journal persistente; snapshot calcolato dal piano; apply; commit; rollback idempotente;
  recupero dopo un crash all'avvio; fallback cross-filesystem marcato `non_atomic`.
- **Fault injection**: un `Fs` di test che fallisce alla N-esima operazione. Per **ogni** N si verifica che
  (a) il rollback ripristini l'albero originale **byte per byte**, (b) un nuovo rollback dopo un rollback sia
  un no-op, (c) un "crash" simulato a ogni passo, seguito da recovery, porti a `Committed`, `RolledBack` o, solo per un crash
  prima di `Applying`, `Failed`, e mai a uno stato intermedio. Proptest su alberi di directory casuali.
- **Regressioni**: R1, R2, R3, R4, R5, R6 hanno ciascuno un test dedicato.
- **Dalla revisione di M2** (`docs/reviews/M2/TRIAGE.md`):
  - il core osserva la destinazione prima dell'Intent e al recovery, e non si fida di `pre` (M-9). Un errore di
    metadata non diventa mai `Absent`;
  - prima di ogni operazione verifica il contenimento dopo `root.join(rel)` e risolve symlink, junction e
    reparse point;
  - su Windows verifica il path risolto con `GetFinalPathNameByHandle`, a complemento del rifiuto dei nomi 8.3
    in `RelPath` (H-7);
  - i casi H-6 (nomi di dispositivo) e H-7 vanno rieseguiti sul runner Windows.
- **Gate**: **tutti** i test di errore parziale e di crash sono verdi su Windows, Linux e macOS. Senza questo non si
  procede (§16).

### M5 — Motore Release (Stable/Beta/RC)
- **Pipeline a fasi tipizzate**: `Discovery → Download → Verification → Staging → Planning → [Approval] →
  Prepare → Snapshot → Apply → RestoreCustom → Patch → Verify → Commit`. Ogni fase prende in input il
  risultato tipizzato della precedente, quindi non si può fare `Apply` senza un `ApprovedPlan`.
- Preservazione dei file, mod custom e override, Java 8/17, avviso di downgrade, istanza in esecuzione,
  spazio su disco, cronologia, `manual/`.
- **Gate**: integration test end-to-end su istanze fittizie (server, Prism, ATLauncher) con HTTP mockato;
  dry-run che produce il piano senza toccare il disco (verificato con hash dell'albero prima e dopo);
  regressioni R7, R9, R12.

### M6 — Motore Nightly (Daily/Experimental)
- Manifest DAXXL, risoluzione Maven, diff, download paralleli (limite configurabile, default 8) con SHA1,
  fallback su GitHub, `gtnh-assets.json`, sync di config/scripts/resources, lwjgl3ify/multimc, duplicati per
  nome e mod ID, transizione release ↔ nightly, force clean sync, stato nightly compatibile.
  Snapshot selettivi e completi, sempre attraverso il Transaction Engine.
- **Gate**: integration test sulle transizioni (release→daily, daily→daily incrementale, daily→release);
  errori di rete a metà dei download; SHA1 errati; regressione R2.

### M7 — TUI
- Dashboard; menu (Instance Management, Release Update, Nightly Update, Custom Mods, Configuration,
  Backup & Rollback, History, Network & Cache, Settings); Update Preview con conferma esplicita;
  Download Progress (velocità, ETA, download attivi, retry); Log Viewer (livelli, filtro, scroll, salvataggio);
  setup wizard; popup per il recupero di una transazione rimasta in sospeso.
- Architettura: stato della UI con un pattern `update(state, event)`, che consuma `ProgressEvent` dal core.
  Layout responsive, con una modalità compatta sotto 80×24.
- **Gate**: snapshot test `insta` delle schermate (con `TestBackend`) a 3 dimensioni; nessuna dipendenza da
  `ratatui` in `gtnh-core` (verificata in CI con `cargo tree`); prova manuale su Windows Terminal, conhost
  e un terminale Linux via SSH.

### M8 — Coesistenza con la versione PowerShell e integrazione
- **Ambito ridotto da D3**: nessuna importazione di config v2, profili `gtnh-updater-config-*.json`, cronologia,
  mod custom, override o patch.
- Restano: lettura, restore e verify dei backup ZIP legacy (D10); rilevamento **senza cancellazione** degli
  snapshot `.gtnh-rollback-*` e degli stash `.gtnh-custom-mods-*`, offerti all'utente; pulizia di
  `.nightly-updater/` (F52); cache legacy riutilizzata solo se l'hash è verificato.
- **Dry-run**: mostra cosa verrebbe rilevato o riutilizzato e non scrive nulla. Non tocca **mai** l'istanza GTNH.
- **Gate**: test sul rilevamento degli artefatti legacy e sulla lettura dei backup v0.5.x; prova manuale su una
  copia di un'istanza reale aggiornata con la v0.5.2-beta.

### M9 — Hardening
- `clippy -D warnings` (pedantic dove ha senso), `fmt`, `cargo deny`/`audit`; test di interruzione reali
  (kill del processo durante l'apply, poi recovery); test con path Unicode, lunghi e con parentesi
  quadre; permessi negati; disco pieno (tmpfs piccolo su Linux); revisione di sicurezza (ZIP traversal,
  symlink, TLS, self-update); revisione completa delle regressioni R1–R13 e R15 (R14 è codice morto escluso).
- **Gate**: zero finding critici o alti aperti; suite completa verde su tutte le piattaforme.

### M10 — Release
- Binari Windows (x86_64), Linux (x86_64, aarch64 se richiesto) e macOS (architetture da definire, D9) via CI; `SHA256SUMS` firmato; release
  su GitHub; self-update verificato; documentazione finale (`README`, `INSTALLATION`, `CONFIGURATION`,
  `UPDATE_FLOW`, `TRANSACTION_MODEL`, `TESTING`, `CONTRIBUTING`, `MIGRATION`, ADR).
- **Gate**: installazione pulita, coesistenza con un'istanza aggiornata dalla v0.5.2-beta (rilevamento degli
  artefatti legacy, D3) e self-update provati su Windows, Linux e macOS.

---

## 7. Strategia di test (trasversale)

| Livello | Cosa | Dove |
|---|---|---|
| Unit | Invarianti di dominio, confronto tra versioni, `mod_basename`, parser `.cfg`/`.properties` | `gtnh-domain`, `gtnh-core` |
| Property | Parser delle config (round-trip), normalizzazione dei nomi delle mod, alberi casuali per il txn | `proptest` |
| Contratto | Parsing delle fixture reali (manifest, assets, version history) | `fixtures/` + `insta` |
| HTTP mock | Ogni endpoint: 200/304/404/5xx, timeout, HTML al posto di un binario, hash errato | `wiremock` |
| Fault injection | Errore alla N-esima operazione del filesystem, crash simulato a ogni passo del journal | M4 |
| Integration | Release e Nightly end-to-end su istanze fittizie, dry-run | M5/M6 |
| TUI | Snapshot del rendering, sequenze di tasti → comandi | M7 |
| Manuale | Istanze reali (copie), Windows, Linux e macOS, terminali piccoli, SSH | M7–M10 |

---

## 8. Rischi tecnici principali

| Rischio | Impatto | Mitigazione |
|---|---|---|
| Fonti GTNH senza contratto (scraping HTML, R10) | Discovery che si rompe senza preavviso | Verifica in M1 di fonti strutturate (API GitHub dei release del modpack); parser isolato con test sulle fixture e degradazione esplicita |
| Hash non pubblicati per i pack ZIP (R7) | Integrità non garantibile | D4. Se manca l'hash si dichiara "non verificato" in UI e in cronologia |
| Windows: file bloccati (antivirus, indexer, gioco aperto), `rename` di directory non sostituibile | Apply e rollback falliscono a metà | Retry con backoff sulle sole condizioni di sharing violation; journal; blocco se l'istanza è in esecuzione |
| Staging e istanza su filesystem diversi | Le mosse non sono più atomiche e diventano lente | Directory di transazione accanto all'istanza; fallback copia+verifica marcato `non_atomic`; stima dello spazio |
| Spazio su disco durante lo snapshot cross-FS | Snapshot incompleto | Preflight con lo spazio reale del mount (`statvfs` / `GetDiskFreeSpaceEx`) |
| Parità di funzionalità con 15k righe di PowerShell | Funzioni dimenticate | Matrice di tracciabilità con gate; fixture reali |
| Perdita di dati di un'istanza gestita dalla v0.5 | Grave | Nessuna importazione (D3); artefatti legacy solo rilevati, mai modificati o cancellati in automatico; il wizard fa dichiarare le mod custom prima del primo update |
| Ambito della TUI (molte schermate) | Ritardi | Il core è utilizzabile e testato senza TUI (M3–M6) e i sottocomandi headless (D5) permettono rilasci intermedi |

---

## 9. Prossimo passo

**M1 approvata il 2026-12-01.** Si avvia **M2**: prima il design, da approvare, poi il piano e il codice.

---

## 10. Registro delle modifiche

**2026-12-01 — revisione di M2** (`docs/reviews/M2/`). Quattro revisioni indipendenti del commit `7342913`:
Rust, sicurezza, errori silenziati e test. Nessun finding CRITICAL. Dopo la deduplica restano 7 difetti HIGH, tutti
corretti con test di regressione. Il triage completo è in `docs/reviews/M2/TRIAGE.md`.

Decisioni dell'utente:

- **F3, nomi 8.3**: `RelPath` rifiuta ora i segmenti in forma 8.3 con tilde. In M4 si aggiunge la verifica del path
  risolto.
- **F5, `.gtnh-updater`**: riservato solo come primo segmento (M2-A confermato). Corretta la frase in `CLAUDE.md`.
- **F7/F8**: limiti di lunghezza subito (255 byte per segmento, 4096 per percorso). NFC e caratteri invisibili
  vanno in M3.
- **Proposte approvate**:
  - #13: `retryable` separato da `recoverable`;
  - #10: `PlanWarning::ChannelSwitch` solo per Release↔Nightly, come avviso senza conferma;
  - #7: motivi d'errore tipizzati;
  - #15: `#[non_exhaustive]` sugli enum pubblici di `app`.
- **U9 aggiornata**: niente PR, solo push del branch di milestone.

Rinvii a M3 e M4: vedi le voci "Dalla revisione di M2" nelle rispettive milestone. Limite noto: in lettura
`HistoryEntry.unverified` non viene rivalidato, perché la voce non conserva gli avvisi da cui deriva. Il campo
`warnings`, proposto da un agente, non è stato aggiunto: avrebbe cambiato il design approvato.

**2026-12-01 — revisione di coerenza** (approvata nella revisione delle decisioni A–E del design M2). Nessuna
decisione nuova: solo allineamento del testo alle decisioni già prese.

- §1: aggiunto `lib/Version.ps1` alla tabella (ne mancava una riga: i file sono 18, il totale di righe era già corretto);
  aggiunto `.gtnh-config-baseline.zip` allo stato su disco.
- §2: aggiunto R15 (baseline delle config non transazionale), confermato leggendo il codice.
- §3.1: rimosso `semver` dalle dipendenze del domain (le versioni GTNH non rispettano SemVer: dimostrato nel design M2).
- §7: niente fixture di config v2 (D3); test manuali anche su macOS (D9).
- M9: la revisione delle regressioni include R15.
- §3.3 e gate (c) di M4 allineati alla semantica di `Failed` decisa in M2-D (proposta P-R1, approvata con il piano M2).
- §3.2: il formato della config non dipende da D3.
- §4: F03 e F04 distinguono funzionalità nuove e importazione legacy (esclusa, D3); F44 senza importazione legacy.
- §5: stato di U3 e U4 dichiarato sconosciuto; righe D1–D4 marcate come decise; D5 aggiornata con la parte decisa da U8.
- M3: rimossa la lettura e migrazione della config legacy. M8: ridotta secondo D3 e rinominata.
- M10: binari e gate anche su macOS (D9); "migrazione da v0.5.2-beta" sostituita da "coesistenza".
- §8: rischio "migrazione" riformulato secondo D3.
- **Non risolto**: i riferimenti a una specifica esterna (§3, §14, §16, §17.10, "regola 12") non hanno una fonte nel repo.

