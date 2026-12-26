# MFR Construction Set 3.7.8 (22.12.2026)

Interior generator: mages' caves were compared with the mages' caves of the game.
- Large glowing crystals grow in clusters by the walls: slightly tilted, with mushrooms at the base and a blue light nearby.
- One of the halls gets a mage's dwelling copied as a whole from a cave of the game: a bed, a table, urns, screens and, where there is one, the platform. The way through the hall stays clear. A cave with no suitable place may have no dwelling.
- There are more mushrooms, and foreign crates and barrels are replaced with the urns and crates usual for mages.

Render Window.
- Double-clicking one of the selected objects opens its data and keeps the others selected, so Apply to Selection affects all of them. Ctrl works as before.
- Apply to Selection assigns an owner only to items, containers, doors, activators and lights. NPCs, creatures, creature lists and statics are skipped, and the status bar shows how many.

Error checks.
- Check All reports an owner, faction or global variable on placed NPCs, creatures, statics and body parts: such a link is usually the trace of a mixed-up ID.
- The data of such an object shows the wrong owner; clearing the check box and pressing Save removes it.

Style file: new keys theme_cluster and theme_camp. A file from the previous version has to be saved again.
