# MFR Construction Set 3.7.3 (21.12.2026)

Cells and doors:
- When a door gets a teleport to another cell, the exit marker is no longer placed at zero coordinates. It goes next to the door leading back (one step away, facing inward), or, if there is no such door, at the object nearest the middle of the cell. The status line says how it was placed.

Data Files:
- A long plugin name is cut with an ellipsis and no longer overlaps the type column; the full name is in the tooltip.

Interior generator:
- Rooms are never left empty: if the random choice placed nothing, the room is furnished from game snapshots, or from snapshots of other rooms of the style when it has none of its own.
- Standing items are lowered onto their support when the snapshot left them slightly above it.
- A shield or weapon leaning against nothing (no wall, altar or other support nearby) is laid flat on the floor.
- Ancestral tombs no longer get the cave fire pit.
