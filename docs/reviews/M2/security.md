# Security review di M2 (tipi del filesystem e dei dati)

- Branch: `review/security`, base `7342913` (= `m2-architecture`).
- Perimetro: `RelPath`, `is_reserved` / `is_same_or_under`, `FileName`, `ModId`, `ModMetadata::new`, `Journal`, `SafeUrl`, `serde(try_from)`.
- Nessuna modifica al codice sorgente. Le sonde sono test temporanei non committati, eseguiti con `cargo test -p gtnh-domain` e, per `SafeUrl`, con un modulo temporaneo poi ripristinato (`git checkout`).
- Piattaforma di esecuzione: macOS (APFS, case-insensitive). I comportamenti specifici di Windows (device names, 8.3) sono **derivati dalla documentazione Windows, non osservati**: vanno verificati su Windows in M3/M4.

## Riepilogo

| Severità | Numero |
|---|---|
| CRITICAL | 0 |
| HIGH | 3 |
| MEDIUM | 5 |
| LOW | 4 |

I tre più gravi: F1 (`SafeUrl` conserva le credenziali), F2 (nomi riservati Windows incompleti), F3 (short name 8.3 `GTNH-U~1` non riconosciuto come directory riservata).

Nota: F12 (MEDIUM) è emerso dalla sonda di deserializzazione, il percorso reale del recovery. Le sonde di deserializzazione (`serde_json::from_value::<Journal>`) sono state eseguite su journal costruiti con i builder e poi modificati nel JSON.

## Findings

### F1 — HIGH — `SafeUrl` conserva le credenziali `user:pass@`
- **File:** `crates/gtnh-core/src/app/error.rs:105-108`
- **Vettore:** `SafeUrl::new("https://user:s3cret@example.com/a?token=1#f")`
- **Osservato:** `"https://user:s3cret@example.com/a"`. Query e frammento vengono rimossi, lo user-info no.
- **Impatto:** la password finisce in log, messaggi d'errore e `txn.json`, che è persistito in chiaro nell'istanza.
- **Correzione:** rimuovere anche la parte `userinfo` (tra `://` e l'ultimo `@` prima del primo `/`), oppure rifiutare le URL con `@` nell'authority. Aggiungere un test di regressione con `user:pass@`.

### F2 — HIGH — Nomi riservati Windows incompleti
- **File:** `crates/gtnh-domain/src/ids/rel_path.rs:101-104, 119-125`
- **Vettori accettati da `RelPath::parse`:** `COM0`, `COM¹`, `COM²`, `COM³`, `LPT¹`, `LPT²`, `LPT³`, `CONIN$`, `CONOUT$`, `conin$.txt`, `CON .txt`, `NUL .jar`.
- **Osservato:** tutti accettati (sonda). `CON.txt`, `con`, `COM1 `, `x.` correttamente rifiutati.
- **Fonte:** la pagina Microsoft "Naming Files, Paths, and Namespaces" elenca `COM0` e `COM1`-`COM9`, `LPT1`-`LPT9` e i superscript `¹²³` per COM e LPT. `LPT0` non compare nell'elenco. `CON .txt` e `NUL .jar` (spazio prima dell'estensione) non sono verificati su Windows: vanno testati in M3.
- **Impatto:** Windows tratta `COM¹`, `LPT¹` ecc. come device e `CONIN$`/`CONOUT$` come handle di console. Un path del manifest puntato lì può far scrivere su una porta seriale, bloccare il processo (lettura da `CONIN$`) o non produrre il file atteso.
- **Correzione:** aggiungere `COM0 COM¹ COM² COM³ LPT¹ LPT² LPT³ CONIN$ CONOUT$` all'elenco, e normalizzare il nome prima del confronto (rimuovere lo spazio finale dello stem) per coprire `CON .txt`. Gestire il confronto prima del primo `.` anche per questi nomi. Test di regressione per ciascuno.

