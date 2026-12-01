# M2 — Design dell'architettura Rust (revisione 2)

> Stato: **approvato** il 2026-12-01 insieme al piano di implementazione M2 (proposte P-* incluse) · implementato sul branch `m2-architecture`
> Riferimento: `ROADMAP.md` dopo la revisione di coerenza del 2026-12-01 (§10 della roadmap)
>
> **Legenda** (ogni affermazione di scelta porta uno di questi marcatori):
> **[Deciso Dx/Ux]** = decisione della roadmap · **[Approvato M2-x]** = decisione A–E approvata il 2026-12-01 ·
> **[Proposta]** = scelta di questo design **non ancora approvata** · **[Aperto]** = non deciso, non blocca M2 ·
> **[Da confermare in M3]** = dato esterno da verificare su fonti o fixture reali.

## Decisioni M2 approvate (2026-12-01)

| Id | Contenuto approvato | Dove nel documento |
|---|---|---|
| **M2-A** | Directory di transazione `<instance-root>/.gtnh-updater/txn/<transaction-id>/`; UUID permanente dell'istanza in un marker separato; UUID distinto per ogni transazione; identità verificata con path canonico **e** UUID; U7 su spostamento o identità diversa; `.gtnh-updater` **sempre escluso** dallo snapshot | §6.1 |
| **M2-B** | TOML per config e profili nuovi; JSON per journal, cronologia e stato nightly; `schema_version` nella config. D3 esclude l'import dei profili legacy, non i profili nuovi | §4.4, §5.3 |
| **M2-C** (parziale) | Stack minimo e introduzione progressiva delle dipendenze; `futures` e `assert_fs` rinviati. `hex` **non** escluso senza motivo concreto; `semver` da valutare con i formati reali | §8 |
| **M2-D** (con modifiche) | Snapshot prima di ogni modifica distruttiva; eliminazione dei dati dell'istanza = spostamento nello snapshot; cancellazione definitiva solo dopo il commit; recovery solo verso il rollback; rollback idempotente. **Nuova semantica**: errore prima dell'apply → nessun rollback; errore durante l'apply → rollback; errore durante il rollback → transazione recuperabile in `RollingBack`; fase e dettagli dell'errore nel journal | §6 |
| **M2-E** | Correzione delle incoerenze di `ROADMAP.md`, tracciata nel suo §10 | §11 |

---

## 0. Stato del repository e fonti verificate

| Cosa | Esito |
|---|---|
| Repo | `README.md` (solo titolo), `ROADMAP.md`, `CLAUDE.md` (non committati). Nessun `Cargo.toml`, codice, `docs/`, ADR, `fixtures/` |
| Deliverable di M1 | **Assenti** (progetto ricreato da zero) |
| Sorgente originale | `../GTNH-Updater-main`, con grafo graphify locale |
| Toolchain | `rustc 1.99.1` installato |

**Fatti verificati**

- **Versioni release, dalla pagina live** `gtnewhorizons.com/version-history` (letta il 2026-12-01, 43 voci):
  - formati osservati: `2.9.2`, `2.9.0-beta-1`, `2.9.0-RC-2`, `2.8.0-rc-2`, `2.5.0-RC1`;
  - il prefisso RC compare **sia maiuscolo sia minuscolo**, con o senza trattino prima del numero;
  - le RC sono etichettate **"Beta release"**;
  - **`2.4.1` è etichettata "Beta release" pur non avendo suffisso**: il tipo di release **non** si ricava solo dalla stringa;
  - il separatore `_`, ammesso dalla regex dell'originale (`NetworkApi.ps1:731`), non compare.
- **Cache dell'originale**: nomi dei pack ZIP `GT_New_Horizons_2.9.0-RC-1_Java_17-26.zip`, `…2.9.0-beta-3_Java_17-26.zip`.
- **Canale Release**: nessuna preferenza beta/RC. L'utente sceglie dal picker oppure "Update to latest beta" (`MenuSystem.ps1:2554`, `:3381`).
- **Nightly**: la versione installata è il config tag del manifest, es. `2.9.0-nightly-2026-05-11` (`NightlyEngine.ps1:172`, `:190`, `:1326`). Il CHANGELOG cita anche `GTNH-YYYY-MM-DD+NNN` **[Da confermare in M3]**.
- **Manifest DAXXL**: campi letti `config`, `github_mods{nome→{version, side}}`, `external_mods`, `last_updated`. File atteso `{Mod}-{Version}.jar`.
- **Valori di `side`**: confrontati in maiuscolo con `BOTH`, `CLIENT`, `SERVER`, `BOTH_JAVA9` (`NightlyEngine.ps1:283`, `:802`, `:1478`); gli altri valori vengono scartati in silenzio.
- **Stato nightly**: `InstalledVersion`, `Channel`, `LastUpdated`, `ManifestMods` (`NightlyEngine.ps1:1203-1208`).
- **Layout client**: radice dell'istanza (`mmc-pack.json`, `libraries/`, `patches/`) + content root `.minecraft/`. Server: un'unica radice.
- **Liste di preservazione**: percorsi annidati (`config/journeymap`).
- **macOS**: l'originale non ha percorsi di rilevamento per macOS.
- **File dell'originale**: 18 file `.ps1` (17 in `lib/` più `Update-GTNH.ps1`), 15.173 righe (contati con `ls`/`wc`).
- **`.gtnh-config-baseline.zip`**: analisi completa in §6.7.

---

## 1. Architettura complessiva

```mermaid
flowchart LR
  subgraph tui["gtnh-tui (bin)"]
    UI["update(state, event)\nrender ratatui"]
    CLI["argomenti (flag U8)"]
  end
  subgraph core["gtnh-core (lib)"]
    APP["app: Command → Event"]
    SVC["services"]
    INF["infra: fsx, txn, http, cache,\narchive, config, lock, log, platform"]
  end
  subgraph domain["gtnh-domain (lib, puro)"]
    T["newtype, Instance, Profile, UpdatePlan,\nJournal, TxnState"]
  end
  UI -- Command --> APP
  APP -- Event --> UI
  APP --> SVC --> INF
  SVC --> T
  INF --> T
```

- **[Deciso ROADMAP §3.1]** `tui → core → domain`; domain non dipende da nessun crate del workspace.
- **[Proposta]** Domain = dati e regole pure: validazione, ordinamento, diff, costruzione e validazione di piano e journal, transizioni. Il tempo è un parametro.
- **[Proposta]** Core = effetti (filesystem, rete, processi, orologio). `app` è l'unica API pubblica verso la TUI.
- **[Proposta]** Il motore transazionale è sincrono (`std::fs`) ed è eseguito in `spawn_blocking`.

## 2. Dipendenze tra crate

```mermaid
flowchart TD
  tui[gtnh-tui] --> core[gtnh-core]
  core --> domain[gtnh-domain]
  domain --> d1[serde, thiserror, uuid*, hex*]
  core --> c1[tokio, serde_json, tracing, uuid*, … per milestone]
  tui --> t1[ratatui, crossterm, anyhow, tracing-subscriber]
```

\* = soggetto all'approvazione **P-C1** (§8).

**[Proposta]** La TUI non dichiara `gtnh-domain` come dipendenza: usa i tipi del domain tramite i re-export di `gtnh-core::app`. Il vincolo è verificato in CI (§9).

## 3. Struttura delle directory

