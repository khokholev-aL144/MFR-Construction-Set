# MFR Construction Set 2.5.1 (05.11.2026)

## Fixes
- Dialogue: when editing a line's result, new lines are written with CRLF, as in TES CS. Previously a line added in the editor was separated by a bare LF and the game merged it with the next one ("Expression Error ... CompileAndRun problem"). Same for line text, books and scripts.

## New
- Clean Plugin: finds and fixes line breaks without CR in dialogue results and texts, books and scripts.
- Clean Plugin: fixes no longer rebuild the lists after each record, hundreds of records are fixed at once.
