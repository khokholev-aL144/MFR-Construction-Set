# MFR Construction Set 2.5.2 (10.11.2026)

## New
- Dialogue: several dialogue windows can be open at once, each with its own topic and filter.
- Dialogue: "Maximize/Restore" button next to the window close button.
- Dialogue: row context menu item "New with this row's conditions" creates an empty line with the same speaker conditions.
- Text Finder: clicking a result opens the right window: Dialogue on that line, the script editor on that script, or the object form.
- Clean Plugin: check for references to master objects that no longer exist in the master; such references get a new plugin number (off by default).

## Changes
- The "..." button by the Script field in all forms opens the script editor with that script.
- Dialogue: "New" creates an empty line without speaker conditions (as in TES CS, above the selected row; clicking an empty area of the table adds to the end).
- Dialogue: "Filter for" also filters the Greeting and Persuasion tabs.
- Ability/Curse/Disease/Blight spells: Duration and Cost show the real values from the file (the fields are still disabled).
- Reference numbering: new numbers never exceed 0x3FFFFF; a plugin with numbers above the limit is not saved.
- MWSE_MAX_REF_INDEX: if the global is not of type long, a warning is shown and it is not overwritten; numbers are never reused.

## Fixes
- Dialogue: after deleting a line in Greeting/Topic the table no longer goes empty until the tab is switched.
- Dialogue: deleting a new line correctly links the neighbouring lines.