```text
gtnh_updater/
├── Cargo.toml  Cargo.lock  rust-toolchain.toml  clippy.toml  deny.toml
├── ci/arch-check.sh
├── .github/workflows/ci.yml
├── crates/
│   ├── gtnh-domain/src/
│   │   ├── lib.rs  error.rs  time.rs
│   │   ├── ids/{rel_path,mod_id,file_name,hash,uuid_ids}.rs
│   │   ├── version.rs  channel.rs  instance.rs  profile.rs
│   │   ├── mod_info.rs  manifest.rs  plan.rs  snapshot.rs
│   │   ├── txn/{state,op,journal,error_record}.rs
│   │   └── result.rs  history.rs
│   ├── gtnh-core/src/
│   │   ├── lib.rs                     # pub mod app; resto pub(crate)
│   │   ├── app/{command,event,approval,error}.rs
│   │   ├── services/                  # vuoto in M2
│   │   └── infra/fsx/fs.rs            # trait Fs
│   └── gtnh-tui/src/main.rs
└── docs/{ARCHITECTURE.md, TRANSACTION_MODEL.md, adr/}
```

**Ambito del codice in M2 [Proposta]**:
- `gtnh-domain` implementato e testato.
- `gtnh-core` contiene **solo tipi**: `Command`, `Event`, `StartOptions`, gli enum di errore, il trait `Fs`. `Core` e i suoi metodi arrivano in M3, perché `todo!` e `unimplemented!` sono vietati.
- `gtnh-tui` è un `main` che stampa la versione.

---

## 4. Modello di dominio

**Convenzioni [Proposta]**:
- campi privati;
- costruttori fallibili (`parse`, `new`, `TryFrom`);
- `#[serde(try_from = …)]` sui newtype, così la deserializzazione rivalida;
- nessun `Default` che crei stati invalidi;
- le operazioni di modifica restituiscono copie (`with_*`).

### 4.1 Newtype validati [Proposta]