### F3 — HIGH — Short name 8.3 di `.gtnh-updater` non riconosciuto
- **File:** `crates/gtnh-domain/src/ids/rel_path.rs:71-75` (`is_reserved`), `:63-68` (`is_same_or_under`), `crates/gtnh-domain/src/txn/journal.rs:350-356, 369-380`
- **Vettori accettati:** `GTNH-U~1/txn/<id>/txn.json` come destinazione di `Apply::Move` e `Apply::Write` (sonda: accettati). Anche `GTNH-U~1/x` è un `RelPath` valido.
- **Impatto:** su Windows con generazione dei nomi 8.3 attiva, `GTNH-U~1` punta a `.gtnh-updater`. Un'apply può quindi sovrascrivere il journal o lo staging della transazione. Al recovery si rilegge un journal con contenuto controllato dal manifest.
- **Correzione:** `is_reserved` e i controlli dei journal non devono basarsi solo sul nome letterale. Rifiutare in `RelPath` i segmenti con la forma 8.3 (`NOME~N`, con `~` seguito da cifre) che potrebbero risolversi in `.gtnh-updater`, oppure, in M4, verificare il path risolto con `GetFinalPathNameByHandle`. Il rifiuto è conservativo e va deciso in ADR.
- **Stato:** non riprodotto su Windows. Da verificare in M3/M4.

### F4 — MEDIUM — Il journal si fida di `pre` per le destinazioni assenti
- **File:** `crates/gtnh-domain/src/txn/journal.rs:247-253, 526-539`
- **Vettore:** `push_op(Phase::Apply, Write{path:"mods/x.jar"}, PreState::new(Absent, Absent))` senza snapshot precedente. **Accettato.** Con `pre` = `File{size:10}` invece è rifiutato correttamente (`UnprotectedOp`).
- **Impatto:** se `txn.json` è manomesso o contiene un errore dell'engine che registra `Absent` per un file esistente, l'apply sovrascrive il file senza backup. Il rollback non può ripristinarlo.
- **Catena verificata (deserializzazione):** un journal con `Apply Move{from: <own>/staging/saves, to: saves}` e `pre = (Absent, Absent)`, poi `rolled_back`, poi `Cleanup Delete <own>/staging`, è accettato. La rimozione di staging dopo il rollback cancella ciò che l'apply ha spostato. Il danno a dati preesistenti richiede che `pre` sia falso e che il core non verifichi la destinazione, perché `Move` richiede che `to` non esista. Quindi la precondizione è: `txn.json` manomesso o un bug dell'engine nel registrare `pre`.
- **Correzione (M3/M4):** la validazione di dominio non può verificare lo stato del filesystem. Il core deve osservare la destinazione prima dell'Intent, confrontarla con `pre`, e rifiutare il recovery se diverge. Non ripetere `pre` come fonte di verità.

### F5 — MEDIUM — `is_reserved` controlla solo il primo segmento
- **File:** `crates/gtnh-domain/src/ids/rel_path.rs:71-75`
- **Vettore:** `mods/.gtnh-updater/x` accettato come destinazione di Apply (sonda) e come `snapshot_scope` nel piano.
- **Contraddizione:** l'intestazione di `journal.rs` (riga 11) dice "nessun percorso dell'istanza sotto `.gtnh-updater`". Il test `tests/ids.rs:81` afferma il contrario. `CLAUDE.md` dice "non può comparire nei percorsi dell'istanza".
- **Impatto:** una directory annidata con quel nome può essere creata o toccata dall'apply. Il rischio diretto è basso, ma la regola dichiarata non è applicata.
- **Correzione:** decidere la regola e allinearla. Se la regola è "in qualunque segmento", cambiare `is_reserved` e il test. Se è "solo alla radice", correggere il commento e `CLAUDE.md`.

