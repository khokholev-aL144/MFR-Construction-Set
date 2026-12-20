# MFR Construction Set 0.7.0

## New
- Adding to tables via RMB "Add by ID…", an unsuitable ID is highlighted red.
- Encumbrance calculation for NPCs and capacity for containers.
- ID length counter in all forms, item and spell icons in tables.
- Deleting table rows with the Delete key or via RMB.
## Changes
- Script, race, class and faction are chosen only from a list (with a filter).
- Without a faction the rank field is empty and locked.
- Unchecking Auto Calculate unlocks the fields. "Blocked" locks the whole form.
- Long mesh and icon paths shrink the font, the full path is in the tooltip.
- Plugin saving is atomic (through a temporary file).
## Fixes
- The NPC window is wider, the item table fits entirely.
- Memory leak when building lists.