| Tipo | Rappresentazione | Invarianti |
|---|---|---|
| `RelPath` | `String`, separatore `/` | relativo, non vuoto; niente `..`, `.`, segmenti vuoti, radice, unità, UNC, `\`, `:`, NUL; niente nomi riservati di Windows, niente segmenti che finiscono con `.` o spazio. Regole uguali su tutte le piattaforme. Conversione in `Path` solo in `core::infra::fsx` |
| `ModId` | `String` | non vuoto, ≤ 128, nessun separatore, nessun carattere di controllo |
| `FileName` | `String` | un solo segmento valido come `RelPath` |
| `Sha256` / `Sha1` | `[u8;32]` / `[u8;20]` | lunghezza esatta; `from_hex` case-insensitive, `from_bytes`; `Display` esadecimale minuscolo (codifica: vedi P-C1) |
| `GtnhVersion` | `{ major, minor, patch, pre: Option<PreRelease>, raw: String }` | grammatica §4.2 |
| `NightlyTag` | `String` + data `YYYY-MM-DD` | grammatica **[Da confermare in M3]** |
| `ProfileName` | `String` | 1–64 caratteri in `[A-Za-z0-9 _-]` |
| `InstanceId`, `TxnId` | UUID | **[Approvato M2-A]** UUID permanente per l'istanza, UUID distinto per ogni transazione (v4, generato in core) |
| `Timestamp` | `i64` ms UTC | — |

### 4.2 Versioni e canali

**[Deciso D2]** `Channel { Release, Daily, Experimental }` e `ReleaseKind { Stable, Beta, Rc }`.

**Grammatica di `GtnhVersion`** [Proposta, basata sui formati osservati in §0]:
`N.N.N` seguito opzionalmente da `-` + (`beta` | `rc`, case-insensitive) + (`-`)? + N?.
L'ordinamento è definito a mano: per lo stesso `N.N.N`, `beta(n) < rc(n) < nessun suffisso`, con `n` confrontato **numericamente**. La stringa originale resta in `raw` per gli URL e il `Display`.

**Perché non il crate `semver`** (richiesta M2-C: motivazione dimostrata con un test). Programma di prova con `semver 1.0.28` su Rust 1.99.1, usando le stringhe reali:

| Confronto (atteso: `true`) | `semver` | Causa |
|---|---|---|
| `2.8.0-beta-4 < 2.8.0-rc-1` | `true` ✓ | identificatori minuscoli: beta < rc, come hai osservato |
| `2.9.0-beta-3 < 2.9.0-RC-1` (formato **reale** di 2.9.0 e 2.7.0) | **`false`** ✗ | confronto ASCII: `R` (0x52) < `b` (0x62) |
| `2.5.0-beta-1 < 2.5.0-RC1` (reale) | **`false`** ✗ | idem |
| `2.9.0-beta-9 < 2.9.0-beta-10` | **`false`** ✗ | `beta-10` è un **unico** identificatore alfanumerico e viene confrontato in modo lessicale, non numerico. Oggi il massimo osservato è `beta-4`: il caso non è ancora successo, ma la grammatica lo permette |
| `2.9.0-RC-2 < 2.9.0` | `true` ✓ | |

Conclusione: le versioni GTNH **non** rispettano le convenzioni SemVer (maiuscole miste, numero dentro l'identificatore), quindi **si tiene un `GtnhVersion` dedicato** come previsto da M2-C. Questi casi diventano test di regressione in M2.

**Tipo di release** [Proposta]. Poiché `2.4.1` è "Beta release" senza suffisso, il tipo appartiene alla **voce di release**, non solo alla stringa:

```rust
pub struct ReleaseEntry { version: GtnhVersion, kind: ReleaseKind }
// ReleaseEntry::new(version, label): Stable se l'etichetta è "Stable";
// Rc se l'etichetta è "Beta" e il suffisso è rc; altrimenti Beta.
// Rifiuta l'etichetta "Stable" con un suffisso pre-release.
```

Questo resta coerente con D2 ("ReleaseKind sulla versione"): il tipo è associato alla versione disponibile, non al canale.

```rust
pub enum NightlyChannel { Daily, Experimental }     // Channel ristretto: un manifest Release è irrappresentabile
pub enum InstalledVersion {
    Release(ReleaseEntry),
    Nightly { channel: NightlyChannel, tag: NightlyTag },
}
```

### 4.3 Istanze [Proposta]

```rust
pub enum Instance { Client(ClientInstall), Server(ServerInstall) }
pub struct ClientInstall { instance_root: PathBuf, game_dir: RelPath, launcher: Launcher, flavor: PackFlavor }
pub struct ServerInstall { root: PathBuf, host: ServerHost, flavor: PackFlavor }
pub enum Launcher { Prism, MultiMc, PolyMc, AtLauncher, Custom }
pub enum ServerHost { Generic, Amp }   // Pterodactyl: D11 [Aperto]
pub enum PackFlavor { Java8, Java17Plus }
```

- **Invarianti**: le radici sono assolute (controllo lessicale, senza I/O); `game_dir` ha un solo segmento.
- **Operazioni**: `txn_root()` (radice dell'istanza per il client, root per il server), `content_root_rel()`, `preserve_set() -> Vec<RelPath>`.
- `PathBuf` è un tipo dati di `std`, che non fa I/O.

### 4.4 Profilo

```rust
pub struct Profile {
    name: ProfileName,
    instance: Instance,
    channel: Channel,
    custom_mods: BTreeSet<FileName>,
    override_mods: BTreeSet<FileName>,
    installed: Option<InstalledVersion>,
}
```

- **[Approvato M2-B]** I profili nuovi sono supportati e salvati in TOML, un file per profilo. **[Deciso D3]** Non esiste alcun costruttore né lettore della config legacy.
- **[Deciso D3]** Il wizard fa dichiarare le mod custom prima del primo update.
- **Invariante [Proposta]**: `custom_mods ∩ override_mods = ∅`.
- **Operazioni [Proposta]**: `with_channel`, `with_installed`, `declare_custom(FileName) -> Result<Self, …>`.

### 4.5 Mod e manifest [Proposta]

```rust
pub enum ModSide { Client, Server, Both, BothJava9 }   // elenco completo [Da confermare in M3]
pub struct ModMetadata { id: ModId, version: String /* non vuota */, side: ModSide, source: ModSource }
pub enum ModSource { GithubMaven, External }
pub struct ModManifest {
    channel: NightlyChannel,
    config_tag: NightlyTag,
    last_updated: Option<Timestamp>,
    mods: BTreeMap<ModId, ModMetadata>,
}
```

- Un valore di `side` sconosciuto è un **errore esplicito**, non uno scarto silenzioso come nell'originale.
- Come `BOTH_JAVA9` interagisca con `PackFlavor` è **[Da confermare in M3]**.
- **Funzioni pure**: `expected_file_name()`, `for_side()`, `mod_basename()` (port di `Get-ModBaseName`), `diff(...) -> ModDiff`.
- Gli URL non stanno nel domain.

### 4.6 Piano, approvazione, risultato, cronologia [Proposta]

```rust
pub struct UpdatePlan {
    target: Target,
    from: Option<InstalledVersion>,
    to: InstalledVersion,
    mod_diff: ModDiff,
    ops: Vec<PlannedOp>,
    snapshot_scope: BTreeSet<RelPath>,
    warnings: Vec<PlanWarning>,
}
pub enum PlanWarning {
    Downgrade { .. },
    UnverifiedPack { .. },                    // D4: solo avviso
    UnverifiedMavenArtifact { .. },           // U2: conferma
    PreviousSnapshotHasForeignFiles { .. },   // U5: conferma per il purge
}
pub struct Approval { acknowledged: BTreeSet<ConfirmationKind>, source: ApprovalSource /* Interactive | CliFlags */ }
pub struct ApprovedPlan(UpdatePlan);          // costruibile solo con UpdatePlan::approve
```

**Invarianti di `UpdatePlan`**:
- ogni op che rimuove o sovrascrive un percorso ha quel percorso, o un suo antenato, in `snapshot_scope` **[Approvato M2-D]**;
- **nessun percorso dello scope né delle op sta in `.gtnh-updater/` o sotto di essa [Approvato M2-A]**;
- `from ≠ to`, salvo il force clean sync (F37).

`approve` fallisce se manca una conferma richiesta.
- **[Deciso U8]** Senza TTY, un'`Approval` può nascere solo dai flag CLI.
- **[Deciso U5]** Senza conferma, lo snapshot precedente resta.

`UpdateResult { txn_id, outcome: Committed | RolledBack | Failed, … }` e `HistoryEntry { at, profile, from, to, channel, outcome, unverified, summary }`. La cronologia è nuova, in JSON **[Approvato M2-B]**, senza import legacy **[Deciso D3]**.

---

## 5. API tra i crate

### 5.1 `gtnh-core::app` [Proposta; tipi in M2, `Core` in M3]

```rust
pub enum Command {
    Detect, LoadProfiles, SaveProfile(ProfileDraft), ListReleases, CheckNightly(NightlyChannel),
    PlanUpdate { profile: ProfileName, to: VersionChoice },
    Approve { plan_id: PlanId, approval: Approval },
    Cancel { op_id: OpId },
    ResumeRollback { txn_id: TxnId, confirm_identity_mismatch: bool },   // U7
    InspectTxn { txn_id: TxnId },
    RevertLastUpdate { profile: ProfileName },
}
pub enum Event {
    PendingTransaction { txn_id: TxnId, state: TxnState, last_error: Option<TxnErrorRecord>, identity: IdentityCheck },
    PlanReady { .. }, ApprovalRequired { .. }, Progress(ProgressEvent),
    Warning(UserMessage), Finished(UpdateResult), Failed(UserFacingError),
}
```

- **In M3**: `Core::start(StartOptions)` acquisisce il lock e controlla le transazioni pendenti; `Core::send(Command)`; `EventStream` con `try_recv()` per la TUI e `recv_blocking()` per l'uso senza TTY.
- **Cancellazione**: prima di `Applying` porta a `Failed` (causa `Cancelled`, vedi P-D2); durante `Applying` diventa un rollback al prossimo punto sicuro.
- **Concorrenza**: lock di processo fail-closed (F01); comandi serializzati; download paralleli con `Semaphore` (M6).

### 5.2 Trait di porta [Proposta]

- `Fs` (sincrono): **sì**, serve per la fault injection della M4.
- `Http`: **no**, si usa `wiremock` contro il `reqwest` reale.
- `Clock`: **no**, il tempo passa come parametro.

### 5.3 Persistenza [Approvato M2-B]

| Dato | Formato | Posizione |
|---|---|---|
| Config globale | TOML con `schema_version` | directory di piattaforma, oppure accanto all'eseguibile in modalità portable [Deciso D1] |
| Profili | TOML con `schema_version` (**[Proposta]**: anche nei profili, per migrare in modo indipendente), uno per file | idem, sottodirectory `profiles/` [Proposta] |
| Cronologia | JSON | idem |
| Journal | JSON (`txn.json`) | `<instance-root>/.gtnh-updater/txn/<TxnId>/` [Approvato M2-A] |
| Marker dell'istanza | JSON | `<instance-root>/.gtnh-updater/instance.json` [Approvato M2-A; il nome del file è una Proposta] |
| Stato nightly | JSON | dentro l'istanza (F38). Compatibilità con il file `.gtnh-nightly-state.json` della v0.5: **[Aperto]**, vedi §11 |

---

## 6. Transaction Engine — specifica (implementazione in M4)

### 6.1 Collocazione e identità [Approvato M2-A]

```text
<instance-root>/.gtnh-updater/
├── instance.json            # { schema_version, instance_id: UUID, created_at }
└── txn/<TxnId UUID>/
    ├── txn.json
    ├── snapshot/            # contenuto dell'istanza spostato fuori
    ├── staging/             # contenuto nuovo pronto per l'apply
    └── tmp/                 # file temporanei di Write e del journal