### F6 — MEDIUM — Purge della transazione stessa accettato
- **File:** `crates/gtnh-domain/src/txn/journal.rs:318-332, 381-394`
- **Vettore:** `Journal::new(..., Some(PreviousSnapshot::new(own_id, Retained)))`, poi commit e `PurgePending`, poi `Purge Delete` di `txn_dir(own_id)`. **Accettato** (sonda).
- **Impatto:** lo snapshot della transazione appena committata viene cancellato. Il revert successivo non ha più i dati originali.
- **Correzione:** rifiutare in `Journal::new` e in `validate()` un `previous_snapshot.txn_id` uguale a `self.txn_id`.

### F7 — MEDIUM — Normalizzazione Unicode non applicata
- **File:** `crates/gtnh-domain/src/ids/rel_path.rs:25-31`
- **Vettore:** `"é.jar"` (NFC) e `"e\u{301}.jar"` (NFD) sono due `RelPath` distinti (sonda: uguaglianza `false`) e entrambi validi.
- **Impatto:** su macOS (APFS/HFS+) sono lo stesso file. Un piano con entrambi può sovrascrivere o collidere senza che il dominio lo rilevi.
- **Correzione:** rifiutare i path non NFC (controllo senza dipendenze esterne, perché ADR 0011 limita le dipendenze), oppure normalizzare in M3. Per la normalizzazione serve un'eccezione ADR.

### F8 — LOW — Nessun limite di lunghezza
- **File:** `crates/gtnh-domain/src/ids/rel_path.rs`, `crates/gtnh-domain/src/mod_info.rs:103`
- **Vettori accettati:** un segmento di 100.000 caratteri (sonda). `ModMetadata::new` con versione di 300 caratteri produce un JAR di 300+ byte.
- **Impatto:** errore di I/O a metà transazione (`ENAMETOOLONG` a 255 byte su Linux/macOS, limite UTF-16 su Windows). Non è un bypass, ma è un fallimento dopo lo snapshot.
- **Correzione:** limite per segmento (255 byte UTF-8) e totale (es. 4096), validati in `RelPath::parse` e in `FileName::parse`.

### F9 — LOW — Caratteri invisibili e fullwidth accettati
- **File:** `crates/gtnh-domain/src/ids/rel_path.rs:98, 106-118`
- **Vettori accettati:** `a\u{200b}b`, `a／b` (U+FF0F), `．．/x` (U+FF0E).
- **Verificato:** nessun traversal. I fullwidth non sono separatori su Windows, macOS o Linux, e `．．` è un nome semplice. Il rischio è di confondibilità visiva.
- **Correzione:** rifiutare i caratteri di formato Unicode (categoria Cf) e i caratteri non ASCII nei nomi di directory riservate. Facoltativo.

### F10 — LOW — Caratteri di controllo nell'URL sanificato
- **File:** `crates/gtnh-core/src/app/error.rs:105-108`
- **Vettore:** `SafeUrl::new("https://ex.com/a\n\u{1b}[31mX")` lascia `\n` ed ESC.
- **Impatto:** injection nei log (sequenze ANSI, righe finte).
- **Correzione:** rifiutare o sostituire i caratteri `is_control()` in `SafeUrl::new`.

### F12 — MEDIUM — Cronologia degli stati non verificata nella transizione
- **File:** `crates/gtnh-domain/src/txn/journal.rs:473-481` (`validate`)
- **Vettore (deserializzazione, accettato):** `state_history = [created, committed]`, `state = committed`, `previous_snapshot = purge_pending`, operazione `Purge Delete` su `txn_dir(PREV)`. Il journal non passa mai da `Applying`, ma autorizza la cancellazione dello snapshot precedente.
- **Vettore secondario (accettato):** `state = rolled_back` con cronologia `[created, rolled_back]`.
- **Causa:** `validate()` controlla solo il primo stato (`Created`) e l'ultimo (`== state`), non la catena delle transizioni.
- **Impatto:** lo snapshot precedente viene cancellato senza che la transazione abbia mai eseguito l'apply. Questo è un bypass delle regole di `TransactionModel`.
- **Correzione:** in `validate()` ripetere la catena con `TxnState::transition` su `state_history` e richiedere che sia coerente con `state`. Aggiungere un test di deserializzazione malformata.

