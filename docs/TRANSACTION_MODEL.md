# Modello transazionale

Specifica del motore che verrà eseguito in M4. In M2 sono implementati, in `gtnh-domain::txn`, i tipi e
tutte le regole di validazione: il motore potrà solo produrre journal validi. Decisioni: ROADMAP §3.3,
M2-A, M2-D; dettagli nel design M2 §6.

## Obiettivo

Un update interrotto in qualunque punto non lascia l'istanza in uno stato misto. L'update nel suo
insieme è **recuperabile, non atomico**: ogni singolo `rename` sullo stesso filesystem è atomico, la
copia tra filesystem diversi no (`CopyThenDelete`, marcata non atomica).

## Directory della transazione

```text
<radice dell'istanza>/.gtnh-updater/
├── instance.json            # instance_id (UUID permanente)
└── txn/<TxnId>/             # un UUID per transazione
    ├── txn.json             # journal
    ├── snapshot/            # contenuto dell'istanza spostato fuori
    ├── staging/             # contenuto nuovo pronto per l'apply
    ├── baseline/            # baseline delle config installata da questa transazione
    └── tmp/                 # file temporanei
```

`.gtnh-updater` è sempre escluso da snapshot, piano e apply. Stare dentro la radice garantisce lo stesso
filesystem nel caso normale.

## Macchina a stati

```mermaid
stateDiagram-v2
  [*] --> Created
  Created --> Preparing : BeginPrepare
  Preparing --> Prepared : PrepareDone
  Prepared --> Applying : BeginApply
  Applying --> Committed : Commit
  Created --> Failed : Abort
  Preparing --> Failed : Abort
  Prepared --> Failed : Abort
  Applying --> RollingBack : Abort
  RollingBack --> RolledBack : RollbackDone
  RollingBack --> RollingBack : RollbackError
  Committed --> [*]
  RolledBack --> [*]
  Failed --> [*]
```

| Stato | Significato |
|---|---|
| `Preparing` / `Prepared` | Preflight (spazio, istanza in esecuzione, lock) e staging nella directory della transazione. **L'istanza non viene toccata** |
| `Applying` | Snapshot → Apply → RestoreCustom → Patch → Verify. Lo snapshot è la prima sotto-fase |
| `Committed` | Tutte le operazioni sull'istanza `Done` e verifica superata |
| `RollingBack` | Rollback in corso. Un errore durante il rollback lascia la transazione qui, recuperabile |
| `RolledBack` | Tutte le operazioni sull'istanza `Undone` |
| `Failed` | Errore, annullamento o crash prima di `Applying`: istanza intatta, nessun rollback |

## Journal (`txn.json`)

Campi: `schema_version` (1), `txn_id`, `tool_version`, `created_at`, `root` (path canonico + `instance_id`),
`kind` (`update` / `revert`), `plan_digest`, `state`, `state_history`, `ops`, `errors`,
`previous_snapshot`, `baseline`. Scrittura: `tmp/` → fsync → rename → fsync della directory.

Ogni operazione ha `seq` (consecutivo da 1), `phase`, `op`, `status` (`intent` → `done`, oppure
`undone`, definitivo) e `pre` (stato osservato di sorgente e destinazione prima dell'Intent).

| Operazione | Fase | Regola |
|---|---|---|
| `move` | Snapshot, Apply | Snapshot: dall'istanza alla propria `snapshot/`. Apply: dalla propria `staging/` all'istanza |
| `copy_then_delete` | Snapshot, Apply | Fallback su `EXDEV` (U6), non atomica; il `manifest` degli hash precede la cancellazione della sorgente |
| `write` | Apply | File nuovo, scritto tramite `tmp/` |
| `delete` | Purge, Cleanup | Purge: solo lo snapshot precedente, dopo `Committed`. Alla scrittura lo snapshot deve essere `purge_pending`; in lettura sono accettati `purge_pending` e `purged`; `retained` è rifiutato (U5). Cleanup: solo la propria `staging/` e `tmp/`, in uno stato terminale |

**Protezione**: un'operazione di apply su un percorso occupato deve essere coperta da almeno uno snapshot non
annullato (stesso percorso o un antenato, confronto per segmento e case-insensitive ASCII). Può diventare `done`
solo se uno snapshot coprente è `done`. Togliere dati dall'istanza significa spostarli nello snapshot.

Ogni modifica verifica le regole della parte che cambia. Ogni lettura da disco esegue la verifica completa
dell'intero journal: un file manomesso o incoerente (per esempio `failed` con operazioni sull'istanza,
sequenze non consecutive, `schema_version` sconosciuta) viene rifiutato.