```

- `.gtnh-updater` è **sempre escluso**: dallo snapshot, dallo scope del piano, dalle op di apply, dalla verifica post-update e dai preserve set. La validazione del piano e del journal rifiuta qualunque `RelPath` sotto `.gtnh-updater`.
- **Identità**: il journal registra `{ canonical_path, instance_id }`. Al recovery:
  - entrambi coincidono → procedi;
  - path diverso (istanza spostata), UUID diverso o marker assente → `IdentityMismatch` → **[Deciso U7]** *Ispeziona*, oppure *Riprendi rollback comunque* con conferma esplicita.
- **[Proposta]** Il marker viene creato alla prima transazione e non viene mai riscritto; un marker corrotto equivale a un marker assente.

### 6.2 Contenuto di `txn.json` [Proposta, con i campi di errore richiesti da M2-D]

```jsonc
{
  "schema_version": 1,
  "txn_id": "UUID",
  "tool_version": "0.1.0",
  "created_at": 1764590000000,
  "root": { "canonical_path": "/srv/gtnh", "instance_id": "UUID" },
  "kind": "Update",                                 // Update | Revert
  "plan_digest": "sha256 del piano approvato",
  "state": "RollingBack",
  "state_history": [ { "state": "Created", "at": 0 } ],
  "ops": [
    { "seq": 1, "phase": "Snapshot", "op": { "Move": { "from": "mods", "to": ".gtnh-updater/txn/<id>/snapshot/mods" } },
      "status": "Done", "atomic": true, "pre": { "from": "Dir", "to": "Absent" } }
  ],
  "errors": [                                       // M2-D: fase e dettagli di ogni errore
    { "at": 0, "state": "Applying", "phase": "Apply", "op_seq": 7,
      "kind": "Io", "detail": "…", "os_code": 32 }
  ],
  "previous_snapshot": { "txn_id": "UUID", "status": "Retained" }   // Retained | PurgePending | Purged
}
```

- `seq` è monotono; i path sono `RelPath` relativi alla radice; `pre` è lo stato osservato prima dell'Intent.
- `errors` è **append-only**: ogni errore aggiunge un record, nessuno viene cancellato.
- **Persistenza**: `tmp/txn.json.tmp` → `fsync` → `rename` → `fsync` della directory (su Windows vedi rischi).

### 6.3 Operazioni

| Op | Fase ammessa | Semantica | Undo |
|---|---|---|---|
| `Move{from,to}` | Snapshot, Apply | `rename` sullo stesso filesystem; `to` non deve esistere | `rename(to→from)` |
| `CopyThenDelete{from,to,manifest}` | Snapshot, Apply | **[Deciso U6]** su `EXDEV` / `ERROR_NOT_SAME_DEVICE`: copia, `fsync`, manifest degli hash nel journal, verifica, poi delete della sorgente; `atomic:false` | ricopia o rimuovi secondo il `manifest` (§6.6) |
| `Write{path, sha256}` | Apply | tmp in `.gtnh-updater/txn/<id>/tmp/` → `fsync` → `rename`; `path` deve essere assente prima | rimuovi se l'hash coincide |
| `Delete{path}` | **solo dopo `Committed`** (purge) | rimozione definitiva | nessuno |

**[Approvato M2-D]** Togliere dati dall'istanza significa spostarli nello snapshot; la cancellazione definitiva avviene **solo dopo il commit**.

**[Proposta P-D1]** I file temporanei del tool, che non sono mai dati dell'istanza (`staging/`, `tmp/`), possono essere rimossi anche dopo `RolledBack` o `Failed`, perché non contengono nulla dell'utente. Senza questa eccezione, ogni update fallito lascerebbe lo staging (centinaia di MB) fino a una pulizia manuale.

**Regola di protezione (invariante validata nel domain)**: ogni op di Apply che rende irraggiungibile un contenuto esistente è preceduta da un'op di Snapshot `Done` che ha spostato quel percorso o un suo antenato.

### 6.4 State machine [Approvato M2-D; tabella completa = Proposta]

Le fasi di `Applying` comprendono, nell'ordine, la mappatura della pipeline M5 della roadmap: **Snapshot → Apply → RestoreCustom → Patch → Verify**.

```mermaid
stateDiagram-v2
  [*] --> Created
  Created --> Preparing
  Preparing --> Prepared
  Prepared --> Applying
  Applying --> Committed
  Created --> Failed : errore o annullamento (istanza intatta)
  Preparing --> Failed : errore o annullamento (istanza intatta)
  Prepared --> Failed : errore o annullamento (istanza intatta)
  Applying --> RollingBack : errore, verifica fallita, cancel
  RollingBack --> RolledBack : undo completo
  RollingBack --> RollingBack : errore durante il rollback (registrato, recuperabile)
  Committed --> [*]
  RolledBack --> [*]
  Failed --> [*]
