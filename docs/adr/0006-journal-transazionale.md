# ADR 0006 — Journal transazionale

**Stato**: Accettata (ROADMAP §3.3, M2-D, P-D1, P-D2, P-D3, 2026-12-01)

## Problema

Un update interrotto non deve lasciare l'istanza in uno stato misto.

## Contesto

Difetti R1–R6 dell'originale: snapshot parziali senza ripristino, rollback "cancella e copia" senza journal, snapshot precedente cancellato prima del nuovo.

## Alternative considerate

- Snapshot ZIP.
- Copia completa dell'istanza.
- Snapshot copy-on-write del filesystem.

## Decisione

Journal `txn.json` con Intent/Done/Undone, snapshot come prima sotto-fase di `Applying`, rimozione = spostamento nello snapshot, cancellazione definitiva solo in stati terminali, rollback idempotente, nessun completamento in avanti. Dettagli: `docs/TRANSACTION_MODEL.md`.

## Conseguenze

- **+** R1–R6 impossibili per costruzione; errori persistiti nel journal; regole verificate nel dominio a ogni modifica e lettura.
- **−** Spazio occupato dagli snapshot fino al commit successivo; atomicità solo per singola operazione.

## Aggiornamento 2026-12-01 (revisione M2)

Il journal valida la cronologia e gli errori in lettura, non solo le operazioni. Il dettaglio è in `docs/TRANSACTION_MODEL.md`.

**Verifica completa in deserializzazione.** `Journal` esegue `validate()` su tutto il journal quando viene letto. Le regole sono:

- **Cronologia degli stati.** Parte da `Created` e finisce nello stato attuale. Ogni coppia di stati consecutivi deve corrispondere a un evento della tabella delle transizioni. Gli istanti non decrescono e nessuno precede `created_at`.
- **Record di errore.** `kind` non può essere vuoto né composto solo da spazi, anche in deserializzazione. Se `op_seq` è presente, l'operazione deve esistere in `ops`. Lo `state` del record deve comparire nella cronologia.
- **Purge.** L'operazione di Purge richiede lo snapshot precedente in `purge_pending` al momento della scrittura. In lettura sono accettati `purge_pending` e `purged`. `retained` è sempre rifiutato (U5).
- **Snapshot precedente.** Il suo `txn_id` deve essere diverso da quello della transazione.
- **Copertura.** Un apply su un percorso occupato richiede uno snapshot coprente: un'operazione di Snapshot la cui sorgente è il percorso stesso o un antenato. Il confronto è per segmento e senza distinzione di maiuscole (ASCII). Al momento dell'Intent basta uno snapshot non annullato. Quando l'apply diventa `Done`, serve uno snapshot coprente `Done`. Basta un qualunque snapshot coprente valido, non solo il primo (L-7). La stessa regola, che dipende dallo stato dell'apply (`Intent`: snapshot non annullato; `Done`: snapshot `Done`; `Undone`: nessun requisito), vale sia nei mutatori sia in lettura (`journal/coverage.rs`, revisione finale F1). Uno snapshot non può diventare `Undone` prima degli apply che protegge (F2).
- **Stato e operazioni.** `Committed` richiede tutte le operazioni sull'istanza `Done`. `RolledBack` richiede tutte le operazioni annullate. Un'operazione sull'istanza è ammessa solo negli stati che ne consentono l'esito.

**Mutazioni.** Ogni mutatore verifica le regole della parte che modifica: `transition`, `push_op`, `mark`, `record_error`, `with_previous_snapshot_status`, `with_baseline`. `Journal::new` e `record_error` restituiscono `Result`, come gli altri mutatori. La verifica completa avviene solo in deserializzazione.

**Stati delle operazioni.** `Undone` è definitivo. Un'operazione si annulla solo in `RollingBack`. Un'operazione sull'istanza diventa `Done` solo in `Applying`.

**Tipi interni.** `StateChange`, `JournalOp` e `ManifestEntry` hanno campi privati. La loro validazione passa dal `Journal` che li contiene.

**Contratto su `pre` (M-9).** Il journal si fida di `pre`: non può osservare il filesystem. Il core deve osservare la destinazione prima dell'Intent e al recovery (M3/M4). Un errore di lettura dei metadati non può essere registrato come `Absent`, perché così l'operazione risulterebbe "mai eseguita".

**Conseguenze.** I test di regressione coprono la cronologia forgiata (H-1), gli errori con riferimenti inesistenti (H-3) e il Purge con snapshot `Retained` (H-4).
