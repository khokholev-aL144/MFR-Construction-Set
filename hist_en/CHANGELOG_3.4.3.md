# MFR Construction Set 3.4.3 (10.12.2026)

- Undoing an added object before the plugin is saved restores the previous MAX_REF, so the next new object reuses that number. Numbers already written to the file at load or save are never handed out again.
- The Mesh Finder cell field can be filled from a dropdown of all loaded cells. The list has a name filter and shows exterior cells with their grid.
- In Cell View, right-clicking a cell opens a menu with Copy cell name and Copy cell contents. Render Window pastes the copied objects with Ctrl+V under the cursor, or with Ctrl+Shift+V at their original coordinates when nothing is selected.