```

- **`Preparing`**: preflight (spazio, istanza in esecuzione, lock), staging dentro `txn/<id>/staging/`, scrittura delle op nel journal. **L'istanza non viene toccata.**
- **Snapshot in `Applying`** **[Proposta P-D3]**. Con la semantica M2-D ("errore prima dell'apply = nessun rollback"), gli spostamenti dello snapshot, che modificano l'istanza, devono stare **dentro** `Applying`, come prima sotto-fase. Così:
  - uno snapshot fallito a metà va in `RollingBack`, e le cartelle già spostate tornano al loro posto (R1, R2);
  - prima di `Applying` l'istanza è intatta per costruzione, e `Failed` non richiede alcun undo.

  Questa è la scelta che rende compatibili "nessun rollback prima dell'apply" e "snapshot prima di ogni modifica distruttiva".
- **`Failed`**: terminale, solo da `Created`/`Preparing`/`Prepared`. **Invariante**: il journal di una transazione `Failed` non ha op di Snapshot o Apply in stato `Intent` o `Done`. La causa (`Error` o `Cancelled`) e i dettagli finiscono in `errors`.
- **Errore durante il rollback**: lo stato **resta `RollingBack`**, l'errore viene aggiunto a `errors`, l'op resta `Done`. La transazione è recuperabile con *Riprendi rollback* oppure *Ispeziona*.
- **Tipizzazione**:
  - domain: `TxnState::transition(self, TxnEvent) -> Result<TxnState, InvalidTransition>` con una tabella chiusa;
  - core: handle typestate (`Txn<Prepared>::apply(self, ApprovedPlan)`) e `RecoveredTxn` ricostruito dal journal;
  - nessun setter di stato pubblico.

### 6.5 Commit e snapshot precedente

1. Tutte le op Apply sono `Done` e la verifica è passata → `Committed` (fsync).
2. **Dopo il commit**: lo snapshot del commit precedente diventa `PurgePending` → purge con `Delete` → `Purged` (R3). Se ci sono file estranei serve la conferma U5; senza conferma lo snapshot resta `Retained`.
3. Lo snapshot appena creato resta come "ultimo snapshot per il rollback" (F22/F23). Il revert è a sua volta una transazione (`kind: Revert`).
4. Se all'avvio un journal `Committed` ha `PurgePending`, il purge riprende; è idempotente, perché `Delete` su un percorso assente non fa nulla.
5. Senza conferma U5 si accumula **al massimo uno snapshot trattenuto per ogni update**: la UI li elenca con lo spazio occupato e il preflight dello spazio ne tiene conto.

### 6.6 Rollback idempotente e recovery [Approvato M2-D; tabella = Proposta]

Si percorrono le op in ordine inverso. Per ogni op `Intent` o `Done` si osserva il filesystem prima di agire:

| Op | Osservazione | Azione |
|---|---|---|
| `Move` | `to` c'è, `from` no | `rename(to→from)` → `Undone` |
| | `from` c'è, `to` no | mai eseguita → `Undone` |
| | entrambi presenti / entrambi assenti | **errore registrato, resta `RollingBack`** (mai sovrascrivere) |
| `CopyThenDelete` | `from` completo, oppure manifest non ancora scritto | rimuovi `to` → `Undone` |
| | `from` parziale o assente, `to` completo | ricopia, verifica, rimuovi `to` → `Undone` |
| | nessuno dei due completo | errore registrato, resta `RollingBack` |
| `Write` | `path` assente | `Undone` |
| | hash coincide | rimuovi → `Undone` |
| | hash diverso | errore registrato, resta `RollingBack` |

- **Idempotenza**: le op `Undone` vengono saltate; le altre vengono rivalutate osservando il filesystem. Rieseguire il rollback su un journal tutto `Undone` è un no-op.
- **Nessun completamento in avanti** **[Approvato M2-D]**.
- **Avvio**:

  | Stato del journal | Azione |
  |---|---|
  | `Created`, `Preparing`, `Prepared` | verifica l'invariante "nessuna op d'istanza" → `Failed` (causa `Interrupted`); nessun blocco [Proposta] |
  | `Applying` | → `RollingBack`, poi blocco finché l'utente sceglie *Riprendi rollback* o *Ispeziona* |
  | `RollingBack` | blocco con la stessa scelta |
  | `Committed` + `PurgePending` | riprende il purge |
  | `Committed`, `RolledBack`, `Failed` | nessun blocco |

- **Invariante di convergenza [Proposta]**: con soli crash e identità invariata, il recovery termina **sempre** in `Committed`, `RolledBack` oppure `Failed`; quest'ultimo solo se il crash avviene prima di `Applying`. Lo stato `RollingBack` persistente si raggiunge solo per interferenza esterna o identità diversa.

### 6.7 Baseline delle config (`.gtnh-config-baseline.zip`)

**Comportamento dell'originale** (confermato leggendo il codice, ROADMAP R15):

| Aspetto | Comportamento | Riferimento |
|---|---|---|
| Responsabilità | copia dello ZIP di config del modpack (asset del release GitHub `GT-New-Horizons-Modpack` per il config tag nightly) usata come **valore di riferimento** dal re-scan manuale delle modifiche di config. Per ogni chiave: `attuale = baseline` → l'utente non l'ha toccata; `attuale ≠ baseline` → modifica dell'utente da registrare come patch | `ConfigPatcher.ps1:1487-1499` |
| Chi la usa | **solo i canali nightly**. Il canale Release usa invece lo ZIP del pack precedente in cache | `ConfigPatcher.ps1:1265-1277`; `StableEngine.ps1:419-434` |
| Creazione e aggiornamento | in `Invoke-NightlyConfigSync`, subito dopo il download e il controllo dei byte `PK`, **prima** dell'estrazione e dell'applicazione delle config; `Copy-Item -Force` sovrascrive la precedente; un errore è solo loggato | `NightlyEngine.ps1:2366-2373` |
| Assenza | primo update con il tool: avviso "le tue modifiche di config verranno resettate"; nel re-scan → download dello ZIP dal tag in `.gtnh-nightly-state.json` | `NightlyEngine.ps1:421-433`; `ConfigPatcher.ps1:1279+` |
| Snapshot | **non** inclusa: lo snapshot nightly copre solo `mods`, `config`, `resources`, `scripts` | `NightlyEngine.ps1:481` |
| Rollback | **non** ripristinata | `NightlyEngine.ps1:3001-3075` |
| Cancellazione | mai, nemmeno nella transizione nightly → release | nessun riferimento di rimozione |
| Integrità | solo il controllo dei primi due byte (`PK`); nessun hash | `NightlyEngine.ps1:2347-2358` |

**Difetti che ne derivano**:
- Se l'estrazione fallisce dopo la copia, la baseline è già quella della versione nuova, mentre le config dell'istanza sono ancora le vecchie.
- Dopo un rollback la baseline resta quella della versione annullata. Il re-scan successivo scambia allora le differenze tra versioni per modifiche dell'utente, e le può registrare come patch.

**Ruolo nella riscrittura**:
- **[Deciso D3]** La baseline legacy non viene né letta né importata (le patch legacy sono escluse).
- **[Proposta]** Non viene nemmeno toccata: non sta nello snapshot scope di nessun piano, perché non è contenuto del pack. Resta nella radice come file estraneo, mai spostato né cancellato. M8 può elencarla tra gli artefatti legacy rilevati **[Aperto]**.

**Proposta per la baseline Rust (P-B1)**. Serve a F27, il rilevamento delle modifiche di config previsto in M5/M6.
- **Posizione**: `<instance-root>/.gtnh-updater/txn/<TxnId>/baseline/config.zip`, cioè la baseline appartiene alla **transazione che l'ha installata**.
- **Baseline corrente**: quella dell'ultima transazione `Committed`. Non c'è un file "corrente" da sovrascrivere.
- **Durante l'update**:
  - viene scritta in `Preparing`, dentro la directory della transazione, senza toccare l'istanza;
  - deve corrispondere all'artefatto verificato dalla pipeline, secondo le regole di integrità D4/U1/U2.
- **Snapshot**: non serve includerla. Sta sotto `.gtnh-updater`, che è sempre escluso dallo snapshot (M2-A), ed è già immutabile per transazione.
- **Rollback / `Failed`**: la transazione non arriva a `Committed`, quindi la baseline corrente resta automaticamente quella del commit precedente, senza alcun ripristino. Corregge entrambi i difetti sopra.
- **Commit e purge**:
  - al commit, la baseline nuova diventa quella corrente;
  - la baseline della transazione precedente si rimuove con il purge del suo snapshot (dopo il commit, M2-D);
  - se lo snapshot precedente resta `Retained` (U5), anche la sua baseline resta.
- **Revert dell'ultimo update**: anche il revert è una transazione; il suo commit ripunta alla baseline della transazione ripristinata, che va quindi trattenuta finché il suo snapshot è disponibile.
- **Release**: per uniformità, P-B1 propone di applicare lo stesso meccanismo anche al canale Release, al posto della cache del pack precedente, che può essere stata potata. **[Proposta, da confermare in M5]**

---

## 7. Gestione degli errori [Proposta]

```mermaid
flowchart LR
  VE[ValidationError] --> DE[DomainError] --> CE[CoreError]
  FE[FsError] --> CE
  HE[HttpError] --> CE
  IE[IntegrityError] --> CE
  TE[TxnError] --> CE
  RE[RecoveryError] --> CE
  CfE[ConfigError] --> CE
  PE[PlatformError] --> CE
  CE --> UFE[UserFacingError] --> TUI
  CE --> REC[TxnErrorRecord nel journal]
  CE --> LOG[tracing span]
```

| Enum | Crate | Varianti principali |
|---|---|---|
| `ValidationError` | domain | `RelPath`, `Hash`, `Version`, `ModId`, `ProfileName`, `ReleaseLabel` |
| `DomainError` | domain | `InvalidTransition{from, event}`, `PlanNotApprovable{missing}`, `UnprotectedOp{seq, path}`, `ReservedPath{path}` (`.gtnh-updater`), `InvalidJournal` |
| `FsError` | core | `Io{op, path, source}`, `CrossDevice`, `SharingViolation` (ritentabile), `DiskFull` |
| `HttpError` | core | `Timeout`, `Status{code}`, `Connect`, `HtmlInsteadOfBinary`, `Body`, sempre con l'URL senza query |
| `IntegrityError` | core | `Mismatch`, `HashUnavailable{after_retries}` (U1/U2 → blocco). Il pack senza `.sha256` (D4) è un **avviso**, non un errore |
| `TxnError` | core | `Journal`, `Op{seq}`, `Domain`, `Locked` |
| `RecoveryError` | core | `IdentityMismatch`, `Conflict{seq, path}`, `MissingData{seq, path}` |
| `ConfigError` | core | `Parse{path, line}`, `Schema{field}`, `UnsupportedSchemaVersion{found}`, `Io` |
| `PlatformError` | core | `InstanceRunning`, `InsufficientSpace`, `LockHeld`, `Unsupported` |

- La catena delle cause è preservata con `#[source]`; gli span `tracing` portano `txn_id`, `phase` e `profile`.
- `CoreError → TxnErrorRecord`: è la serializzazione stabile richiesta da M2-D (stato, fase, `op_seq`, tipo, dettaglio, codice OS).
- `CoreError → UserFacingError { kind: ErrorKind, message, hint, recoverable }`. `anyhow` solo in `main`. I path nei log sono redatti (`~/…`, F47).

