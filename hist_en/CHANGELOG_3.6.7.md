# MFR Construction Set 3.6.7 (15.12.2026)

Interior Generator (beta), ancestral tombs — following the 3.6.6 feedback:
- The middle of tiled halls stays free for walking and fighting: middle tiles get only small things (bones, webs), creatures and sounds, no altars, stools or lights. Sometimes an ash pit stands in the middle of a hall, as in the game's tombs. Altars and the rest go along the hall's edges.
- Braziers and skull spears are rare, as in the game: no closer than 768 units to each other.
- Free altars (with only an urn) get 1–3 items taken from altars in the game: gold, lockpicks, potions, ingredients, weapons and so on; roughly every second one. The same goes for ash heaps.
- Loot chests: at least one per 12 pieces.
- Fewer creatures (no closer than 640 units to each other), and they are no longer placed inside altars and other furnishing.
- A light hangs only where its upper part touches a wall or ceiling, or it rests on an item of its own snapshot: sconces without a door jamb no longer float in the air. Bones and ash heaps lie on the floor instead of hovering above it.

Generator, general:
- After "Create in Cell" the style is no longer learned again, and the window choices (creatures, clan, theme) are kept. Because of that reset, the second placement used "As in the game" creatures — hence daedra with undead selected.

Editor:
- Deleting a whole cell: the Delete button in the Interior Cell window and "Delete cell" in the Cell View right-click menu. Only a cell added by the active plugin can be deleted (together with its path grid); master cells cannot. Doors leading to the deleted cell are not changed; the editor reports how many there are. Ctrl+Z restores.
- Box selection in the Render Window also takes objects without a model (creature lists, sounds): Cut no longer leaves them in the cell.

New MFRCS_interiors.ini keys: bare, center, spacing, on_top, ensure. A file from 3.6.6 is not used.
