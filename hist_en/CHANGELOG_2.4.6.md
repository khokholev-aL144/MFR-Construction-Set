# MFR Construction Set 2.4.6 (03.11.2026)

## Fixes
- The script compiler now accepts every construct the original TES CS accepts and writes the same bytecode.
- An unquoted ID with a hyphen before -> is no longer cut off.
- A global script variable via a dot (werehungerScript.reset).
- A journal quest ID without GetJournalIndex compiles as in CS, with a warning.
- An undeclared variable compiles as in CS, with a warning.
- A quoted string in a numeric argument compiles as 0, as in CS, with a warning.
- A quoted global variable in a condition.
- A comparison with a space inside (> =) is written as in CS.
- An extra EndIf without If is written as in CS, with a warning.
- Recompile All shows warnings in yellow, one per script.
## Changes
- About window: "Authors: aL & Claude".