---

## 8. Stack e dipendenze

**Verifiche del 2026-12-01** (workspace di prova, resolver 3, `rust-version = "1.99.1"`, solo **macOS aarch64**):
- `cargo +1.99.1 check --workspace --all-targets` passa con **tutte** le dipendenze sotto, comprese `uuid` 1.29.3 e `hex` 0.4.3;
- `cargo deny`: advisories, bans e sources ok; licenses fallisce solo sui nostri crate senza licenza (§11);
- Windows e Linux non sono verificati finché non gira la CI.

| Crate | Versione | Dove | Stato | Note |
|---|---|---|---|---|
| `serde`, `thiserror` | 1.0.229, 2.0.21 | domain, core | **[Approvato M2-C]** M2 | |
| `serde_json` | 1.0.154 | core (dev: domain) | **[Approvato M2-C]** M2 | journal, cronologia, stato nightly (M2-B) |
| `tokio` | 1.54.1 | core | **[Approvato M2-C]** M2 | feature minime |
| `tracing`, `tracing-subscriber` | 0.1.44, 0.3.23 | core, tui | **[Approvato M2-C]** M2 | |
| `anyhow` | 1 | tui | **[Approvato M2-C]** M2 | |
| `proptest`, `tempfile` | 1.12.0, 3.27.0 | dev | **[Approvato M2-C]** M2 | |
| `uuid` | 1.29.3 (rust-version 1.89) | domain (`serde`, **senza** default features: nessun `getrandom` nel domain, verificato); core (`v4`) | **[Proposta P-C1]** M2 | introdotta dalla decisione M2-A |
| `hex` | 0.4.3 | domain | **[Proposta P-C1]** M2 | vedi sotto |
| `semver` | 1.0.28 | — | **non usato** | dimostrato inadatto (§4.2) |
| `toml` | 1.2.3 | core | **[Approvato M2-B]**, introdotto in M3 | |
| `reqwest` | 0.13.5 | core | M3 | con rustls usa `aws-lc-rs`: build su Windows **non verificata** (§11) |
| `sha2`, `sha1` | 0.11.3, 0.11.0 | core | M3 | |
| `directories` | 6.0.0 | core | M3 | |
| `insta`, `wiremock` | 1.49.0, 0.6.5 | dev | M3 | licenza di `wiremock` accettata da `cargo deny` |
| `tracing-appender` | 0.2.5 | tui | M3 | `max_log_files(n)` esiste, ma conta file ruotati per tempo, non esecuzioni: per i 20 log per esecuzione dell'originale serve una pulizia nostra |
| `zip` | 9.9.0 | core | M5 | solo `enclosed_name()`, feature `deflate` |
| `ratatui`, `crossterm` | 0.30.2, 0.29.0 | tui | M7 (in M2 non servono: `main` stampa la versione) | |
| `futures`, `assert_fs` | 0.3.34, 1.1.4 | core / dev | **[Approvato M2-C] rinviati** | introdotti solo se servono |

**`hex` (M2-C: non escluso senza motivo)**. Non c'è un motivo concreto per escluderlo:
- 0 dipendenze, licenza MIT/Apache, compila su 1.99.1;
- l'unico difetto è che non dichiara `rust-version`, irrilevante con resolver 3 e verifica in CI.

Ne servono decodifica e codifica per `Sha256`/`Sha1` già in M2. **P-C1** propone di usarlo nel domain, invece di scrivere a mano il codice esadecimale. L'allowlist del domain diventa `hex serde thiserror uuid`.

---

## 9. CI e qualità

**[Deciso D12]** `rust-toolchain.toml` = `1.99.1`, `rust-version = "1.99.1"`, edition 2024.