### F11 — LOW — `FileName` accetta `.gtnh-updater`
- **File:** `crates/gtnh-domain/src/ids/file_name.rs:13-22`
- **Osservato:** `FileName::parse(".gtnh-updater")` valido. Convertito in `RelPath` è `is_reserved() == true`.
- **Impatto:** il controllo esiste in `Plan::new` (`plan.rs:111-118`) quindi oggi è coperto, ma il tipo non dovrebbe rappresentare un nome vietato.
- **Correzione:** in `FileName::parse` rifiutare i nomi che `RelPath::is_reserved` rifiuterebbe.

## Verificato e corretto (nessun finding)

- Traversal: `..`, `.`, `a//b`, `a/`, `/etc`, `\\server`, `\\?\C:\x`, `C:`, `a:b` (ADS), NUL/control: tutti rifiutati.
- Trailing dot/spazio (`x.`, `COM1 `): rifiutati. Reserved base (`CON`, `con`, `CON.txt`): rifiutati.
- `FileName` e `ModMetadata`: `ModId "a:b"` produce errore; `ModId "CON.x"` produce errore (lo stem `CON` viene catturato da `FileName`). `version` con `/` produce errore.
- Journal: `Purge` limitato a `txn_dir(previous)` (`TxnId` è un UUID, quindi nessun path arbitrario). `Cleanup` limitato a `staging/` e `tmp/` propri, confronto sensibile. `Snapshot` destination forzata in `snapshot/` propria. `Apply` source forzata in `staging/` propria. `baseline` limitata a `baseline/`.
- Deserializzazione: `serde(try_from)` su `RelPath`, `FileName`, `ModId`, `ModMetadata`, `Journal`, `RootIdentity`, `InstanceId`/`TxnId`. Verificato con sonde su `Journal` (F12, catena rollback in F4) e su `RelPath`. Non ancora testati in deserializzazione: `ModId`, `FileName`, `RootIdentity`, `InstanceId`/`TxnId`, `ModMetadata`.
- `unsafe`: non presente in questi moduli.

## Raccomandazioni per M3/M4 (non difetti di M2)

1. **Symlink e junction.** Le regole di `RelPath` non impediscono che un percorso valido passi attraverso un link già presente nell'istanza (es. `mods` symlink verso `/etc`). Il core deve risolvere il padre con `canonicalize` e verificare che resti sotto la radice prima di ogni operazione. Su Windows vanno controllati i reparse point.
2. **Unione con la radice.** `RelPath` garantisce la forma relativa, non il contenimento dopo la join. Il core deve: calcolare `root.join(rel)`, verificare il prefisso canonico, e rifiutare il risultato se esce dalla radice.
3. **Osservazione prima dell'Intent.** Vedi F4. Il recovery deve riosservare il filesystem e confrontarlo con `pre`.
4. **Redazione dei log.** Tutti i messaggi d'errore con URL devono passare da `SafeUrl`, non da `String`. Valutare un test che fallisca se un `HttpError` viene formattato con un URL non sanificato.
5. **Dipendenze.** Per F7 e per la classificazione Unicode serve un'eccezione ADR 0011. Preferire il rifiuto dei caratteri non NFC.
6. **`from_trusted` / `from_valid_segment`** sono `pub(crate)` con `debug_assert` soltanto. In release non validano. Oggi i soli chiamanti usano `TxnId` (UUID) o `FileName` già validato, quindi è sicuro. Mantenerlo così e aggiungere un test che lo verifichi.
7. **Windows.** Ogni comportamento di F2 e F3 va riverificato su un runner Windows in CI (M3).

## Metodo

Sonde temporanee (`cargo test -p gtnh-domain`, `cargo test -p gtnh-core --lib`), non committate; archiviate fuori dal repo (scratchpad). Eseguite anche sonde di deserializzazione con `serde_json`. I risultati riportati sopra sono quelli osservati. Il codice sorgente non è stato modificato (verificato con `git status`).
