# ADR 0008 — Filesystem e identità della radice

**Stato**: Accettata (M2-A, U6, U7, 2026-12-01)

## Problema

`rename` affidabili, fallback tra filesystem diversi, riconoscere la radice al recovery.

## Contesto

Istanze in container e pannelli di hosting; file bloccati su Windows (antivirus, indexer, gioco aperto).

## Alternative considerate

- Directory della transazione accanto all'istanza.
- Identità basata sugli ID di file del sistema operativo.

## Decisione

`<radice>/.gtnh-updater/txn/<TxnId>/`, marker `instance.json` con UUID permanente, identità = path canonico + UUID. `CopyThenDelete` su `EXDEV`; retry solo sulle sharing violation di Windows. Il trait `Fs` esiste solo per la fault injection.

## Conseguenze

- **+** Stesso filesystem nel caso normale; nessun `unsafe` né dipendenza di piattaforma.
- **−** `.gtnh-updater` finisce nei backup dei pannelli; un marker copiato con l'istanza è distinto solo dal path.

## Aggiornamento 2026-12-01 (revisione M2)

Le regole di `RelPath` valgono su tutte le piattaforme. `FileName` usa le stesse regole sul singolo segmento.

**Regole comuni**

- Percorso relativo con `/` come separatore. Nessun `/` iniziale, nessun segmento vuoto, nessun `.` o `..`.
- Caratteri vietati: `\ : < > " | ? *` e i caratteri di controllo.
- Un segmento non termina con punto o spazio.
- Limiti: 255 byte UTF-8 per segmento e 4096 byte per percorso. `FileName` è un solo segmento, quindi è soggetto al limite di 255 byte.

**Nomi di dispositivo Windows.** Sono rifiutati, senza distinzione di maiuscole: `CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COM0`–`COM9`, `COM¹`, `COM²`, `COM³`, `LPT1`–`LPT9`, `LPT¹`, `LPT²`, `LPT³`. Lo stem è la parte prima del primo punto, senza spazi finali: `CON .txt` è rifiutato. `LPT0` non è riservato, perché non compare nell'elenco Microsoft.

**Nomi corti 8.3 con tilde.** Sono rifiutati. La regola, dal doc-comment di `is_short_name`: il nome base (prima del primo punto) ha al più 8 caratteri e termina con `~` seguito da una o più cifre ASCII. Se c'è un'estensione (dopo il primo punto), ha al più 3 caratteri.

- Rifiutati: `GTNH-U~1`, `a~1.jar`.
- Accettati: `abc~x`, `a~`, `~`, `a~1x`, `file~1~name.jar`.
- Costo: un nome legittimo come `a~1.jar` viene rifiutato. Decisione dell'utente (H-7): rifiuto conservativo ora, più la verifica del path risolto con `GetFinalPathNameByHandle` in M4.

**Directory riservata.** `.gtnh-updater` è riservato solo come primo segmento di un `RelPath`, con confronto senza distinzione di maiuscole (M2-A). `RelPath::is_reserved` lo verifica. Il journal rifiuta le operazioni che toccano quel percorso con `DomainError::ReservedPath`. `FileName` rifiuta il nome `.gtnh-updater`, perché convertito in `RelPath` finirebbe alla radice dell'istanza.

**Rinviati**

- M3: normalizzazione Unicode (NFC), caratteri invisibili e caratteri fullwidth (SEC F7, F9).
- M4: symlink, junction e reparse point. Contenimento del percorso dopo `root.join(rel)`. Verifica di H-6 e H-7 sul runner Windows della CI.