**Configurazione dei lint [Proposta]**:
- `[workspace.lints.rust] unsafe_code = "forbid"`;
- `[workspace.lints.clippy]` con `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `dbg_macro` = `"deny"`;
- `clippy.toml`: `allow-unwrap-in-tests = true`, `allow-expect-in-tests = true`.

**Verificato**: questa esenzione non copre le funzioni helper in `tests/*.rs`. Ogni file di test di integrazione inizia quindi con `#![allow(clippy::unwrap_used, clippy::expect_used)]`.

**Job** (trigger: push sul branch M2, `pull_request` verso `main`) **[Deciso D9]** bloccanti su 3 OS:

| Job | OS | Comando |
|---|---|---|
| fmt | ubuntu | `cargo fmt --all --check` |
| clippy | ubuntu, windows, macos | `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| test | ubuntu, windows, macos | `cargo test --workspace --locked` |
| deny | ubuntu | `cargo deny check`, con l'azione che usa il binario precompilato (`cargo-deny` 0.22 richiede Rust 1.95 per compilare) |
| toolchain | ubuntu | `rust-toolchain.toml` = `rust-version` = 1.99.1. Toolchain e MSRV coincidono, quindi gli altri job **sono** la verifica MSRV |
| architecture | ubuntu | `bash ci/arch-check.sh` |

**`ci/arch-check.sh`**:

```bash
set -euo pipefail
# Output catturato prima del grep: con pipefail, `grep -q` in pipe può causare SIGPIPE su cargo tree,
# e un `!` davanti a una pipeline non attiva `set -e`.
core_deps=$(cargo tree -p gtnh-core -e normal,build --target all --prefix none --format '{p}')
if grep -qE '^(ratatui|crossterm) v' <<<"$core_deps"; then echo "FAIL: core dipende da ratatui/crossterm"; exit 1; fi
domain_direct=$(cargo tree -p gtnh-domain -e normal --depth 1 --prefix none --format '{p}' | tail -n +2 | awk '{print $1}' | sort -u | tr '\n' ' ')
if [ "$domain_direct" != "hex serde thiserror uuid " ]; then echo "FAIL: dipendenze di domain: $domain_direct"; exit 1; fi
tui_direct=$(cargo tree -p gtnh-tui -e normal --depth 1 --prefix none --format '{p}' | tail -n +2)
if grep -qE '^gtnh-domain v' <<<"$tui_direct"; then echo "FAIL: tui dipende direttamente da domain"; exit 1; fi
```

Lo script esatto qui sopra è stato eseguito nel workspace di prova, con `hex` e `uuid` nel domain: verde (exit 0) sul workspace pulito; rosso (exit 1) con `crossterm` in core, con `tokio` in domain e con `gtnh-domain` tra le dipendenze della TUI. L'allowlist e il terzo controllo valgono solo se P-C1 e P-A2 vengono approvate.

**`deny.toml` [Proposta]**:
- allowlist delle licenze: MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2/3, ISC, Unicode-3.0, Zlib, CDLA-Permissive-2.0, MPL-2.0, OpenSSL;
- `multiple-versions = "warn"`;
- crate del workspace con `publish = false` e `[licenses.private] ignore = true`.

**[Deciso U9]** Push del solo branch M2, PR in bozza verso `main`, nessun merge; i job verdi vengono controllati a mano.

---

## 10. ADR da creare

Formato di ogni ADR: Stato · Problema · Contesto · Alternative · Decisione · Conseguenze (+/−).

**0001 — Workspace a tre crate** · Proposta (struttura da ROADMAP §3.1)
- *Problema*: i confini tra moduli devono essere imposti, non solo convenuti.
- *Contesto*: l'originale non ha confini reali, tutto nello scope `$script:` (R13).
- *Alternative*: crate unico con moduli; 4+ crate.
- *Decisione*: domain, core, tui.
- *Conseguenze*: + il compilatore e la CI verificano i confini · − più manifest e re-export da mantenere.

**0002 — Domain puro e API `core::app`** · Proposta
- *Problema*: la TUI non deve toccare filesystem o rete.
- *Contesto*: snapshot test della TUI (M7).
- *Alternative*: la TUI chiama direttamente i servizi.
- *Decisione*: `Command`/`Event`; la TUI senza dipendenza diretta da domain.
- *Conseguenze*: + TUI testabile con eventi finti · − i tipi esposti vanno re-esportati.

**0003 — Modello asincrono** · Proposta
- *Problema*: I/O misto con progresso in tempo reale.
- *Contesto*: download paralleli; fault injection deterministica in M4.
- *Alternative*: tutto async; tutto con thread.
- *Decisione*: tokio per la rete, motore txn sincrono in `spawn_blocking`, TUI con `try_recv`.
- *Conseguenze*: + nessun `await` tra Intent e operazione · − due modelli di esecuzione da conoscere.

**0004 — Canali e versioni** · Accettata per i canali (D2); Proposta per `GtnhVersion` e `ReleaseEntry`
- *Problema*: rappresentare release e nightly e ordinare le versioni.
- *Contesto*: formati reali con RC maiuscole e minuscole e una "Beta" senza suffisso (§0).
- *Alternative*: crate `semver`; tipo derivato dalla sola stringa.
- *Decisione*: §4.2.
- *Conseguenze*: + ordinamento corretto, dimostrato da test · − parser e ordinamento da mantenere a mano.

**0005 — Storage, config e profili** · Accettata (D1, D3, M2-B)
- *Problema*: dove e in che formato salvare lo stato.
- *Contesto*: l'originale è portable e usa JSON; D3 esclude la migrazione.
- *Alternative*: solo JSON; file unico per tutti i profili.
- *Decisione*: §5.3.
- *Conseguenze*: + config leggibile e modificabile a mano; `schema_version` permette migrazioni future · − due formati da gestire; gli utenti della v0.5 rifanno il wizard.

**0006 — Journal transazionale** · Accettata nei principi (§3.3, M2-D); Proposta nei dettagli (P-D1, P-D3, tabelle §6.4 e §6.6)
- *Problema*: un update interrotto non deve lasciare l'istanza in uno stato misto.
- *Contesto*: R1–R6.
- *Alternative*: snapshot ZIP; copia completa; snapshot copy-on-write del filesystem.
- *Decisione*: §6.
- *Conseguenze*: + R1–R6 impossibili per costruzione; errori tracciati nel journal · − spazio occupato dagli snapshot; atomicità garantita solo per singola operazione.

**0007 — Integrità dei download** · Accettata (D4, U1, U2, U8)
- *Problema*: alcuni artefatti non hanno hash pubblicati.
- *Contesto*: i pack 2.9.2 non hanno `.sha256`; Maven pubblica solo `.sha1`.
- *Alternative*: blocco sempre; validazione strutturale dello ZIP.
- *Decisione*: avviso / conferma / blocco secondo D4, U1, U2.
- *Conseguenze*: + nessun fallback silenzioso · − pack non verificati installati (rischio accettato con D4).

**0008 — Filesystem e identità della radice** · Accettata (M2-A, U6, U7); Proposta per i dettagli di `fsx`
- *Problema*: `rename` affidabili, fallback cross-FS, riconoscere la radice al recovery.
- *Contesto*: container e pannelli di hosting, file bloccati su Windows.
- *Alternative*: directory accanto all'istanza; ID di file dell'OS.
- *Decisione*: §6.1.
- *Conseguenze*: + stesso filesystem nel caso normale; nessun `unsafe` · − `.gtnh-updater` finisce nei backup dei pannelli; il marker viene copiato insieme all'istanza (mitigato dal confronto col path).

**0009 — Error handling** · Proposta
- *Problema*: diagnostica utile senza perdere il tipo dell'errore.
- *Contesto*: l'originale converte gli errori in avvisi e prosegue (R6, R8).
- *Alternative*: `anyhow` ovunque; un unico enum.
- *Decisione*: §7.
- *Conseguenze*: + errori persistiti nel journal e azioni della UI tipizzate · − più tipi e conversioni.

**0010 — Toolchain, lint e CI** · Accettata per i vincoli (D9, D12, U9); Proposta per i dettagli
- *Problema*: qualità costante su 3 OS.
- *Contesto*: sviluppo su macOS.
- *Alternative*: job MSRV separato; branch protection.
- *Decisione*: §9.
- *Conseguenze*: + regressioni di piattaforma viste subito · − CI più lenta; `allow` obbligatorio nei test di integrazione; gate U9 controllato a mano.

**0011 — Politica delle dipendenze** · Accettata (M2-C) + Proposta P-C1
- *Problema*: superficie delle dipendenze piccola e verificata.
- *Contesto*: ROADMAP §3.2, MSRV 1.99.1.
- *Alternative*: tutto lo stack subito.
- *Decisione*: introduzione per milestone, resolver 3, `cargo deny`, `semver` non usato (dimostrato).
- *Conseguenze*: + ogni dipendenza ha un motivo scritto · − l'ADR va aggiornato a ogni milestone.

---

## 11. Coerenza con la roadmap, rischi, questioni aperte

### Allineamento con `ROADMAP.md` revisionata

Corrette in roadmap (M2-E e seconda revisione, registro §10):
- M3, M8, F03, F04, F44;
- D5/U8, M10 con macOS, U3/U4, D1–D4 marcate come decise, §3.2 sul formato;
- conteggio dei file (18) con `Version.ps1`;
- `.gtnh-config-baseline.zip` e nuovo difetto **R15** (incluso nella revisione di M9);
- `semver` tolto da §3.1;
- fixture di config v2 tolte da §7 (D3);
- test manuali anche su macOS.

**Due punti della roadmap restano disallineati con M2-D. Non li ho modificati, perché non rientravano nelle incoerenze confermate:**
1. **§3.3** "all'avvio, un journal non `Committed` blocca ogni operazione": con M2-D un journal `RolledBack` o `Failed` (istanza intatta) non deve bloccare. Proposta di testo: "un journal in `Applying` o `RollingBack` blocca…".
2. **M4, gate (c)** "porti a `RolledBack` o `Committed`": con M2-D un crash prima di `Applying` porta a `Failed`. Proposta di testo: "…a `Committed`, `RolledBack` o, solo per crash prima dell'apply, `Failed`".

### Questioni aperte (non bloccano M2)

- D5 oltre U8; D6, D7, D8, D10, D11.
- U3/U4: stato sconosciuto.
- Licenza del progetto: va scelta prima di M10.
- Compatibilità dello stato nightly con il file della v0.5 (F38 dice "formato compatibile"): D3 non lo copre.
- Riferimenti a una specifica esterna (§3, §14, §16, §17.10, "regola 12"): senza fonte.
- **Fixture di M1 inesistenti**: il gate di M3 ("test di parsing sulle fixture reali di M1") e la strategia di test (§7, "Contratto") dipendono da `fixtures/`, che non esiste perché il progetto è stato ricreato da zero. Va deciso **dove** vengono raccolte (proposta: all'inizio di M3, dalle fonti live come la version history di §0). Non l'ho corretto in roadmap, perché è una decisione e non un'incoerenza di testo.
- **Stato nightly "compatibile"** (F38, M6): con D3 non è chiaro se il nuovo tool debba leggere il `.gtnh-nightly-state.json` scritto dalla v0.5. Quel file sta dentro l'istanza e non è config: D3 non lo copre in modo esplicito.
- Baseline legacy: va elencata tra gli artefatti rilevati in M8?

### Rischi tecnici

| Rischio | Mitigazione |
|---|---|
| Su Windows manca l'`fsync` della directory dopo il `rename` del journal | il journal resta valido, vecchio o nuovo; valutare `MoveFileExW(WRITE_THROUGH)` in M4 (richiederebbe `unsafe`, oggi `forbid`) |
| `aws-lc-rs` su Windows | primo job CI di M3; ripiego su `ring` |
| `.gtnh-updater` dentro le istanze gestite da pannelli | documentazione; purge U5 |
| Case-insensitivity di Windows e macOS nello scope dello snapshot | confronto case-insensitive [Proposta], test in M4 |
| Grammatiche di nightly e `side` non confermate | test sulle fonti live in M3 |

---

## 12. Criteri di chiusura di M2

1. clippy e test verdi su Windows, Linux e macOS nella PR in bozza (U9); fmt, deny, toolchain e `arch-check.sh` verdi.
2. `gtnh-domain` implementato secondo §4, con test per ogni invariante e proptest su `RelPath`, sull'ordinamento di `GtnhVersion` (inclusi i 5 casi reali di §4.2), sul round-trip esadecimale e sul round-trip serde del `Journal`.
3. `TxnState::transition` testato su tutte le coppie (stato, evento), comprese: `Failed` raggiungibile solo prima di `Applying`; errore in `RollingBack` che lascia lo stato invariato.
4. Validazione del journal: rifiuta un Apply non protetto da snapshot, un `Delete` prima di `Committed`, qualunque path sotto `.gtnh-updater`, e un journal `Failed` con op d'istanza.
5. `gtnh-core`: tipi di `app`, errori, `TxnErrorRecord` e trait `Fs` compilano; `Core` assente fino a M3.
6. `docs/ARCHITECTURE.md`, `docs/TRANSACTION_MODEL.md` e ADR 0001–0011 scritti e approvati.
7. Copertura di `gtnh-domain` ≥ 80% con `cargo llvm-cov` **[Proposta P-Q1]**: strumento nuovo, eseguito localmente o in un job non bloccante.

---

## Proposte (approvate il 2026-12-01 con il piano M2)

| Id | Proposta | Perché serve una decisione |
|---|---|---|
| **P-C1** | `uuid` (richiesta da M2-A) e `hex` nel domain da M2; allowlist `hex serde thiserror uuid` | dipendenze nuove nel crate puro |
| **P-D1** | `staging/` e `tmp/` (mai dati dell'istanza) rimovibili anche dopo `RolledBack`/`Failed` | M2-D dice "cancellazione definitiva solo dopo il commit": serve chiarire se vale anche per i file temporanei del tool |
| **P-D2** | Annullamento o approvazione negata prima dell'apply → `Failed` con causa `Cancelled` (nessuno stato nuovo) | gli stati sono fissati dalla roadmap |
| **P-D3** | Snapshot come prima sotto-fase di `Applying` | rende compatibili "nessun rollback prima dell'apply" e "snapshot prima di ogni modifica distruttiva" |
| **P-A2** | La TUI non dipende direttamente da `gtnh-domain` (solo re-export) | vincolo architetturale verificato in CI |
| **P-R1** | Allineare §3.3 e il gate (c) di M4 della roadmap a M2-D (testi in §11) | modifica alla roadmap fuori dal perimetro di M2-E |
| **P-Q1** | `cargo llvm-cov` per la copertura del domain | strumento nuovo |
| **P-B1** | Baseline delle config per transazione (§6.7), anche per il canale Release | cambia il modello dell'originale e tocca F27 |

Le altre voci marcate **[Proposta]** sono state implementate come descritte, salvo gli scostamenti elencati sotto.

---

## Note di implementazione (M2, 2026-12-01)

Scostamenti e precisazioni emersi scrivendo il codice. Nessuno cambia una decisione approvata.

1. **Dipendenze effettive di M2** (introduzione progressiva, M2-C).
   - domain: `serde`, `thiserror`, `hex`, `uuid`; per i test `proptest` e `serde_json`;
   - core: `gtnh-domain`, `thiserror`;
   - tui: `gtnh-core`.

   `tokio`, `tracing`, `tracing-subscriber` e `anyhow` non servono finché il core contiene solo tipi: arrivano in M3.
2. **Version history**: la pagina ha 43 voci, ma una ("April fools 2025", etichettata Stable) non è una versione. La fixture contiene 42 versioni (18 Stable, 16 Beta, 8 RC); il parser rifiuta quella voce.
3. **`ClientInstall.game_dir` è opzionale**: ATLauncher tiene mod e config nella radice dell'istanza, senza `.minecraft`.
4. **`ModDiff`** confronta i nomi file esatti e produce `to_download`, `unchanged`, `to_remove` e `custom_kept`. La distinzione aggiunta/aggiornata e le mod override richiedono `mod_basename`, che la roadmap colloca in M3.
5. **Approvazione (U5 + U8)**:
   - in modalità interattiva, senza la conferma del purge l'update prosegue e lo snapshot precedente resta `Retained`;
   - senza TTY, ogni conferma richiesta dai warning deve arrivare da un flag, altrimenti il piano non è approvabile e l'update è annullato.

   Senza file estranei il purge dello snapshot precedente avviene normalmente (R3).
6. **Eventi della transazione**: `BeginPrepare`, `PrepareDone`, `BeginApply`, `Commit`, `Abort` (errore, annullamento o crash rilevato al recovery), `RollbackDone`, `RollbackError`. `Abort` porta a `Failed` prima di `Applying` e a `RollingBack` durante `Applying`.
7. **Fasi del journal**: `Snapshot`, `Apply`, `Purge` (snapshot precedente, solo dopo `Committed` e con stato `PurgePending`) e `Cleanup` (`staging/` e `tmp/` propri, in qualunque stato terminale, P-D1).
   - `Undone` è definitivo e ammesso solo in `RollingBack`;
   - `Commit` richiede tutte le operazioni sull'istanza `Done`, `RollbackDone` tutte `Undone`.
8. **Lint nei test di integrazione**: oltre a `unwrap_used`/`expect_used` serve anche `clippy::panic` nell'`allow` iniziale di ogni file in `tests/`.
9. **Copertura** di `gtnh-domain`, misurata con `cargo llvm-cov`: 89,7% delle righe.

