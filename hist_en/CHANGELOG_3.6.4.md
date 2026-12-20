# MFR Construction Set 3.6.4 (14.12.2026)

Interior Generator (beta):
- A placed build lands on the editor grid when grid snapping is on.
- Switching styles is faster: the interiors of loaded files are read once, not for every style.
- Grid rooms now tend to sit at the edges, with corridors through the middle.
- Fewer doorways in place of walls: of several builds, the one with the fewest plugs is taken. Dwemer ruins and the stronghold close spare openings with walls the way the game does; Velothi, Vivec and tombs get a jamb with a static door instead of an open doorway.
- Halls built from tiles at a chosen size (corners, edges, door edges, middle) for Dwemer ruins, the stronghold and Vivec. Room size and dungeon hall side are set in the window. Dwemer hall pieces that alone made two tiers on one level are no longer placed by themselves. "Stronghold ruins" is now "Dunmer stronghold": rooms are built from hall tiles as in the game's strongholds, not from single ruin pieces.
- Vivec: tiled halls with corridors, as in Vivec's residential interiors.
- Velothi towers: pieces and furnishing come from real Velothi towers; no level choice, tower ramps are used within one level.
- Redoran: instead of huts, wide corridors and rooms of corner, wall and entrance pieces, as in Ald-ruhn houses.
- Hlaalu: the middle of large rooms only gets the piece with a ceiling (no holes above); floor lamps stand by walls or furniture, not in the middle of a hall; baskets and crates in walls are removed more strictly.
- Floating items: only furnishing of the same snapshot supports an item, and the load of a lowered table goes down with it; hearths and furniture on slopes no longer count as sunk into the floor; vines must hang from a wall or ceiling. Re-checking a finished build finds nothing floating.
- Caves: one lantern on each side of the door; the miners' grill sits lower; ore veins stay in the walls; mushrooms grow along the walls (at least three quarters coprinus and russula); more furnishing; scaffolds without ladders are not placed.
- Dwemer ruins without the rocks and glowing mushrooms of ice ruins. Daedric ruins and Nordic barrows are furnished more densely; crates of different snapshots no longer cut into each other.
- New MFRCS_interiors.ini keys: walls, tiles, scatter, levels. A 3.6.3 file is not used.

Other:
- In separate-windows mode, toolbar tooltips show above the Object Window.
- Names of specific mods were removed from earlier history entries.
