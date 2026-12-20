# MFR Construction Set 3.6.3 (13.12.2026)

- Search & Replace: when found objects are overridden by a master the active plugin does not have, the editor now adds that master itself (the Add missing masters of the objects to the plugin box, on by default), and those objects are replaced too. OK works without an active plugin as well: a new plugin with all needed masters is created. The preview names the masters that will be added.
- The selection box in the render window now also picks model-less lights.
- The interior generator is now called Interior Generator (beta), and the style list is alphabetical. Switching styles is fast again: a style already read is not read again.
- An old MFRCS_interiors.ini from another editor version no longer overrides the built-in styles: the window says the file was skipped and suggests saving the styles again.
- Furnishing stays inside the location: items over the void, on roofs and outside the pieces are removed, and large items do not stand inside walls.
- Grid styles: windows never face a corridor; fire is placed only together with its hearth or fireplace, logs only in fireplaces; town styles get no model-less lights.
- Daedric ruins skip pieces whose ID ends in "t". Telvanni is furnished more densely. Large Hlaalu got an exit (frame and door).
- Dwemer ruins: door frames are no longer used to plug walls (the plug is a static door in a frame), there are half as many plugs, and doors sit where they belong.
- Velothi towers, Vivec and Ancestral tomb are three separate styles: the towers have their own curved in_velothismall_curve pieces, Vivec and tombs do not. A style uses only the pieces found in its game cells, as often as there. 19 styles in all.
- Caves: one or two exits, more junctions, and the game's cave halls (in_*cave_sroom/lroom) are used too; rocks and boulders only of the cave's own texture; the two-texture in_bonecave2 piece is not used; twice as much furnishing (mushrooms, crates, egg clutches). New themes: ebony, glass and diamond mines (a theme without snapshots is hidden).
- Room mode in every style, including off-grid ones: one hall of the style with its openings closed (caves: entrance, one or two passages and a hall), Redoran: a hut with its frame and door as in the game.
- Stronghold ruins: more halls (adjoining rooms) and fewer doorways: dangling dead ends are removed instead of being closed with a door. Redoran: wide in_redoran_l_* corridors added.
- New MFRCS_interiors.ini keys: lights = visible, decor_skip, exits, decor_mult, pieces_from, rooms, weight, fixed, version.