**Contratto su `pre`**: il journal si fida di `pre` e non può osservare il filesystem. Il core deve osservare
la destinazione prima dell'Intent e al recovery (M3/M4). Un errore di lettura dei metadati non può diventare
`Absent`.

## Validazione della cronologia e degli errori

- **Cronologia**: parte da `Created`, finisce nello stato attuale e ogni coppia di stati consecutivi
  corrisponde a un evento della tabella. Gli istanti non decrescono e nessuno precede `created_at`.
- **Record di errore**: `kind` non è vuoto né composto solo da spazi, anche in deserializzazione. `op_seq`,
  se presente, esiste in `ops`. `state` compare nella cronologia.
- **Stato e operazioni**: `Committed` richiede tutte le operazioni sull'istanza `Done`; `RolledBack` richiede
  tutte `Undone`. `Undone` è definitivo e si ottiene solo in `RollingBack`.

## Avvio e recovery

## Rollback idempotente

Si percorrono le operazioni in ordine inverso osservando il filesystem prima di ogni azione:

| Operazione | Osservazione | Azione |
|---|---|---|
| `move` | `to` presente, `from` assente | `rename(to → from)`, poi `undone` |
| | `from` presente, `to` assente | mai eseguita, `undone` |
| | entrambi presenti o entrambi assenti | errore registrato, resta `RollingBack` |
| `copy_then_delete` | sorgente completa, o manifest non ancora scritto | rimuovi `to`, `undone` |
| | sorgente parziale, `to` completo | ricopia e verifica, rimuovi `to`, `undone` |
| | nessuno completo | errore registrato, resta `RollingBack` |
| `write` | `path` assente | `undone` |
| | hash uguale | rimuovi, `undone` |
| | hash diverso | errore registrato, resta `RollingBack` |

Le operazioni `undone` vengono saltate: rieseguire il rollback converge sempre allo stesso risultato.

Il journal impone l'ordine inverso. Uno snapshot può diventare `undone` solo quando tutti gli apply che
sovrascrivono un percorso da esso coperto sono già `undone`, a meno che un altro snapshot valido li copra ancora
(motivo `SnapshotUndoneBeforeDependentApply`). Senza questa regola il motore potrebbe scrivere un journal che il
recovery non riesce a rileggere (revisione finale di M2, F2). Un proptest verifica che ogni journal accettato dai
mutatori superi anche `validate`.
Non esiste completamento in avanti di un update interrotto.

## Avvio e recovery

| Journal trovato | Azione |
|---|---|
| `created`, `preparing`, `prepared` | → `failed` (causa `interrupted`), nessun blocco |
| `applying` | → `rolling_back`, poi blocco finché l'utente sceglie *Riprendi rollback* o *Ispeziona* |
| `rolling_back` | blocco con la stessa scelta |
| `committed` con snapshot precedente `purge_pending` | riprende il purge (idempotente) |
| `committed`, `rolled_back`, `failed` | nessun blocco |

Se path canonico o `instance_id` non coincidono (U7): *Ispeziona*, oppure *Riprendi rollback comunque*
con conferma esplicita.

**Invariante di convergenza** (gate della M4): con soli crash e identità invariata, il recovery termina in
`Committed`, `RolledBack` o, solo per un crash prima di `Applying`, `Failed`.

## Snapshot precedente e baseline

- Lo snapshot dell'ultimo commit resta come "ultimo snapshot per il rollback" fino al commit successivo.
- Dopo il nuovo commit passa a `purge_pending` e poi a `purged` (R3). Se contiene file estranei al pack,
  il purge richiede conferma (U5); senza conferma resta `retained`.
- La baseline delle config (P-B1) appartiene alla transazione che l'ha installata: quella valida è la
  baseline dell'ultimo commit. Rollback e fallimenti non richiedono alcun ripristino.
