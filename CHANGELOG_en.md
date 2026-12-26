# MFR Construction Set 4.0.0 (26.12.2026)

Render window: exterior cells and loading speed.
- Fixed a bug of versions 3.9.8 and 3.9.9: in exterior cells the landscape was drawn as huge coloured stripes across the screen. Water and the placeholder boxes of objects without a model were distorted too. Plugins were not affected.
- Cells load faster: textures are unpacked in the background and models get more time in every frame. Until its texture is ready, a part is shown without it.
- When you move to a neighbouring exterior cell, the models and textures already loaded stay, and only new ones are loaded.
- The camera stands at the cell being loaded at once instead of waiting at the old place. If you turn or move the view while loading, it stays that way. Fly mode is available before loading ends.

# MFR Construction Set 3.9.9 (26.12.2026)

Saving a plugin together with its resources.
- New File → Save as ZIP with Resources, right under Save As. It asks where to save and builds a .zip archive: the plugin file and, beside it, the Meshes, Textures, Icons, BookArt, Sound, Music and Video folders with the same subfolders as in Data Files.
- The archive holds everything the plugin's records refer to: models with their animation, the textures of those models, icons, book pictures, sounds, dialogue voices, and the sounds, music and videos named in scripts. Files stored in the BSA archives of mods are taken too.
- Files of the game itself are not added. When a file is not found, the window shows its path and the record that refers to it.
- The window shows a progress bar with the percentage beside it, and the number of files and size per folder. Packing can be stopped, and the finished archive can be shown in its folder.
- The plugin goes into the archive with your current edits. The plugin file itself and the Data Files folder are not changed.
- The item is available only when an active plugin is loaded.

Data Files.
- Besides Morrowind, Tribunal and Bloodmoon, the Master dates button now sets the dates of Tamriel_Data, Cyr_Main, Sky_Main, TR_Mainland and MFR when they are in Data Files. The list takes this order at once, and the bottom of the window names the files whose dates were set.

# MFR Construction Set 3.9.8 (25.12.2026)

Render window, Test Models and Organize Resources.
- Model parts that always face the viewer in the game (the glow of lamps and crystals, portal mist) now turn to the camera both in the render window and in the model preview. Before, they lay flat or could not be seen.
- The glow layer of a texture is drawn, and vertex alpha fades the edges of translucent parts (clouds, mist).
- Translucent objects are drawn from far to near. A sky dome no longer hides glow and mist inside the cell, and the dome itself is not cut off by the view distance.
- The selection outline does not trace the glow.
- A texture missing from its own folder is taken by file name from the Textures root, as in the game.
- Test Models also reports missing textures, with the model name and the texture path.
- Organize Resources: after the old files are moved, all folders left empty are deleted. Nested empty folders, Thumbs.db, desktop.ini and the read-only mark no longer prevent this. The window reports how many folders were deleted.

# MFR Construction Set 3.9.7 (25.12.2026)

Interior Generator: the Imperial branch. Towns have five themes, the fort has four, each with House and Dungeon modes. The furnishing is taken from 65 interiors of the game.
- Imperial towns (plaster) style:
  - Cottage: a ready shell from the game, some with a loft or a basement.
  - Two-storey house: rooms, stairs and a fireplace.
  - Shop with a choice of goods: smith, pawnbroker, general goods, clothier, alchemist, books, enchanter.
  - Tavern: a hall with a counter, tables, a kitchen and guest rooms.
  - Guard tower: a ready shell with floors and stairs.
- Imperial fort style:
  - Garrison: bunks in a row, tables, weapon racks. Every bedroom has a bunk.
  - Prison: a guard room and a corridor of cells, each with its own door.
  - Mission and office: a reception with desks, and living rooms.
  - Chapel: a prayer hall with an altar and rows of benches, and a priest's room.
- One fireplace per house, on the top floor at an outer wall, and not in front of a window where possible.
- Wall lamps hang on the wall at their own height, and dark cells are lit.
- A trapdoor in a ready shell leads only inside the same house.

# MFR Construction Set 3.9.6 (25.12.2026)

Interior Generator: Redoran now has seven themes, each with House and Dungeon modes.
- Guard tower: a two-floor tower in the game's ready shell, with bunks, weapon racks and supplies.
- Tavern: the game's ready tavern shells with a hall, a counter, a basement and guest rooms.
- House under Skar: rooms of large pieces with partitions, as in the houses inside the shell.
- Shop with a choice of goods: smith, pawnbroker, general goods, clothier, alchemist, books, enchanter. The items on the shelves are taken from the game's shops.
- Manor: a large hall and living rooms with partitions.
- Guard quarters: a passage with bedrooms on both sides, each with its own door.
- The furnishing is taken from 43 interiors of the game.
- Tapestries hang on partitions, at most one on each side. Large Redoran rooms and corridors have no dark cells.
- Redoran dungeons are created about twice as fast.

# MFR Construction Set 3.9.5 (25.12.2026)

Interior Generator.
- Redoran: the style now has themes. The first one is Hut, with House and Dungeon modes.
- House: the game's ready hut shell is placed, with one or two floors, a door, stairs and windows, and the furnishing is put together anew each time: a hearth, a bed, a table with dishes, shelves, chests, baskets, lanterns and rugs. Every place and the stairs can be reached.
- Dungeon: Redoran rooms and corridors with hut furniture, one hearth in each room.
- The furnishing is taken from 30 huts of the game.
- The former Redoran furnishing (large rooms) is now the Manor theme.
- All styles: a lantern hanging on a roped pole is no longer removed by the check as an item without support.

# MFR Construction Set 3.9.4 (25.12.2026)

Interior Generator.
- Hlaalu: a new Guard tower theme with House and Dungeon modes. By default it is a tower of three floors with one room each: a bunk, a table with chairs, a bookcase, shelves with dishes and weapon racks. The number of floors and rooms and the room size can be set. Items is on from the start, so that the racks are not empty.
- The furnishing is taken from the game's guard quarters.
- Hlaalu, smith's shop: weapon racks are placed as a group together with their weapons, as in the game, instead of one by one.
- All styles: a weapon hanging on a rack is no longer removed by the check as an item without support.

# MFR Construction Set 3.9.3 (25.12.2026)

Use Report.
- When several reports are open, clicks and double-clicks work in each of them. Before, only one of them received the clicks, even if it was hidden under another window.
- Calling it again for the same object updates and raises the open report instead of creating a second one.
- Double-clicking a creature sound, race, class, faction or another record edited in a list window opens that window on the record. Before, an empty form opened.

Record forms.
- The same fix for tables (inventory, leveled lists, skills, faction ranks and reactions, region sounds) when two forms of the same kind are open.

# MFR Construction Set 3.9.2 (24.12.2026)

Search & Replace (Ctrl+H).
- If an object is not placed in any cell, the "Placed objects" checkbox does not get in the way: leveled lists, containers and inventories are changed as they are without it, and the preview says so.
- If there is nothing to replace, the window itself gives the reason: what was searched for, where, and why it did not fit (for example, a static cannot go into a leveled list).
- The window opens with the IDs of the last replacement.

ID pickers in all windows.
- Opening a list clears the previous filter, and typing goes straight to the filter field. Before, on a second opening the keys could go to the window under the list.

# MFR Construction Set 3.9.1 (24.12.2026)

Interior Generator.
- Hlaalu: a new Farm theme with House and Dungeon modes. By default it is one room: a bed, a plain table with stools, and barrels, sacks and baskets of supplies. The number and size of rooms can be set.
- The furnishing is taken from the game's farmhouses.
- Hlaalu, all themes: chests, sacks and barrels stay the same as in the game's locations and are not swapped for records with unrelated loot.

# MFR Construction Set 3.9.0 (24.12.2026)

Interior Generator.
- Hlaalu: new Manor and Tavern themes. Like the house, they have House and Dungeon modes.
- Manor: two floors, a spacious parlor with laid tables and a rug at the entrance, bedrooms in the other rooms, rich furniture.
- Tavern: a large hall at the entrance with a counter, stools and tables, and drinks on the counter. The other rooms hold guest beds, shelves and supplies.
- The first room has its own Hall side setting.
- The furnishing is taken from the game's manors and taverns, including halls built of large pieces. Merchants and item owners are not placed.

# MFR Construction Set 3.8.9 (23.12.2026)

Interior Generator.
- Hlaalu: a new Shop theme and a Goods list: smith, pawnbroker, general goods, clothier, alchemist, books, enchanter. Like the house, it has House and Dungeon modes.
- The room at the entrance becomes the sales room, with a counter, room for the merchant behind it and shelves of goods. The owner's bed, table and belongings stand in the other rooms.
- Counters, shelves and furniture are taken from the game's shops, and the shelves hold goods of the chosen kind. Both sides of the counter can be reached, and nothing is placed right up against it.
- For a shop, Items are switched on in the furnishing at once, because the shelves would be empty without them. Merchants and item owners are not placed.

# MFR Construction Set 3.8.8 (23.12.2026)

Dialogue.
- Several responses can be selected in the table: Ctrl, Shift, Ctrl+A.
- New Replace ID command in the response context menu changes the speaker, race, class, faction, cell or player faction of the selected responses, the whole topic or all topics. The number of responses is shown first, and one Ctrl+Z undoes the whole replacement.
- Fixed: when a new topic was marked as deleted before saving, its responses stayed in the plugin and ended up in the neighbouring topic. Now they are removed with the topic.
- The topic deletion window explains what happens to the topic's responses.

Plugin cleaning.
- Fixed: a topic header identical to the master was cut out even when the plugin had its own responses under it.

# MFR Construction Set 3.8.7 (23.12.2026)

Interior Generator.
- Hlaalu, Townsfolk house: two modes. House builds rooms next to each other as before, Dungeon adds corridors, junctions and dead ends with the same furnishing.
- One wall of one piece holds at most one tapestry. Beams, posts and walls no longer cut through the cloth.
- Rugs do not run into walls, and lanterns hang from the ceiling of the piece they are in.
- Fixed: in grid styles furniture and dishes could stand on the roof of a room.
- All cave styles: a new Grotto (underwater) theme with seaweed, shells and bubbles, without Dwemer statics. The cell is flooded on creation; a checkbox turns this off.
- Styles that have their own themes no longer offer the Any theme.

# MFR Construction Set 3.8.6 (23.12.2026)

Dialogue.
- Fixed: the first response in a new topic got the Journal type instead of the type of its topic, and so did the responses added after it. The type of a response now always comes from its topic.
- Check All lists responses whose type differs from the type of their topic, which finds the ones made by earlier versions.

# MFR Construction Set 3.8.5 (23.12.2026)

Interior generator: Hlaalu houses.
- The Hlaalu style has its first theme, Townsfolk house. The house is built as in the game: rooms stand next to each other with no maze or empty corridors, the front door opens straight into the first room, and floors (up to five) are joined by a stair.
- Furnishing is made of places taken from 21 houses of Balmora and the Rethan manor: a bed with a nightstand and a screen, a table with chairs on a rug, a shelf with dishes, a corner with chests and sacks, wall shelves, tapestries, lanterns. The bed is in the room farthest from the entrance, the table nearer to it, and there is always a way to every door and every place.
- The number of rooms, room size, number of floors, density and variant can be set.
- Wall shelves of the style no longer disappear in the furnishing check.

Dialogue.
- The Fun/Var 1–6 columns show the number a condition compares with, also for Not Local, Not Cell, Not ID and the like. In a narrow column the name is shortened and the number stays.
- New Topic: the field is ready for typing at once, and letters no longer move through the topic list. Enter creates the topic, Esc closes the window.

Editor size.
- The guide, version history and fallback fonts are stored compressed inside the EXE, and unused code is removed. The EXE is almost a third smaller.

# MFR Construction Set 3.8.4 (23.12.2026)

Changing an ID.
- A new ID of an object, NPC, creature, spell, sound, class, faction, race, region or global variable is now set everywhere the old one was used: in cells (the object itself, owner, key, trap, soul), inventories, leveled lists, AI packages, dialogue replies and their conditions, result scripts, scripts and other records.
- Changed scripts are recompiled automatically. A script that does not compile keeps the old ID, and the editor names the script, the line and the error.
- A list of the places found opens before the change. One checkbox includes or excludes records of masters: the masters stay unchanged, the active plugin gets copies. The whole change is undone with one Ctrl+Z.
- The kind of ID matters: changing the ID of an NPC leaves a class or faction with the same name alone. Script comments and message texts also stay as they were.

Data Files.
- The author and description of master files can now be edited too. Only the header changes, the file date is kept, and a backup is made before writing.

Fixed.
- Pressing OK in Data Files with nothing checked crashed the editor. It now asks to select at least one plugin.
- Editing the properties of a master's cell and painting regions no longer copy the objects of that cell into the plugin, where they became second instances.

# MFR Construction Set 3.8.3 (23.12.2026)

Organize Resources.
- New Old Files button: after the layout is applied and the plugin is saved, the editor finds the former locations of the organized files and moves them to a backup folder beside itself. Folders left empty are removed.
- Files that something else uses (another plugin, mesh or script) stay where they are, and the window shows what needs them.

Dialogue.
- The sound button shows the path of the file attached to the reply. The path is red if the file is not in the data folders or archives. A reply without a sound keeps the Sound Filename label.

Reports.
- Text reports from checks and from Compare Dialogue Conditions are saved beside the editor without asking for a folder. A new report replaces the previous one with the same name.

# MFR Construction Set 3.8.2 (23.12.2026)

Render window.
- Meshes with DXT1 textures show transparency: drawings, fringed rugs, grates and foliage no longer sit on a black background. Previews and icons are fixed too.

Organize Resources.
- Missing and unreadable files no longer block the layout. They stay as they are and are listed on the new Notes tab.
- If a texture is not at the path stored in the mesh but exists in a nearby folder of the same mod, the path is fixed in the copied mesh.
- If an identical texture or icon already has the wanted name, no second copy is made and references point to it.
- The reason why Apply Layout is unavailable is shown next to the button.
- Name collisions show which file got which name and whether anything needs to be done.

# MFR Construction Set 3.8.1 (22.12.2026)

Interior generator: ore mines (ebony, glass, diamond, adamantium) were compared with the mines of the game.
- Ore veins sit in the walls one by one, and ebony, glass and adamantium veins each have their own glow in front. Before, there were almost no veins. They go to dead ends and halls first, and the way past a vein stays clear.
- The mine gets large rounded chambers, as in the egg mines.
- In about half of the mines rails run along the longest tunnel, with slopes, end stops and a cart.
- There are fewer crates and barrels: a mine has one store room, and dead ends get only a few.

Style file: new keys theme_vein and theme_rail. A file saved by the previous version has to be saved again.

# MFR Construction Set 3.8.0 (22.12.2026)

Interior generator: egg mines were compared with the egg mines of the game.
- The mine gets large rounded chambers copied as a whole from the caves of the game and joined to the tunnels. Before, a mine was made almost entirely of corridors.
- Eggs lie in clutches of 5–6 under a single glow, and there are no lone eggs any more. Clutches do not block the way.
- Vines hang from the vault almost to the floor, as many as in the game, and the upper end of each goes into the vault.
- If creatures are enabled, a kwama queen stands in an open spot of a far hall with the clutches around her. A mine with no suitable hall may have no queen.

Style file: new keys chambers, theme_chambers, theme_nest and theme_hang. A file saved by the previous version has to be saved again.

# MFR Construction Set 3.7.9 (22.12.2026)

Interior generator: Sixth House caves were compared with the Sixth House caves of the game.
- One of the halls gets a shrine copied as a whole from a cave of the game: the platform, the altar with its ash statue, the candles and, where the game has them, ash pillars, banners and braziers.
- The cave also gets the frame with all six bells, as in the game: on its own platform, on the floor or next to the shrine. A cave with no suitable hall may have no shrine or no bells.
- A second altar and bells without their frame no longer appear.
- Large halls are more common, and there are more rocks, lights and furnishings.
- The way through the hall with the shrine stays clear.

Object data window.
- The data of NPCs, creatures, statics and body parts no longer has any owner setting, so that they cannot be bound by mistake. A wrong binding that already exists is shown by the "Check All" report.

Style file: a new key theme_halls, and a theme may have several theme_camp lines. A file saved by the previous version has to be saved again.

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

# MFR Construction Set 3.7.7 (22.12.2026)

Interior generator, caves: objects no longer float or sink.
- Mushrooms stand on their stems. Some used to be placed by the middle of the model and sank up to the cap.
- On a slope, support is looked for under the base of an object, not under its whole bounding box, so the bottom touches the floor on every side. Scattered objects are not placed where it is too steep.
- A pole torch is planted in the floor and no longer "rests" on grass.
- Added crates and barrels are lowered to the floor again after being moved away from a wall.
- Plank doors come with their rock frame and threshold, as in the game's caves. A door without a frame is not left in the middle of a hall.

Style file: door frames were added to decor_keep of the caves. A file from the previous version has to be saved again.

# MFR Construction Set 3.7.6 (22.12.2026)

Interior generator, caves: the results were compared with the game's bandit caves by layout, furnishing and pictures taken from the same spots.
- Caves lead down. Sloped passages and halls with openings at different heights are now ordinary pieces; before, they were not used within one level and caves came out flat.
- Pieces and dead ends are picked as often as in the game's caves. The default size is 18 pieces instead of 30.
- One exit, with a door in it (set its destination by hand, as for any door).
- Each piece is furnished with one whole snapshot from the game instead of a mix of three. Furnishing comes mostly from two or three caves, so a camp looks consistent. The same hall is not repeated while there are others.
- Rocks, boulders, stalactites and stone columns are placed as in the game; those from caves of another rock type are replaced with the chosen style's rock.
- Bedrolls, plank doors in frames along passages, wooden ramps and steps now appear.
- Furnishing is also taken from the bottom of deep halls, not only from passage level.
- Unlit places get a light more often.
- The deep pit meant for water is no longer used: without water it has no bottom.

These rules apply to all cave themes, but only the bandit one has been compared with the game so far.

Style file: new keys slopes, descend, count, mount (described at the top of the file). A file from the previous version has to be saved again.

# MFR Construction Set 3.7.5 (22.12.2026)

Interior generator, caves (all five piece sets):
- Themes take their furnishing from exact lists of locations: Sixth House lairs, egg mines, bandit caves, mages' caves, ebony, glass and diamond mines. If the loaded files have none of these locations, the theme is still recognised by cell contents.
- The diamond mine is also furnished from the other ore mines, with their veins replaced by diamond ones.
- Egg mines get no items that never reach three copies in any single mine. Golden eggs are never placed. An item found in only one location of a long list is not used either.
- Mushrooms no longer grow inside each other. Ore mines and Sixth House lairs have no scattered mushrooms, and egg mines have eggs along the walls instead.
- A campfire is placed only where there is free space around it: not in a narrow passage and not at an opening.
- Decking (platforms, steps, railings, pilings) is placed whole or not at all, together with everything that stood on it.
- Sacks, chests and small items do not hang over a platform edge, a rug does not hang between platforms, and other items do not stick through the decking.
- Dead ends and large halls are not left empty: if almost nothing remains there after the check, items of the chosen theme are added along the walls.
- A flooded part of a location no longer excludes the whole location from the samples.

Style file: new keys cave, deck, open, fill, theme_cells, theme_rare, theme_swap, theme_scatter, theme_fill and shared lines [@name] / use (described at the top of the file). A file from the previous version has to be saved again.

Editor check:
- The generator keeps each model in memory once instead of one copy per opened style.
- "Reload styles" during style analysis restarts the analysis instead of finishing it with the old lines of the file.
- Added a check with damaged plugins: truncated files and corrupted bytes do not crash opening and record parsing.

# MFR Construction Set 3.7.4 (21.12.2026)

Interior generator:
- A shield or other item in a leaning pose is checked after placement: if what it leaned on was removed by the check (floating or overlapping), the item is laid flat. Previously such a shield stayed standing in the air.
- A tipped-over stool, urn or bone with nothing to lean on is also laid level.
- Prayer stools stand on the floor and are lowered onto it instead of hanging on a wall.
- A sitting skeleton is moved back against the wall: contact is checked on the model itself above the waist, not on its bounding box.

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

# MFR Construction Set 3.7.2 (16.12.2026)

Landscape:
- The texture chosen for painting is the one drawn, not another texture with the same number from a different plugin. Each plugin numbers its textures separately: when a cell is saved, the editor copies the needed texture records into the active plugin and renumbers the existing tiles of a cell taken from a master (as TES CS does). Previously such cells could show a wrong texture in the game.
- Where cells from different plugins meet, textures blend by the texture itself, not by its number.
- The layer of a texture painted over completely in a cell is removed from the Render Window and no longer shows through.
- The texture list shows one row per record even when numbers in different plugins match; the Used counter counts by texture.
- The Edit Falloff % label no longer overlaps its field (Russian UI).

Render Window:
- Torch flames and sparks look as in TES CS: blending and glow come from the model, so fire is bright and independent of lighting.

Forms and lists:
- The magic effect form no longer shows the flags block: the engine sets these flags.
- The item form shows its icon in a light 64×64 frame.
- The Type column of spells and enchantments is translated.
- Armor and weapon sets include Mithril (hidden when the data has no mithril items).
- The color picker tooltips are translated.
- Russian UI: the path grid menu item and Mesh Finder have clearer names.

# MFR Construction Set 3.7.1 (15.12.2026)

Mesh Finder:
- openmw.log is no longer read twice when Documents and My Documents are the same folder; identical reports are shown once.
- Report list rows are left-aligned and don't wrap: long text is cut off and shown in full in the tooltip.

# MFR Construction Set 3.7.0 (15.12.2026)

Mesh Finder:
- Reports from openmw.log load again. OpenMW puts a timestamp before every line of a BetaComment report, and the editor took it for the end of the report, so it found none.
- The window is roomier: reports sit in their own group, the report list has a frame and spacing between rows, and the search result has its own frame.

# MFR Construction Set 3.6.9 (15.12.2026)

Object forms:
- The model, icon and NPC animation button menus have Show in folder: Explorer opens the folder of the assigned file and selects it. If the file is inside a BSA archive, the archive is selected.
- Picking a file in a dialog (sound, model, icon) accepts it even when Windows reports a different path than the data folder: Mod Organizer virtual folders, links, mounted drives. Before, such a file was treated as outside the data folders and the path did not change. If a file is still rejected, the log shows which folders the path was compared with.

Resources:
- If the editor runs through Mod Organizer 2, Reload resources in memory also looks directly in the profile's enabled mod folders, so it sees files added to a mod after launch.

Mesh Finder:
- BetaComment.txt reports (original game, next to the editor or in the game folder) and openmw.log (the OpenMW BetaComment command, Documents\My Games\OpenMW) load with one button; any other report file can be opened too.
- Reports are listed and can be checked one by one with Previous report and Next report; viewed reports are marked. The report's note is shown next to the result.
- If the report's cell doesn't exist or the object isn't in it, the object is searched by coordinates in neighbouring exterior cells and in all interiors, with a warning.

Text fields:
- Quick clicks in different places of a field put the cursor where you click. Before, the second click counted as a double click and selected a word.

Organize Resources:
- Save Plan as TXT writes the proposed changes to a text file before applying them.

# MFR Construction Set 3.6.8 (15.12.2026)

Interior Generator (beta), ancestral tombs — following the 3.6.7 feedback:
- Braziers are moved up to the nearest wall (if it is within 96 units) instead of standing a step away from it.
- Creatures are no longer placed in an ash pit or other tall furnishing (altars, chests).
- light_sconce00 sconces hang only on in_velothismall_dj_01 door jambs, as in the game: some jambs get them as jambs in the game do (on both sides of the door), and there are none elsewhere.
- A body on an altar lies only on an empty altar and without urns; such altars are rare, as in the game.
- A chest touching a wall is moved up to 48 units away from it, or removed if there is no room. Before, a chest on the floor was taken for a static sunk into the floor and was not checked against walls.
- Items added to an altar no longer cut into small chests and urns on it (a bow inside a small chest).
- Bones and chests rest on the floor by the lowest point of their model rather than by their bounding box: rotated bones no longer float and are sunk slightly into the floor.
- Slightly more creatures: no closer than 512 units to each other and at least one per 7 pieces.
- light_sconce10 is rarer: no closer than 384 units to each other (in the game's tombs they are about 400 apart on average).

Organize Resources:
- Water, blood and lava textures (and the textures of their models) go to q; the models themselves follow their record type.
- Harvestable plants (containers) go to o, static plants go to f.
- u now gets only rugs, tapestries, banners and signs.
- Magic effect textures go to e instead of v. A texture shared with a model stays in the model's folder.

New MFRCS_interiors.ini keys: near, attach, to_wall; ensure accepts creatures. A file from 3.6.7 is not used.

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

# MFR Construction Set 3.6.6 (15.12.2026)

Interior Generator (beta), ancestral tombs:
- Internal audit against all 88 ancestral tombs of the game: pieces, joints, plugs, furnishing. Furnishing and piece frequency now come only from interiors with Ancestral Tomb in the name (before, temples and towers were mixed in, which brought foreign pieces into tombs).
- Tombs now use the pieces they are really built from: galleries with altars along the walls, their ends and corners, tiled halls. The narrow corridor with a side opening that showed the void does not occur in the game's tombs and is no longer used.
- More furnishing, closer to the game: urns with ashes stand on the altars with items nearby; sounds (moans, whispers) are no denser than in the game. Common scripted containers (urns) are no longer dropped as quest items.
- New Creatures field (with creatures on): as in the game; any undead; undead of a Hlaalu, Redoran or Telvanni tomb; vampires with a clan choice; daedra without clannfears. Only creature lists present in the loaded files are used.
- Ray check: 36 tomb dungeons and 20 halls have no gaps into the void (hundreds of rays before the fixes).
- The hall entrance tile was placed sideways (the door opening was picked by a chance match of a tile edge with a corridor) — fixed; Vivec halls have fewer gaps as well.
- The exit door is not placed at the wide end of a gallery that a door frame cannot close.

Generator window:
- On first selection a style is learned step by step with a progress bar, the window no longer freezes; switching back to it is instant.
- The window opens with the first style of the alphabetical list.

New MFRCS_interiors.ini keys: cells (furnishing only from cells with these words in the name), creatures (creature sets). A file from 3.6.5 is not used.

# MFR Construction Set 3.6.5 (14.12.2026)

Interior Generator (beta):
- New internal check of piece placement against the real model geometry: rays are cast from the floor of a build in every direction and none may escape into the void; it also checks ceilings, the floor at joints, joints and hall tile neighbours (as in the game's cells), overlaps and unclosed openings. Dozens of 1- and 3-level dungeons and rooms of every size were checked for Dwemer ruins and the Dunmer stronghold.
- Dwemer ruins: doors and plugs use both door leaves, as in the game (before, only one leaf was placed, half of the doorway stayed open, and the plug stood across the opening).
- Dunmer stronghold: dead ends are closed with a solid wall, as in the game (before, with an arched divider you could see the void through).
- Joints that leave a gap between pieces are no longer used; each opening gets a plug that closes it without a gap; pieces no longer clip neighbours with their corners or meet them opening to opening other than as in the game; the same wall is not placed twice. Enabled by the seal key in MFRCS_interiors.ini (set for Dwemer ruins and the stronghold).
- The miners' hearth grill is no longer taken for stuck in a wall on the repeated check.
- New MFRCS_interiors.ini keys: door2 (second door leaf), seal. A file from 3.6.4 is not used.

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

# MFR Construction Set 3.6.2 (13.12.2026)

- Interior generator. Off-grid pieces (caves, Dwemer, Velothi, Redoran, stronghold ruins) are now joined only the way they are joined in the game's cells: the editor reads from real interiors which opening meets which and at what offset, and places pieces only at those joints. Pieces with an opening that never meets anything in the game are left out. Stronghold ruins got doors, frames and dividers as in the game.
- Furnishing without floating items: an item is taken from a game interior only together with what it stands on (a table with its dishes, a shelf with its bottles, a whole bar counter). Every furnishing snapshot is checked on the piece itself: whatever rested on a neighbouring piece or on something outside the kit is left out. After layout everything is checked again against the geometry: floating items are removed, large ones are lowered to the floor, rugs do not lie on rugs, and items of different spots do not cut into each other. Lily pads and kelp are never taken, and flooded cells are not used as samples.
- Levels lie one under another with enough height between them that pieces of neighbouring levels do not touch. In grid styles the link is a stair flight beyond the edge of the level: stairs down, a turn and a corridor back under the flight; even levels go down to the east, odd ones to the west. In caves and other off-grid styles, pieces of another floor do not cut into the ones already placed.
- The number of rooms is set for each level (in off-grid styles, the number of pieces per level).
- Every number in the window has − and + buttons, and so do the sliders (with the value in percent).
- A second door into a room only comes from another corridor: no more two doors from one corridor into the same room.
- Furnishing themes (the Theme field): caves have a Sixth House lair, an egg mine, a bandit cave and a mages' cave; stronghold ruins have Sixth House, bandits and a neutral NPC dwelling. The number in brackets is how many furnishing snapshots the theme has. Caves got wooden platforms, steps, railings, beams, rocks and boulders from the game's caves.
- Dwemer ruins are furnished with the statics of the original ruins: gears, pipes, shafts, slates, rubble, broken centurions, platforms and handrails.
- The Velothi tomb is split into two styles: Velothi towers and Vivec (living quarters) and Ancestral tomb (furnishing only from ancestral tombs: urn niches, ash pits, platforms). 18 styles in total.
- New MFRCS_interiors.ini keys: decor_keep (which in_/ex_ statics count as furnishing), decor_from (which cells furnishing is taken from), theme (themes), socket_inset (search for openings deeper than the edge of a piece).

# MFR Construction Set 3.6.1 (13.12.2026)

- Interior generator: the Create in Cell button is now always at the bottom of the window next to Close (it was easy to miss). When rooms do not fit the grid, the generator tries several placements and shrinks the rooms; the line under the map says how many of the requested rooms fit.
- New styles: Dwemer ruins, Velothi tomb, five caves (mold, mud, lava, bone, ash), stronghold ruins, Redoran corridors, Nordic barrow and large Hlaalu: 17 in total. Dwemer, cave and other off-grid pieces are joined opening to opening: the editor finds the openings on the edges of every piece from its NIF and joins pieces at them, checking that they do not overlap. Openings left over are closed with the style's plugs or end pieces.
- Levels: 1 to 10. Levels are joined with the style's stairs or ramps, or, when it has none, with a pair of load doors that already have their destinations. Buttons 1…N above the map show each level (only when there is more than one). Styles without stairs and doors keep the level field at 1; styles without room pieces have no Room mode.
- The style list shows only styles whose pieces are in the loaded files (with the piece count); pieces from other masters merged into one file work too. Rare styles can take furnishing from related pieces (the decor_share key in MFRCS_interiors.ini; the caves share theirs). Rare lights are now taken into the furnishing as well.
- The titles of the generator window and some other tool windows now follow the interface language (they used to stay in the language the window was opened in).
- Number fields (generator, Preferences and forms) now show the text cursor instead of the resize arrows.
- Globals window: the Type column is wider and no longer runs into Value, the right-hand column of buttons and fields has a gap from the list; the column and the field are now called Значение instead of Цена in Russian.

# MFR Construction Set 3.6.0 (13.12.2026)

- New tool File → Functions → Interior Generator: builds a room or a dungeon (rooms, corridors, junctions, dead ends, loops) from the modular pieces of a style in the open interior cell. Six vanilla styles are built in: plaster, stone, Imperial fort, Daedric ruins, Telvanni and Hlaalu. The idea comes from the Blockhead dungeon generators and the AcsDungeonGenerator shell; the code is our own.
- Piece openings are not taken from a table but measured from the NIFs: every side of a cell is checked for floor and blocking walls. Neighbouring pieces therefore fit, stairs, level changes and windows never end up in passages, and inner corners never appear in the middle of rooms. The seams were checked against the vanilla interiors of Morrowind.esm.
- Furnishing comes from the real interiors of the loaded .esm files: a cell gets what stood in the same piece in the game, turned with it (lights, furniture and clutter, containers, items, creatures, with switches and density). Scripted objects, gold, keys, markers, doors, NPCs and flooded halls are not taken.
- Door frames and doors are placed in room passages and at the exit the same way as in vanilla interiors; the exit gets an ordinary door whose destination is set by hand. The window shows the layout scheme, the variant number repeats a layout and Another variant gives a new one. Everything goes into the active plugin as one undo step, under the camera or at the cell origin.
- Styles can be edited and added in MFRCS_interiors.ini next to the editor (Save styles to a file for editing, then Reload styles). Dwemer and cave pieces are not placed on a grid and are not supported yet.
- MFRJSON window (ESP / ESM ↔ JSON): if the result file already exists in the folder, Replace / Cancel is asked before converting; before, it was overwritten silently.

# MFR Construction Set 3.5.5 (13.12.2026)

- Search & Replace opens with Ctrl+H (Edit → Search & Replace shows the shortcut). When an object is selected in the Render Window, Search for gets its ID and Replace with gets the next ID of the same type in alphabetical order (the next NPC for an NPC, the next static for a static) instead of the second ID of the whole list.
- Search & Replace: objects whose master is not a master of the active plugin are no longer counted as replaced. The report names how many and which master.
- The Object Window, Render Window and Cell View resize again from the left and top edges and from the left corners in both directions. All four corners and edges resize, and the bottom-left corner now shows the same resize grip as the bottom-right one. They still move only by the title bar.

# MFR Construction Set 3.5.4 (12.12.2026)

- Creatures: sets reworked. New Sixth House set (dagoths, ash creatures, corprus creatures, sleepers). Service creatures (craft_, effect_, targets, dummies, rad_balmora, mist, lilim, nephilim) belong to no set. Skeletons, draugr, zombies and bone creatures are undead; land dreugh and crabs are animals; Almalexia, Vivec and bs_pc_minotaur are humanoids; Yagrum Bagarn and Dwemer golems are constructs; Cecaelia and golden saints are daedra; the sload and urnlings are other monsters.
- Tiles and hover previews: when a model shows no geometry, its x-version is used, as in the game (kwama warrior, kwama worker, ogre, lilim). If that is empty too, an icon replaces the blank tile: a flame, a magic effect, smoke, a lamp for lights without a model, or a cube with a question mark.
- The Object Window, Render Window and Cell View move only when dragged by the title bar. Clicks on tab buttons, labels and lists no longer shift the window.

# MFR Construction Set 3.5.3 (12.12.2026)

- Every set list in the Object Window shows the number of matching records next to each entry, and empty entries are hidden. This includes the All / Exteriors / Interiors list on the Static tab.
- Static: furniture, plants and trees, and rocks and terrain no longer show the All / Exteriors / Interiors list; it remains only for sets that are split by area. The Red Mountain set is gone: ex_gg_* and Sky_xRe_DS_Portcullis moved to Vivec, ex_redwall_* to Redoran.
- Weapons: the Netch leather set was removed (for weapons it is part of the name, not the material). Misc items: the Decorations set was removed, and Tableware recognises vases, urns, jugs, spoons, knives and more, including glued names from resource masters.
- Creatures: new sets Animals, Fish and water creatures, Spiders, Insects, Kwama and scribs, Dwemer constructs, Goblins and trolls, Other monsters, plus Daedra, Undead and Humanoids by record type.
- Body parts: filter by type (skin, clothing, armor) and body part.
- Leveled items: the Contents filter shows only lists that hold nothing but the chosen kind, nested lists included: weapons by type, armor by part and weight class (light, medium, heavy), clothing by type, jewelry, potions, ingredients, books, scrolls, misc items, tools, apparatus, lights.

# MFR Construction Set 3.5.2 (12.12.2026)

- Static model sets in the Object Window follow the loaded masters: the rules come from the real masters of the build. A set matches by ID and model name, so other master versions are handled automatically.
- Each set shows its number of statics, and empty sets are hidden. New sets: Mournhold, Indoril, Dres, Necrom, Common buildings, Ashlander, Cyrodiil, Nord, Ayleid, Breton, Redguard, Orc, Direnni, Tombs and crypts, Sewers, Mines, Sotha Sil, Red Mountain, Furniture, Plants and trees, Rocks and terrain.
- Existing sets were checked: prefixes absent from every master were removed and missing ones were added. Where an ID marks exterior or interior, the set takes it into account.
- Furniture and door sets on other tabs recognise object names from popular resource masters.

# MFR Construction Set 3.5.1 (12.12.2026)

- The Render Window Q menu has a new item, Select in Cell View: it opens the selected object's cell in Cell View, selects its row and scrolls the list to it. The camera does not move.
- The right-click menu of a struck-through Cell View row (Restore) no longer shrinks into a vertical strip.

# MFR Construction Set 3.5.0 (12.12.2026)

- Transfer between plugins: Edit → Copy for another plugin now also copies the new records of the source plugin that the objects depend on, by chain: scripts and IDs named in their text, enchantments, inventory items, spells, leveled lists, sounds, globals, owners and keys. The Paste from another plugin window offers a choice: Only what already exists (objects whose records are all in the active plugin's masters or in the plugin itself are pasted, the rest are skipped with the reason in the log) or Copy new records too (missing records are added to the active plugin, existing ones are never overwritten). One Ctrl+Z undoes everything. The transfer limit was raised from 512 to 1024 objects.
- Dialogue: reverting the last changed response of a topic to the master also removes the topic copy if it doesn't differ from the master, so the topic no longer shows as changed with no responses. A topic left empty by earlier reverts can be reverted from its right-click menu.
- Menu items no longer end with an ellipsis.

# MFR Construction Set 3.4.9 (12.12.2026)

- Master objects deleted by the active plugin can now be seen and restored. A toolbar button and View → Show deleted master objects show them in the Render Window as grey translucent ghosts where they stood in the master, and in Cell View as struck-through rows. A ghost can be selected but not moved or edited; Restore deleted object in the Render Window Q menu and Restore in the Cell View right-click menu remove the deletion from the active plugin, and Ctrl+Z deletes the object again.
- New report File → Functions → Deleted Master Objects…: every master object the active plugin deletes, with cell, ID, master and number columns; the search starts with the Scan button. The Cell View cell right-click item Deleted objects of this cell… opens the report for that cell only. Rows can be shown in the Render Window, restored one by one, as a selection or all at once, and the list can be saved to TXT.
- The report flags suspicious numbers: when a master was re-saved in TES CS without the reference index fix, a deletion can point to a number the master doesn't have, or to another object.
- File and resource tools (ESP / ESM ↔ JSON, the converter, merging, resource searches and cleanup, object numbers and so on) moved from the File menu into the File → Functions submenu, so the menu is less crowded.

# MFR Construction Set 3.4.8 (11.12.2026)

- New tool File → Find Unused Records…: lists objects, items, actors, leveled lists, spells, enchantments and scripts that the active plugin adds but nothing uses: no copies in cells and no mentions in records, scripts, responses or their conditions in any loaded file. A record needed only by other unused records is listed too. The Also check lua mods checkbox also searches MWSE and OpenMW lua mods for the IDs. The list can be saved to TXT, and records can be removed one by one, as a selection or all at once (Remove Unused…); one Ctrl+Z restores them.
- The weapon icon was redrawn as a double-bladed battle axe.

# MFR Construction Set 3.4.7 (11.12.2026)

- The model preview on hover no longer covers the right-click context menu in the Object Window and in the Cell View object list: it is hidden while the menu is open and comes back after the menu closes.

# MFR Construction Set 3.4.6 (11.12.2026)

- Deleting an object can also remove the links to it: its copies placed in cells and its entries in leveled lists, containers, NPCs and creatures. The checkbox in the confirmation window is on by default, and one Ctrl+Z restores everything. TES CS no longer reports missing objects.
- Response conditions: the function list is sorted alphabetically.
- Local and Not Local conditions offer variables from scripts, as in TES CS (the list used to be empty).
- Journal offers only journal topics; Item no longer offers lights that cannot be carried; Not ID offers only NPCs.
- ID field dropdowns open below the whole field and as wide as it, like the function list.
- Tab icons: the flask moved to Alchemy instead of the AL letters, Apparatus has a mortar and pestle, Misc has coin stacks, the door is shorter, Weapon is a grey axe, Spellmaking and Enchanting have magic icons. The NPC icon is shorter so neighbouring rows do not run together.

# MFR Construction Set 3.4.5 (10.12.2026)

- Double-clicking a script name in Start Scripts opens that script in Script Edit.
- Script Edit has a Show modified only button below the filter: the list keeps the scripts that the active plugin adds or changes.
- Toolbar, Object Window tab and utility icons have been replaced with original artwork; icons from TES CS are no longer used.

# MFR Construction Set 3.4.4 (10.12.2026)

- The User Guide has been tidied up. Paragraphs left at the end of the Compatibility tab (model sets, Object Window filters, NPC ownership, transfers between plugins, the «вас» hyperlink exception) moved to their own tabs. The Features in 3.4.0 block in the FAQ was distributed across the relevant sections. Open file…, Go To Cell, Duplicate (Ctrl+D) and copying object records between editor windows are now described. Russian command names match the interface, the Russian and English texts cover the same content, and repeated FAQ answers are shorter.
- The User Guide window title no longer ends with an ellipsis.
- The Object Window context menu item that opens the record usage report is now called Use Info (it showed «Реплика» in the Russian interface).

# MFR Construction Set 3.4.3 (10.12.2026)

- Undoing an added object before the plugin is saved restores the previous MAX_REF, so the next new object reuses that number. Numbers already written to the file at load or save are never handed out again.
- The Mesh Finder cell field can be filled from a dropdown of all loaded cells. The list has a name filter and shows exterior cells with their grid.
- In Cell View, right-clicking a cell opens a menu with Copy cell name and Copy cell contents. Render Window pastes the copied objects with Ctrl+V under the cursor, or with Ctrl+Shift+V at their original coordinates when nothing is selected.

# MFR Construction Set 3.4.2 (08.12.2026)

- Edit commands require a loaded master or plugin. Reopening a tool from Edit or File brings its existing window to the front.
- Paste object record now appears before Duplicate. Both menus enable it when the clipboard holds an object record and a plugin is active.
- Check All appears above Dialogue Conflicts. In Russian, Landscape Editing and its H shortcut fit on one line and the User Guide label uses two lines.
- Potion effect fields are wider. Dropdowns use a light background and left-aligned text rows, and still open at the current effect.

# MFR Construction Set 3.4.1 (08.12.2026)

- Render Window shows green travel destination markers for NPCs and creatures. Select Marker opens the destination cell and shows the route marker. Click a surface to place it and press Return to transfer its position to AI Data.
- Add destinations from the dropdown in the next empty Travel Services row. The arrows page through four rows at a time.
- Find Below Terrain and the path grid check ignore points up to six units below the ground, matching the display offset at the base of the point marker.
- The resource reload and tile view toolbar icons have changed. The reload command is explained in the Resources tab of the User Guide.
- Magic effect lists open at the selected effect. Fortify Magicka displays its own name in potions, spells, enchantments and ingredients.

# MFR Construction Set 3.4.0 (08.12.2026)

## New features

- AI Data → Services supports more than four travel destinations. Travel Services shows four routes per page. Add travel route opens the cell picker for the next destination.
- Object Search & Replace remembers its checkboxes until the editor closes. Confirmation is disabled when the requested selection or current cell is unavailable.
- The Refresh resources in memory toolbar button reloads configured data directories and archives. Newly added NIFs are available without restarting the editor.
- Object Window transfers full base records through the system clipboard between editor instances. It selects a pasted record in its own tab. Resource paths are retained and existing IDs are protected from overwrite.

## Merge and save

- Merge keeps deletions. Records, topics, responses, cells, landscape and path grids deleted by a plugin do not come back in the merged master. When the result keeps external masters, the deletion is carried into it. Landscape textures (LTEX), restocking and the active plugin priority work as before.
- A file that a mod manager keeps as a hard link is saved in place, so the link stays intact.
- The save backup goes to MFRCS_backup beside the editor, or to MFRCS_backup beside the plugin when the editor folder is not writable. If neither folder is writable, the file is not saved. The log shows the backup path.

## Text search and replace

- Replace finds matches in the whole active plugin, without the search list limit, and one Ctrl+Z undoes it.
- Replace does not change cells or scripts. Response IDs and their chain links stay unchanged. Responses longer than 512 characters after replacing are listed in the log.

## Resources and data folders

- With extra data folders configured, Find Unused Resources offers a choice: all folders or the main Data Files only. References are read from the chosen folders; only files in the main Data Files are moved to backup.
- openmw.cfg import expands ?local?, ?global?, ?userdata? and ?userconfig? and honours replace=data.

## Dialogue and scripts

- The .top file is read and written in Windows-1251 regardless of the plugin encoding. New hyperlinks in an ESM always use @...#; in an ESP they use @...# too when the plugin has no links yet or both styles are equally common, and {...} is kept only when it prevails. Existing links are left as they are. Voice subtitles get no hyperlinks.
- Error Check verifies that @ and # are paired; Journal Preview removes them from the text.
- The script compiler encodes strings with the active plugin encoding. An If/While block longer than 255 statements gives a warning; the bytecode is unchanged.
- A record parser or compiler failure no longer closes the editor: the record is not opened and the reason goes to MFRCS_crash.log.

## Safer file reading

- Corrupt lengths in ESP and NIF files and LEVI, LEVC and NIF counters no longer request gigabytes of memory: the record or model is rejected with an error.
- A short SCVR filter, a wrong AMBI size and large NIF skin partitions are read without panics or overflow.
- Clean and Compare Plugins tell apart responses of different topics with the same ID. Use Report, Find Object and object S&R find IDs with upper-case Cyrillic letters.
- Conversion to the merged MTB no longer makes temporary references persistent. A new plugin writes master names in its own encoding, and Clean finds masters with Cyrillic names.
- MessageBox button text longer than 254 bytes is a compile error. Space and Ctrl+A in Data Files text fields no longer toggle plugins. Creating a response with a taken ID no longer hangs.

## Other

- A landscape height step above 1016 units between neighbouring points is written clipped and gives a warning listing the cells.
- Check All shares plugin bytes with the editor and no longer doubles memory while it runs. The tile thumbnail cache grew to 512, so visible tiles are no longer redrawn in a loop.
- The undo history limit also applies to edits made outside the usual path. Deleting Path Grid points cancels a drag. Summed counts in S&R stay within the record limit.
- Data Files notes that the active plugin overrides all others in the editor.

# MFR Construction Set 3.3.5 (04.12.2026)

- View labels align with the checkbox labels. World uses the same left margin as Character and its last two commands open the path grid and landscape editors.

# MFR Construction Set 3.3.4 (04.12.2026)

- Path Grid has a third search button. It cycles through exterior points that the path grid check proposes raising to the terrain surface. The button is disabled in interiors.
- Check All runs in the background and shows its percentage to the right of the progress bar.

# MFR Construction Set 3.3.3 (04.12.2026)

- Data directories now has separate sections for data roots and the new plugin folder. Its Preferences button matches the OK button.
- World Testing commands are available when plugins are loaded. Escape closes every check window. Start and Save report use the same size.
- Check All recognises NPCs in LEVC lists and resolves creature sound sources by creature ID. Sound range findings label the minimum and maximum.
- Double-click a sound finding to open Sounds, select the record and scroll it into view.

# MFR Construction Set 3.3.2 (04.12.2026)

## Data directories

- Preferences → Data directories manages folder order. Later folders win when paths match. Loose files take precedence over BSA assets.
- Import the selected openmw.cfg to read data, an existing data-local, and fallback-archive. Data Files controls plugin load order and shows the effective file path when names match.
- Saving an existing ESP uses its original path. New plugins can use a separate folder. Resource search, previews, rendering, and checks use the configured folders.

## Checks and dialogue
- Every World Testing window waits for Start so the scope can be selected before the check runs.

- Dialogue Conflicts finds matching topic and object IDs and names both records and source files.
- Check All validates placed references and RefNums, teleport destinations, leveled lists, record values, and resource paths. A missing sound includes its SOUN ID and stored path. An available MP3 fallback is identified separately.
- Both checks support active-file and all-loaded-files scopes, navigation to records, and TXT export.
- Compare Dialogue Conditions matches the exact topic name and INFO ID, reports missing responses, and shows both values for each changed condition. The comparison can be exported to TXT.

# MFR Construction Set 3.3.1 (03.12.2026)

## Fixes

- Dragging and rotating placed markers commits the transform on mouse release. The edits survive pasting and scene reloads.
- Ctrl+Shift+V aligns a copy with the selected target’s current position and rotation. An exact overlap keeps the selected copy under the pointer.
- A Ctrl+Z press undoes one action. Holding the key no longer repeats Undo.
- The Russian and English histories show release dates from 2.7.4 onward. About shows the current release date.

# MFR Construction Set 3.3.0 (03.12.2026)

## Fixes

- Ctrl+Shift+V gives a single copy the selected Render Window instance’s position, rotation and scale. Selecting a new destination works with the same clipboard.
- Pasting a group onto a selected instance preserves its relative offsets. With no selection, Paste in Place uses the copied positions.
- The built-in User Guide now includes a FAQ for recent features and differences from TES CS.

# MFR Construction Set 3.2.9 (03.12.2026)

## New

- Path Grid can cycle through isolated points and points below the water level in the current cell.
- Edit → Mesh Finder finds and selects the nearest placed instance by cell, object ID or NIF path, and coordinates.

## Fixes

- Right-clicking or double-clicking a surface adds a point in Path Grid mode.
- PathGrids reports isolated points and points below the water level separately.
- Paste in Place preserves position, rotation and scale and runs once per keypress.
- Reference Data previews rotations immediately for placed objects and editor markers, including when using the spinner arrows.

# MFR Construction Set 3.2.8 (03.12.2026)

## New

- All World Testing dialogs can check either all loaded files or the active plugin only. Reports identify the chosen scope.

# MFR Construction Set 3.2.7 (03.12.2026)

## New

- Buttons in Preferences adjust or reset grid and angle snapping steps.

## Fixes

- Preferences stays in front of the workspace panels after changing Zoom.

# MFR Construction Set 3.2.6 (03.12.2026)

## Fixes

- World Testing shows progress counts beside the bars, keeps findings in a separate scrollable pane, and places the report and close buttons at the bottom.
- Double-click a finding to locate its object or cell in Render Window. Models with no placed instances open their record properties.

# MFR Construction Set 3.2.5 (03.12.2026)

- Zoom scales the UI while retaining the geometry of Object Window, Render Window and Cell View. Preferences adds − and + buttons with a 0.05 step and a 1.00 reset.
- Class can show only records with the Playable flag.
- Start Scripts highlights unknown IDs in red and accepts existing scripts only.
- World Testing checks models, exterior doors without teleports, unlinked interiors, missing NorthMarker references and land seams. Test All Cells and Test Interior Cells load scenes in Render Window in sequence.
- Test / Fix All PathGrids previews changes before applying them. Repairs are written to the active plugin and can be undone together.
- Each World Testing command can save a detailed TXT report, including partial results and individual proposed path grid point changes.

# MFR Construction Set 3.2.4 (01.12.2026)

- Search & Replace updates Count immediately. Cell View hides deleted references, including in modified-only mode.
- Fixed the scale of standalone frescoes in Anvil and texture loading for the Balmora Guild of Mages tree canopy.
- Resource scans use Data Files next to the editor. Organize Resources places rug meshes in u.
- The ESP / ESM converter updates extensions when switching types and shows conversion progress. MFRJSON opens with a clean log and defaults to the current date on JSON import.
- Light-theme tables in Object Window and Cell View use white backgrounds and black text. Both filters have a clear button.
- Dialogue topics are case-sensitive. An exact INFO ID finds and highlights its topic when no topic is selected.

# MFR Construction Set 3.2.3 (27.11.2026)

- The scene and model previews use the Decal layer with its own UV coordinates and alpha. This fixes the Anvil murals.
- Organize Resources puts rugs in f.

# MFR Construction Set 3.2.2 (26.11.2026)

- Recognized plant containers and plant statics go in f. Lights and unlit light models go in l. Blood, water, lava, tapestries and signs go in u for meshes and textures.
- The default layout places the Object Window on the left and stacks Render Window and Cell View on the right.

# MFR Construction Set 3.2.1 (26.11.2026)

- Interior Cell and Exterior Cell now have a Show modified only filter. Double-clicking an object ID shows that reference in the Render Window.
- The render overlay includes the selected object type next to its ID.

# MFR Construction Set 3.2.0 (25.11.2026)

- The Render Window has a Fly Mode. Press F9 to enter, look with the mouse, move with WASD and E/Q, and middle-click to approach a surface. Use the crosshair to select and move objects.
- Spell and enchantment type filters follow the editor language. Potion filters recognize standard ID suffixes and MFR asset names.
- Inventory icons are larger and draw directly on the object forms.

# MFR Construction Set 3.1.1 (25.11.2026)

- NPC tiles show the record's head and hair. Weapon thumbnails use a higher camera angle.
- Ownership and Preview Window now have a Pin option and more spacing. The Ownership context-menu command fits on one line.
- Filter the Object Window by clothing type, spell type, enchantment type or potion category. Clothing type and quality filters can be combined.
- Object forms use a consistent icon preview size. The separate Icon Preview has more spacing.
- Resizing record forms with tables makes more rows visible.

# MFR Construction Set 3.1.0 (25.11.2026)

- Icon previews show image bounds and transparency. The preview window offers native dimensions, 1×, 2×, and fit-to-window zoom.
- Updated Russian actor flags, fatigue and tool charge labels. Added a toolbar tile toggle and category icons for model-free records on five tabs.
- Added model sets and filters across several tabs, including activators registered for aL Craft.
- Ownership lists and highlights an NPC's placed objects, supports camera navigation and owner edits.
- Copy for another plugin and Paste from another plugin transfer placed references with dependency checks, fresh FRMRs, and a grouped undo.
- The converters and resource tools section of the File menu is sorted by its displayed labels.

# MFR Construction Set 3.0.1 (25.11.2026)

- Saved palette sets can be deleted from their context menu after confirmation. Records already loaded into the palette stay in place.
- Tile size and model set filters share one row on the Static tab.

# MFR Construction Set 3.0.0 (25.11.2026)

- Cell and selection statistics use the third section of the single-row status bar.
- Preview Window supports creature animation groups, mouse and arrow-key rotation, and scroll-wheel zoom.
- The MFRJSON command in the File menu is now labeled ESP / ESM ↔ JSON….

# MFR Construction Set 2.9.9 (25.11.2026)

- The palette sets menu stays open while the user clicks the name field and enters a set name.
- The selected object’s colored axes in Render Window are labeled X, Y and Z.
- The status bar shows statistics for the loaded cell and the selection.

# MFR Construction Set 2.9.8 (25.11.2026)

- Dialogue again highlights inherited topics in green when the active plugin contains them, including topics with unchanged headers.

# MFR Construction Set 2.9.7 (25.11.2026)

- Revert overridden objects, topics and responses to their master values from the context menu.
- Fixed Astral Dagoth Ur rendering. Creature tiles start facing the viewer, and tile tooltips show more record properties.
- Save named Object Palette sets across sessions. The Static tab offers architecture sets with exterior and interior filters.
- Preview inventory icons or open them with a configured image editor from the icon path menu.
- Hyperlink updates skip the lowercase Russian pronoun «вас» for the tower topic «Вас».

# MFR Construction Set 2.9.6 (25.11.2026)

- When scrolling tiles, the editor loads thumbnails for visible models first.

# MFR Construction Set 2.9.5 (25.11.2026)

- Tile tooltips show the name, script and model path.
- The Layers window has a Pin control.
- Scene geometry in front of an object occludes its selection box.

# MFR Construction Set 2.9.4 (24.11.2026)

- Fixed Object Palette growing after the Pin control was added. The window can be resized vertically again.

# MFR Construction Set 2.9.3 (24.11.2026)

## Changes

- Use View to show or hide Object Window, Render Window, Cell View and Object Palette.
- Object Palette has a Pin control.
- Updated both language editions of the User Guide and the author credit in About.

## Fixes

- The Dialogue Maximize button is hidden while the form is collapsed.

# MFR Construction Set 2.9.2 (24.11.2026)

## Changes

- Object Palette displays record types and icons and follows the Object Window list or tile mode.
- Both windows share the 1×, 1.5×, 2×, and 3× tile sizes. Q and E rotate the model under the pointer.
- Type the start of an ID to select the matching record in Object Window.

## Fixes

- The missing-textures report keeps its scrollbar at the edge. The scan ignores case and checks both .tga and .dds alternatives.
- Find Resource Usage highlights invalid input and requires an existing file of the selected type.
- Show modified only in Dialogue hides responses from masters. Dialogue and Landscape Edit Settings have a Pin control.
- Tiles have room for the second line of an ID.

# MFR Construction Set 2.9.1 (24.11.2026)

- Find Resource Usage and Find Meshes with Missing Textures can be open at the same time.

# MFR Construction Set 2.9.0 (24.11.2026)

- Data Files can edit an ESP's author and description while preserving its modification date and the rest of its data. ASCII-only plugins default to Windows-1251 to support Cyrillic names.
- The View menu adds an object palette and Object Window tiles. Drag collected records from the palette into Render Window. Tiles show rendered models and their IDs.
- Groups rotate around a shared center by default. Preferences retain individual rotation and add movement sensitivities and clipping distance. FOG also works in exteriors.
- Dialogue topics support incremental prefix search. H is scoped to Render Window. Dialogue and Landscape Editing can be pinned. Russian labels and the Cell View filter layout were improved.
- The File menu adds missing mesh texture and resource usage searches. NIF path fixing offers two Textures/ prefix modes. Both modes change .tga references to .dds.

# MFR Construction Set 2.8.4 (19.11.2026)

- Save and Exit and Save and Load keep edits open if saving fails or is canceled. Saving rejects a changed active file on disk or another loaded plugin as the destination.
- MFRJSON and Merge Plugins write through temporary files. Parse or write errors preserve existing output. Merge scratch files are cleaned up on failure as well.
- Merge Plugins retains moved and deleted references from external masters. Missing destination cells cause an error before the result is written.
- OpenGL resources are freed on partial shader and buffer creation failures.

# MFR Construction Set 2.8.3 (19.11.2026)

- Merge Plugins defaults to ESP and suggests MERGED.esp. Changing the plugin type updates the output extension.

# MFR Construction Set 2.8.2 (19.11.2026)

- Find Duplicate Resources displays the full report with a scan-load note and saves TXT on request.
- Merge Plugins is available directly from File. Reference index and duplicate ID priorities can be set independently. Deleted reference numbers count toward the reserved ranges.
- Fix NIF Texture Paths scans models for missing Textures/ prefixes and .tga references, fixes the paths on request and backs up the original meshes.
- Object Numbers for Merged MTB restores original master sizes when converting back. Resource reports use white output fields in the light theme.

# MFR Construction Set 2.8.1 (19.11.2026)

- File → Find Duplicate Resources groups byte-identical files in BookArt, Icons, Meshes, Textures and Sound. No plugins need to be loaded. A TXT report is saved next to the editor.
- Confirmed Windows Thumbs.db thumbnail caches can be deleted separately and permanently.
- The User Guide explains two-way TES CS compatibility and lists original editor bugs that MFRCS avoids.
- About and Version History open in the center.

# MFR Construction Set 2.8.0 (19.11.2026)

- Help → User Guide explains the editor features and how to use them.
- Preferences fits the window and scrolls when necessary, keeping OK accessible.
- Improved support for legacy NIF texture blocks and particle controllers. Empty meshes are reported separately. The resource scan notes that large installations can take several minutes.

# MFR Construction Set 2.7.9 (19.11.2026)

- The File menu can scan for unused resources, export a TXT list, and move candidates to backup after confirmation.
- The custom folder field accepts up to four characters.

# MFR Construction Set 2.7.8 (19.11.2026)

- Shared resources use the first eligible folder alphabetically. Textures inherit the model category; references with different extensions to the same texture no longer create separate copies.

# MFR Construction Set 2.7.7 (19.11.2026)

- Resource layout separates settings, progress, planned paths, renaming, and name collisions.
- Resources in standard folders or their MFR counterparts stay put, as do textures in the Textures root. Resources from third-party folders are categorized by record type.
- The model and icon path limit excludes the Meshes or Icons prefix.
- Changing destinations or editing filenames recalculates the plan in the background.

# MFR Construction Set 2.7.6 (19.11.2026)

- The File menu can organize the active plugin's meshes, icons and textures. Preview the updated paths; name collisions receive numeric suffixes.
- Cell View searches for the full typed prefix. In Data Files, double left-click checks a file and double right-click toggles active status.
- Q opens the menu only for a selected object in the focused Render Window. Print Screen and F8 step through idle animation and play the selected creature's sound.

# MFR Construction Set 2.7.5 (18.11.2026)

- Exterior cell borders (B) follow the terrain in dashed yellow. Dropping objects onto a surface (F) no longer flickers the terrain.
- Top view (T) points north. With no selection, isometric view (C) turns the camera in place. Centering when rotating with Shift is optional and off by default.
- Fixed reflection on bump-mapped meshes, including the iron deposits in Hinabi.
- Print Screen and F8 advance the animation preview by one frame.
- Latin and Cyrillic letters jump to matching rows in Cell View, Object Window, and Dialogue.

# MFR Construction Set 2.7.4 (18.11.2026)

- **Update Ref Indices.** Pure renumbering and unambiguous matches are handled automatically. Choose disputed matches by ID, cell and position in the tool window. New objects receive unused numbers above the old version's maximum.
- Saving a plugin with its own objects records MWSE_MAX_REF_INDEX even when no objects were added in the current session.
- **Render Window.** Fixed the secondary texture on the GITD Telvanni window. The glowing parts of lamps are visible in both lighting modes. With Bright Light off, placed lights illuminate nearby surfaces more clearly.
- **Window preferences.** New forms can open centered or in a cascade.
- **Object Window.** Shift+click selects a range, Ctrl+click toggles a row, and Ctrl+A selects visible rows. The button next to the filter selects matching rows and clears the filter on the next click.
- Fixed saving new records, empty cells, dialogue, path grids and landscape. Save and conversion backups use unique names. Fixed Cyrillic ID lookup and duplication of long IDs.

# MFR Construction Set 2.7.0 (13.11.2026)

## New
- File > Update Ref Indices: carries object numbers (ref indices) over from the old version of a plugin to the new one, so saves from the old version do not break when the new version was saved in the old CS and the numbers changed. Objects are matched by cell, ID and place (including ones moved up to 256 units). Matching objects get their old numbers, new content gets numbers above all old ones. The window shows how many numbers change, how many objects are new and how many are gone. Different plugins are reported as an error. Only the numbers change, the rest of the file stays byte for byte, and a .bak copy is kept.

# MFR Construction Set 2.6.7 (13.11.2026)

## Fixes
- Separate windows: the Data Files window (plugin selection) is now a window of its own, like the forms: it can be moved to another monitor and no longer hides under the Object Window and other windows.

# MFR Construction Set 2.6.6 (13.11.2026)

## Fixes
- Separate windows: question windows and main window dialogs (unsaved changes on exit and on loading, About, Version history, Launch Game, Move to Cell, replace and hyperlink progress, MFRJSON, Region Painter) now open on top of all windows instead of under the Object Window and other separate windows.
- Separate windows: File > Exit closes the program again.

# MFR Construction Set 2.6.5 (12.11.2026)

## Fixes
- Separate windows: the editor no longer slows down when a window is on a monitor with a different Windows scaling (for example 125% and 100%). With separate windows the program uses the main monitor scaling, and Windows adjusts the windows on the second monitor.

# MFR Construction Set 2.6.4 (12.11.2026)

## Fixes
- "Auto" encoding: Russian plugins no longer open as garbled text when detection mistook them for a Western encoding.

# MFR Construction Set 2.6.3 (12.11.2026)

## Fixes
- Separate windows: the editor no longer slows down when one of the windows is on a second monitor.
- Separate windows: forms have the triangle that collapses them into a narrow strip again (on the left of the Pin strip).

# MFR Construction Set 2.6.2 (12.11.2026)

## Fixes
- Separate windows: drop-down menus no longer have a black frame around them.

# MFR Construction Set 2.6.1 (12.11.2026)

## Fixes
- Separate windows: drop-down menus and submenus open above all windows and look as before, with no cut-outs in the windows below them.
- Separate windows: a click in any other editor window, Escape or switching to another program closes the open menu, as in TES CS.

# MFR Construction Set 2.6.0 (12.11.2026)

## Changes
- Separate windows are now off by default: all windows are inside the main window. Turn them on in Preferences with the "Separate windows" checkbox.

## Fixes
- Separate windows no longer cover menus: drop-down menus, submenus and lists of the main window are always shown above the Object Window, Render Window and Cell View.

# MFR Construction Set 2.5.9 (12.11.2026)

## New
- Separate windows, as in TES CS: Object Window, Render Window, Cell View and forms are independent Windows windows and can be moved to another monitor. They stay above the main window, dragging records from the Object Window into the Render Window and forms works across windows, hotkeys (Ctrl+S, Ctrl+Z, Ctrl+F, F3) work in any window.
- Preferences: "Separate windows" checkbox (on by default). When it is off, all windows are inside the main window again.

# MFR Construction Set 2.5.8 (12.11.2026)

## New
- Render Window: model environment maps (NiTextureEffect with a bump slot), as in TES CS. For example, the storm monarch shows its swirling glow on the arms and body again.

## Fixes
- Forms: the triangle in the title bar collapses the form to its title on Windows too (the form used to expand again during the collapse animation).

# MFR Construction Set 2.5.7 (12.11.2026)

## Fixes
- Forms: the Pin checkbox again keeps a form above the Render Window, Object Window and Cell View.
- Forms: the triangle in the title bar collapses the form to its title, a second click expands it again.

# MFR Construction Set 2.5.6 (12.11.2026)

## Changes
- Version history follows the interface language (Russian / English).

## Fixes
- Render Window: model parts with additive blending (glow, sparks, e.g. on the storm monarch) are drawn as in TES CS instead of black patches.

# MFR Construction Set 2.5.5 (12.11.2026)

## Fixes
- Render Window: a creature whose model in the record is only a skeleton without geometry is drawn using the x-version of the model next to it, as in the game (used to be a red cube).
- Render Window: models with a NiCollisionSwitch node are displayed (used to be a red cube).
- Render Window: model parts hidden by a visibility animation at the start (lightning, flashes) are not drawn, as in TES CS.
- Render Window: the scale from the creature form (Scale) is applied.
- Render Window: without Bright Light, a cell with zero lighting (Ambient and Sunlight) stays dark, as in TES CS. Previously default light was used instead of zero.

# MFR Construction Set 2.5.4 (11.11.2026)

## New
- Cell View: highlighting as in the Object Window ("Highlight modified records" setting). Cells and objects of the active plugin: blue for new, green when the plugin changes a master cell or object.

# MFR Construction Set 2.5.3 (10.11.2026)

## Fixes
- Dialogue: "Filter for" hides lines with a Local condition if the selected NPC's script has no such local variable, as in TES CS (e.g. extra dancingGirl and strongService lines in Greeting 1 and 5).
- The "..." button by the Script field and jumps from Text Finder: the window opens at once, without waiting for mouse movement.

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

# MFR Construction Set 2.5.1 (05.11.2026)

## Fixes
- Dialogue: when editing a line's result, new lines are written with CRLF, as in TES CS. Previously a line added in the editor was separated by a bare LF and the game merged it with the next one ("Expression Error ... CompileAndRun problem"). Same for line text, books and scripts.

## New
- Clean Plugin: finds and fixes line breaks without CR in dialogue results and texts, books and scripts.
- Clean Plugin: fixes no longer rebuild the lists after each record, hundreds of records are fixed at once.

# MFR Construction Set 2.5.0 (05.11.2026)

## Fixes
- Render Window and preview: NIF models of version 4.0.0.0 (e.g. from Properly Smoothed Meshes: Dwemer coherer, pipe, dishes, tables) are displayed instead of a red cube.
- Render Window: Ctrl+X, Ctrl+C, Ctrl+V and Ctrl+Shift+V work after clicking the window, even if the cursor then moves to another window. Pasting into a freshly loaded cell places objects in front of the camera, not at the previous cell's coordinates.
- Edit menu: Cut Render, Copy Render, Paste Render and Paste in Place work.

## Changes
- Jumping to an object (Use Report, object properties, etc.) selects the cell in Cell View, lists its objects and selects the right one, as in TES CS.

# MFR Construction Set 2.4.10 (05.11.2026)

## Fixes
- NPCs and creatures: the Corpses Persist checkbox is written to the record flag, as in TES CS. Previously the form could not be saved with it ("unrecognized named flag"), and existing records did not show the checkbox.

# MFR Construction Set 2.4.9 (05.11.2026)

## New
- Object Window: several objects can be selected (Ctrl + click, Shift + click) and dragged together into an inventory, form lists or the Render Window. In the render they line up next to each other under the cursor; one Undo step.
- NPC: clicking the Stat Value header sorts skills ascending, clicking again sorts descending.
- Globals: new and renamed variables are highlighted until the plugin is saved, like modified objects.

## Fixes
- NPC: unchecking Auto Calculate Stats keeps the values calculated from race, class and level, as in TES CS.
- NPC: with Auto Calculate Stats on, the skills table uses the normal text colour.

# MFR Construction Set 2.4.8 (04.11.2026)

## Fixes
- Script compiler: IDs shorter than 4 characters ("Vos", "aoz", "Rat", "Ken") are written with a trailing null, as in TES CS. This caused "Unable to find dialogue topic/journal" and "Infix to postfix" errors in the game.
- Spellmaking: for abilities, curses, diseases and blights the Duration and Spell Cost fields are disabled and always 0.

## New
- Clean Plugin: sets Duration and Spell Cost to 0 for abilities, curses, diseases and blights.

# MFR Construction Set 2.4.7 (03.11.2026)

## Fixes
- Dialogue: a topic can be created and renamed with spaces at the start and end of the name, as in TES CS. "Rimintil " and "Rimintil" are different topics.
- Data Files: after "Master dates" the masters are re-sorted by the new date at once.

## Changes
- Version history shortened: only the changes themselves remain.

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

# MFR Construction Set 2.4.5 (03.11.2026)

## Fixes
- Script compiler: a deleted variable in a numeric argument ("arena varnand".str) compiles as in TES CS.
- Cell View: all objects of the cell from all loaded files are shown.
- Cell View: Show modified works as in TES CS.

# MFR Construction Set 2.4.4 (03.11.2026)

## New
- Script Edit: highlighting of if/endif and while/endwhile pairs, unpaired words in red.
- Script Edit: the line with an error is highlighted on Save and Compile, and the cursor jumps to it.
- Recompile All: double-clicking an error opens the script at that line, up to 400 errors in the log.
- Script Edit: "Copy log" button, clear-filter cross.
## Changes
- Script Edit: the "Copy text" and "Copy log" buttons are the same size as the others.
- Interior Cell and Exterior Cell open at the same size without a plugin.

# MFR Construction Set 2.4.3 (03.11.2026)

## Fixes
- NPC head and hair with their own animation.
- Helper cubes on NPC arms and legs.
- Pants with boots looked like underpants.
- Version history includes the current version.

# MFR Construction Set 2.4.2 (31.10.2026)

## Fixes
- Interior Cell and Exterior Cell windows opened huge.
- Landscape window: an extra piece of the preview panel.
- NPCs with Auto Calculate show autoselected spells, as in TES CS, and remove them when the box is checked again.

# MFR Construction Set 2.4.1 (31.10.2026)

## Fixes
- NPC: unchecking Auto Calculate Stats writes the autoselected spells, as in TES CS.
- Beast race NPCs get base_animKnA.nif, as in TES CS.
- A master no longer becomes the active file on autoload.

# MFR Construction Set 2.4.0 (31.10.2026)

## New
- Preferences: "Open last plugins on startup".
- Dialogue: button to reset topic and line filters, "Index" field on the Journal tab.
## Changes
- The form font is fixed and does not depend on window size; "Zoom" enlarges forms too.
- Forms open without empty space and do not go off screen.
- Dialogue: tabs in two rows if the Russian names do not fit.
## Fixes
- Russian labels overlapped fields and buttons.
- A master record changed in a plugin is saved with the same string bytes, as in TES CS.
- New records in a plugin follow the type order, as in TES CS.

# MFR Construction Set 2.3.2 (30.10.2026)

## Changes
- Renaming into an existing topic: the lines go to the start of the topic.
## Fixes
- Lines were attached to a topic that differed only in case.

# MFR Construction Set 2.3.1 (30.10.2026)

## New
- Dialogue: renaming topics in the list (F2, clicking the selected topic, context menu), as in TES CS. Lines move to the topic with the same name.
- Plugin merge window as in MFRJSON.exe.
## Changes
- Data Files: nothing is selected on open, buttons aligned.
## Fixes
- Fields and buttons of the MFRJSON, merge and converter forms went off the edge.
- Esc while renaming a topic closed the dialogue window.

# MFR Construction Set 2.3.0 (30.10.2026)

## New
- File menu: MFRJSON, "Object numbers for merged MTB" and "ESM / ESP converter" forms.
- Data Files: Check All button.
## Changes
- Data Files: buttons in "Load order" and "Checks and selection" groups.
- A master file cannot be active; an ESM opens for viewing only.
## Fixes
- Data Files: "Max object number" overlapped its label.

# MFR Construction Set 2.2.2 (29.10.2026)

## New
- Object Window, Count: containers and NPC and creature inventories are counted, as in TES CS.
- Dialogue: "Line ID" column.
- NPC: Add Animation File button with file selection, NifSkope and removal.
## Changes
- Interior Cell, Exterior Cell, Go To Cell and Clean Plugin are laid out as in TES CS.
## Fixes
- About 90 labels remained in English.
- Russian text was cut off or overlapped neighbouring elements.

# MFR Construction Set 2.2.1 (29.10.2026)

## Fixes
- Object Window, Count: entries in leveled lists are counted, as in TES CS.

# MFR Construction Set 2.2.0 (29.10.2026)

## New
- Layers window (View - Layers Window), as in CSSE: up to 32 layers, visibility and highlighting, csse_layers.toml shared with CSSE.
- Render Window: Ctrl + digit hides a layer, Shift + digit turns on highlighting.
- Q menu: Assign Selection to Layer.
- "Move" cursor over the selected object, as in TES CS.
## Fixes
- Clicking past the model inside the selected object's box selected and moved the object behind it.

# MFR Construction Set 2.1.2 (29.10.2026)

## Changes
- The MFRCS_backup folder keeps the last 20 copies of each plugin.
## Fixes
- After Save with new records, windows could show or change another record.
- Unsaved landscape and path grid edits were not written to the file on Save.
- Save during batch text replacement or hyperlink placement.
- Loading another set of plugins did not reset the Render Window and edit modes.
- Undo slowdown on large bulk edits.
- Video memory leak when reloading a texture.
- Preferences: a label overlapped the neighbouring column.

# MFR Construction Set 2.1.1 (29.10.2026)

## New
- Render Window: box selection (LMB on empty space), with Ctrl adds to the selection.
## Fixes
- Q menu: Align References was unavailable with one selected object.

# MFR Construction Set 2.1.0 (29.10.2026)

## New
- Render Window: Q key menu, as in CSSE: Set Snapping Axis (six axes), Align References, reset and random rotation and scale, Use Group Scaling, Use World Rotation Axis, Hide Selection, Hide landscape and Hide water, Save State to QuickStart, position for testing in the game.

# MFR Construction Set 2.0.2 (29.10.2026)

## New
- The hyperlink report shows lines with suspicious brackets: unpaired { or @, extra }, nested brackets, a link that is too long.

# MFR Construction Set 2.0.1 (29.10.2026)

## Fixes
- Hang on damaged NIF models.
- Model parsing errors no longer crash the program.
- Cell View: Ref Count did not update after an edit.
- Memory use for Undo, texture cache and damaged BSA archives is limited.

# MFR Construction Set 2.0.0 (29.10.2026)

## Fixes
- An NPC with one glove was drawn with a pair.
- The program could fail to close after editing NPCs and saving.

# MFR Construction Set 1.9.10 (29.10.2026)

## Fixes
- NPC: clothing showed through armour; a robe covers the body as in the game.

# MFR Construction Set 1.9.9 (29.10.2026)

## New
- Dialogue: search by line text.
- Text Finder: clicking a response opens Dialogue on that line.
## Fixes
- Changing an ID without a copy updates references to the object in the plugin.
- NPC: armour fully replaced clothing in the slot, skirts were skipped.

# MFR Construction Set 1.9.8 (29.10.2026)

## New
- Changing an ID in an object form asks "Create a new object?", as in TES CS.

# MFR Construction Set 1.9.7 (29.10.2026)

## Fixes
- With only the original MTB loaded, edits create a new plugin, as in TES CS. Previously some actions reported "no active file".

# MFR Construction Set 1.9.6 (29.10.2026)

## Fixes
- Cell View: Ref Count with the original MTB is counted over all files of the cell, as in TES CS.
- Landscape textures with the original MTB.
- Record highlighting turned on when the master itself was active.

# MFR Construction Set 1.9.5 (29.10.2026)

## New
- Smoke and fog on models are hidden by default, turned on in View and Preferences.
## Fixes
- Path Grid: a point jumped back when moved with Z.

# MFR Construction Set 1.9.4 (29.10.2026)

## New
- Object Window: highlighting of active plugin records, as in CSSE (green for a master edit, blue for a new record), also in Dialogue.
- Object Window filter: case sensitivity, regular expressions, choice of search fields, "Clear filter on tab change", "Hide deprecated".
- Text Finder: regular expressions in search and replace.
## Changes
- Path Grid: each edit is written to the plugin at once and undone with Undo; one Close button instead of Save and Cancel.

# MFR Construction Set 1.9.3 (29.10.2026)

## New
- Data Files: "Object numbers (Tribunal / Bloodmoon)" converts plugin object numbers between the original MTB and the merged MTB+MFR master, with a .bak copy.
## Fixes
- An extra column in NPC and creature inventories.
- Column widths in NPC and creature forms changed in both at once.

# MFR Construction Set 1.9.2 (28.10.2026)

## Fixes
- Landscape Edit: Undo and Redo while editing the landscape, each stroke is one step.
- Texture painting depends on Edit Radius, as in TES CS.

# MFR Construction Set 1.9.1 (28.10.2026)

## New
- Edit - Find (Ctrl+F), Find Next (F3), Find Prev (F2): Find Object window as in TES CS, jumping through copies of the object in all cells.
- Landscape Edit: colour 1 and colour 2 on LMB and RMB, eyedropper with Ctrl, 16-colour palette.
- Data Files: arrows and Shift in the list, a second Select all clears the selection.
## Changes
- The H key always opens the landscape menu.
- Master dates refined.
## Fixes
- The Render Window shrank when moved past the screen edge.
- Preferences: groups did not fit in the window.
- RMB in landscape mode opened the "Add item by ID" menu.
- Version history again contains all versions since 0.1.0.

# MFR Construction Set 1.9.0 (28.10.2026)

## New
- Data Files: name filter, "Master dates" button.
- Save prompt on exit and when loading other plugins.
## Changes
- Cell View: an asterisk only when the active plugin has masters; rows changed since the last save are highlighted orange.
- Landscape Edit: controls as in TES CS (LMB height, RMB painting), the brush circle follows the cursor, Show Preview opens the right part of the form.
- Moving objects between cells is off by default, turned on in Preferences.
## Fixes
- A line edit was not written to the file if Save was pressed immediately.
- Object selection was not cleared while editing the path grid.

# MFR Construction Set 1.8.8 (28.10.2026)

## New
- Preferences: checkbox for the 512-character check in HyperLinks.

# MFR Construction Set 1.8.7 (28.10.2026)

## Changes
- The 512-character check when placing hyperlinks is off by default (limit512=1 in MFRCS.ini turns it on).

# MFR Construction Set 1.8.6 (28.10.2026)

## New
- Cell View: "Move to cell…" in the object right-click menu, keeping the reference number.
- Landscape Edit Settings as in TES CS, painting with vertex colours and textures.
## Changes
- Show modified only in Object Window and Cell View shows records of the active plugin.
- Start Scripts: form as in TES CS, Remove Script just removes the script from start scripts.

# MFR Construction Set 1.8.5 (28.10.2026)

## Changes
- Hyperlinks are not placed in a line if it would become longer than 512 characters. The report lists such lines.

# MFR Construction Set 1.8.4 (28.10.2026)

## New
- Landscape height editing (World - Landscape Editing, H key): raise, lower, Flatten, Soften, brush radius and falloff. Shared vertices on cell borders are edited in both cells.
## Changes
- Exteriors without a name and region are named after sDefaultCellname ("Wilderness"), as in TES CS.

# MFR Construction Set 1.8.3 (28.10.2026)

## New
- Text Finder in the style of Text Search from TES CS.
- Landscape Edit Settings form as in TES CS.
## Changes
- Preferences scales together with its content.
- Mini-form buttons as in TES CS, Version history scrolls to the end.
- Enchanting: empty effect rows without zeros, skill or attribute filled in at once.
- Exteriors without a name show the region name.
- NPCs use race height and weight.
- About 100 interface strings got an English version.
## Fixes
- Blurry icons in the preview.

# MFR Construction Set 1.8.2 (27.10.2026)

## New
- File: Compare Dialogue Conditions, as in TES CS.
- Preferences: object selection style.
- Interior Cell and Exterior Cell can be open at the same time, object list sorting.
## Fixes
- Selecting a large mesh hid translucent objects inside it.
- Lighting from light sources without a model.
- Torch and candle flames were not drawn.
- Mirrored left NPC pauldron.

# MFR Construction Set 1.8.1 (27.10.2026)

## Changes
- Creatures and NPCs are selected by a bounding box, as in TES CS.
- Import Data and Export Data: menu items as in TES CS.
- Arrows, PageUp, PageDown, Home, End in all Object Window lists.
- Windows can be partly moved off screen.
- Icons are drawn without blur.
## Fixes
- Dwemer pipes fell down.
- Creatures and NPCs with their own model were drawn as a white dummy.
- Windows with light sources inside models were cut off.
- Material transparency on translucent models.

# MFR Construction Set 1.8.0 (27.10.2026)

## New
- Import Data for all 28 files, as in TES CS, with a summary before writing and undo in one step.
- Search & Replace: replacement in leveled lists and inventories, report after replacement.
## Changes
- Export Data matches the TES CS format.
- Undo reverts the whole Search & Replace in one step.

# MFR Construction Set 1.7.0 (27.10.2026)

## New
- File: Export Data to text files, as in TES CS.
- Path Grid: number of separate networks in the form title.
- Type and toolbar icons from the original TES CS.
## Changes
- NPC: service flags are taken from the class, as in TES CS.
- Markers inside models are visible when markers are on.
## Fixes
- Rotated Dwemer corridors.
- White Flora_tree trees.
- Closing the Path Grid form left the grid editor on.
- Preferences: buttons and groups went off the edge.

# MFR Construction Set 1.6.0 (27.10.2026)

## New
- AI Data form for NPCs and creatures as in TES CS: AI Data, AI Packages, Services.
- The Dialogue button in the NPC form opens that NPC's dialogue.
- Game launch button on the toolbar (Morrowind or OpenMW), paths in Preferences.
- The "..." button by the Enchantment field opens the enchantment.
- About: "Version history" button.
## Changes
- Undo for hyperlinks, Undo limit 20000 edits.
- Water is more transparent, region name in the Render Window title.
## Fixes
- Trees with LOD and models with NiTriStrips were not drawn.

# MFR Construction Set 1.5.9 (27.10.2026)

## New
- Path Grid as in TES CS: view, controls, Path Grid form with Generate Default Grid, Granularity, Save User Points.
- Dialogue: three hyperlink buttons (line, topic, whole plugin), .top file support, report with export to TXT.
- NPCs hold the weapon and shield from their inventory.
- View menu: Markers, Collision, Light Radius, Wireframe, Bright Light, Fog toggles, Isometric and Top views.
- Preferences: "Model preview on hover" checkbox.
## Fixes
- An item dropped into an NPC form inventory also appeared on the cell floor.

# MFR Construction Set 1.5.8 (27.10.2026)

## New
- NPCs in the Render Window are assembled from body parts, head, hair, armour and clothing.
- Creatures in an idle pose from their own models, Leveled Creature as a marker, as in TES CS.
- Path Grid: path grid points and connections, editing with mouse and keys.
- Text Finder: replacement progress indicator.
## Fixes
- Search & Replace: the ID list was cut at 5000.
- Cell View: Path for interiors was counted wrong.

# MFR Construction Set 1.5.7 (27.10.2026)

## New
- Info (Use Report) in the Object Window right-click menu: where an object is used and which cells it is in.
- Search & Replace as in TES CS: replacing objects in the world.
- Edit - Text Finder: text search and replace in a separate form.
## Fixes
- Data Files: the last row went past the frame, the window behaved differently from other forms, a plugin from JSON did not appear in the list at once.
- Cell View: the object list did not update after edits.

# MFR Construction Set 1.5.6 (24.10.2026)

## New
- A DoorMarker can be dragged and rotated with the mouse.
- Preferences: Alt snapping as in TES CS, object side choice, RMB rotation towards the cursor.
- An object from a neighbouring cell makes that cell the main one.
## Changes
- Preferences in two columns.
- Adding and removing objects in the Render Window is faster.
## Fixes
- An object "flew off" if Alt, Z, X or Y was released before the mouse button.
- Landscape seam between cells.

# MFR Construction Set 1.5.5 (24.10.2026)

## Fixes
- Alt + drag: the object no longer sinks into the surface.

# MFR Construction Set 1.5.4 (24.10.2026)

## New
- Alt + drag: the object lands on the surface under the cursor and tilts along it.
- Grid snapping with multiple selection is based on the last selected object.
## Fixes
- Count in the Object Window did not grow when objects were added; a reference in the cell could be lost.
- New objects are written as temporary, as in TES CS (except NPCs and creatures).
- A copy into another cell no longer carries the owner over.
- Double-clicking a Leveled Creature opens its form.

# MFR Construction Set 1.5.3 (24.10.2026)

## New
- Objects can be added to the Render Window by dragging from the Object Window or via RMB "Add object by ID".
- Cell View: arrows move the selection in the list that was clicked last.
## Changes
- Item Reference Data fits in one row, Static, NPC and Creature forms aligned.
- Extra Data: when turned on, the item's health is at maximum at once.
- Light sources without a model and Leveled Creatures are selected via Cell View.
- Object IDs are cleared of leading and trailing spaces and invisible characters on Save.
- Warning when an object, script and topic share an ID; warning about empty line text.
## Fixes
- New objects in cells with a non-standard subrecord order were lost when writing.
- Extra scale on new objects.

# MFR Construction Set 1.5.2 (24.10.2026)

## New
- DoorMarker: double-click opens the marker form, Select Door / Select Marker jump between the door and the marker.
- Grid and angle snapping buttons on the toolbar, steps in Preferences.
## Changes
- Object forms opened from the Render Window show only the fields the type has. Coordinate edits are visible at once, Save and Revert in the block, unsaved changes prompt on close.
- Cell View: DoorMarker in the list and in Ref Count, as in TES CS; double-click shows the object close up.
- Fog darkens the Render Window background.
## Fixes
- Flicker when rotating the camera in an exterior.
- Creatures lay on their side.

# MFR Construction Set 1.5.1 (24.10.2026)

## New
- Double-clicking an object in the Render Window opens its form with the Reference Data block, as in TES CS: position, rotation, 3D Scale, Extra Data, Teleport, Locked.
- Preferences: how many exterior cells to load around the selected one (1, 3 x 3 or 5 x 5).
- Cell View: sorting by clicking a column header.
## Fixes
- Flicker on Shift + mouse movement.
- Sharp landscape texture seams.
- Exterior water covers the whole cell.

# MFR Construction Set 1.5.0 (24.10.2026)

## New
- Render Window: moving objects with the mouse (with X, Y, Z along an axis), RMB rotation, scaling with S, F drops to the surface, Delete, Ctrl+D, Ctrl+C / Ctrl+X / Ctrl+V, undo and redo.
- Object edits are written to the active plugin as in TES CS, new objects get numbers via MAX_REF.
- Water with the water00 texture.
## Changes
- Object selection as in TES CS: an object inside can be selected through the back faces of a model.
- The selected object is outlined with a thin blue line along its silhouette.
- Shift + mouse movement rotates the view around the selection.
## Fixes
- A quick click in the Render Window was lost.
- Delete and Ctrl+D in the Render Window no longer touch the record selected in the Object Window.

# MFR Construction Set 1.4.2 (23.10.2026)

## New
- Render Window: selection as in TES CS (blue outline along the silhouette and X/Y/Z axes).
- Bright Light and FOG buttons on the toolbar, fog in interiors.
- Particles are drawn as textured planes.
## Fixes
- Hotkeys did not work with the Russian keyboard layout.
- Middle and right mouse buttons in the Render Window.
- Models with unknown NIF blocks disappeared entirely, NiSwitchNode was drawn as a red square.
- Object rotation order refined to match TES CS.

# MFR Construction Set 1.4.1 (23.10.2026)

## New
- Render Window: markers (NorthMarker, DoorMarker, TravelMarker etc.) with their own models, bulbs on light sources, arrows for doors from other cells leading here.
- Water in interiors.
- Lighting from cell parameters when Bright Light is off.
## Fixes
- Wrong rotation of some objects.
- Hotkeys in the Render Window did not work.

# MFR Construction Set 1.4.0 (23.10.2026)

## New
- Render Window: double-clicking a cell in Cell View loads it into the Render Window. Landscape, water and objects with models and textures, neighbouring cells.
- Camera and hotkeys as in TES CS, object selection with LMB (Ctrl adds).
- Toggles: A bright light, B cell borders, L light radius, M markers, Shift+C objects, F4 collision, W wireframe, F5 reload cell, D deselect.

# MFR Construction Set 1.3.7 (23.10.2026)

## New
- "Undelete" button for a record marked as deleted.
- Data Files: "Uncheck all" button, choice when merging checked files with masters.
- Dialogue: "Error Check Results" compiles Result scripts and shows errors with line numbers.
## Changes
- Start Scripts: form as in TES CS.
- Globals, Classes, Birthsigns, Factions: buttons of the same size on a grid.
- The delete window warns that after cutting a plugin record the master version will be visible again.
- "Fix markers" is available only for a build without masters.
## Fixes
- Start Scripts: numbers were shown instead of script names, a new script wrote its name into the DATA field.
- Scrollbar flicker in Cell View.
- The log and texture cache in memory no longer grow without limit.

# MFR Construction Set 1.3.6 (23.10.2026)

## New
- Region Paint: Region Painter window as in TES CS (painting regions with the mouse, Undo, Done).
- Region: Undo button, right-click menu in the sound table.
- Interior Cell: creating a new cell via an ID input window.
- Cell object table, the "Copy..." button copies the object position for a script.
## Changes
- Interior Cell and Exterior Cell: ID editing, Apply, Revert, OK buttons at the bottom of the form.
- Preferences and Game Settings: even layout of fields and buttons.
## Fixes
- False name length warnings for PGRD and LAND.
- "Behave Like Exterior" hid the region field.
- The cell list filter showed letters through.

# MFR Construction Set 1.3.5 (23.10.2026)

## New
- Interior Cell and Exterior Cell are two separate windows in the TES CS layout.
- Region: form as in TES CS (weather, map colour, sounds).
- Dialogue: right-click menu in the line table "New / Copy / Delete", Del deletes a line.
- Sounds: manual sound file path entry with a check.
- Data Files: MFRJSON block (to JSON, from JSON, merge, restore markers), MWSE_MAX_REF_INDEX display.
- New cell objects get numbers above MWSE_MAX_REF_INDEX, the variable is updated on save.
## Changes
- Sound Gen: the sound plays when a record is selected.
- Cell name length is not limited to 31 characters.
- Skills: spacing in the form and list padding.
## Fixes
- Letters in line table rows were cut off at the bottom.

# MFR Construction Set 1.3.4 (22.10.2026)

## Fixes
- Flicker and lightening of the form header on Pin.

# MFR Construction Set 1.3.3 (22.10.2026)

## Changes
- Pin no longer opens a separate window: a pinned form just stays on top of the editor windows.

# MFR Construction Set 1.3.2 (22.10.2026)

## Changes
- The version is shown in the window title and the status bar.
- Esc closes Script Edit and Dialogue.
- Birthsign: spell icons in the list.
- Script Edit: the folder icon creates a new script, the new script field is at the top of the left column.
## Fixes
- Crash on Save in Script Edit.
- On a failure the program writes MFRCS_crash.log and shows an error window instead of closing.

# MFR Construction Set 1.3.1 (22.10.2026)

## New
- Script Edit in the TES CS layout: icon bar, Previous/Next Script, Recompile All, "Line N\total" line, asterisk in the title for unsaved edits.
## Fixes
- Forms stretched by themselves on mouse movement.
- Esc did not close forms.
- Pin no longer moves the form.
- The input field frame no longer cuts off the first letter.

# MFR Construction Set 1.3.0 (22.10.2026)

## New
- Script Edit edits scripts: text editing, Compile checks, Save compiles and writes to the active plugin. Errors are shown under the editor with the line number; a script with an error cannot be saved.
- New script and script deletion.
- The script compiler writes the same bytecode as the original TES CS.

# MFR Construction Set 1.2.0 (22.10.2026)

## New
- Dialogue: topic name search box above the topic list.
- Faction, Reactions table: "New" item in the right-click menu.
- Preferences: NifSkope block with the path to NifSkope.exe.
- Table column widths can be changed by dragging the header border.
## Changes
- Forms live inside the main window and share one stacking order with the Object Window, Render Window and Cell View, as in TES CS.
- Esc closes only the top form.
- Race and Birthsign: spell table columns as in TES CS.
- Dialogue: up/down arrows switch topics, or lines after clicking the line table.
## Fixes
- Double frame on input fields.
- Dragging spells into Race and Birthsign works again.
- A freshly created topic no longer gets other topics' lines.

# MFR Construction Set 1.1.1 (22.10.2026)

## Changes
- Magic Effects: empty sound and visual fields show default values in grey, as in TES CS.

# MFR Construction Set 1.1.0 (22.10.2026)

## New
- Birthsign: constellation texture to the right of the form, texture choice with manual path entry.
- Class: class level-up image to the right of the form.
- Race and Birthsign: spells can be dragged into the table from the Object Window.
- Dialogue: up/down arrows switch lines, left/right move a line up/down in the topic.
## Changes
- Forms without "Pin" go under the Object Window, Render Window and Cell View when those are clicked, as in TES CS.
- Esc closes the Race, Class, Birthsign, Faction, Skills, Globals, Preferences forms.
- Faction: seven favoured skill drop-downs, ranks always in ten rows, as in TES CS.
- Skills and Magic Effects: New and Delete buttons removed, as in TES CS.
- Dialogue: six Fun/Var columns; a master line goes to the active file under its topic when edited.
- The empty part of tables is ruled with rows to the bottom, as in TES CS.
## Fixes
- ID and name fields: the first letter no longer hides under the frame.
- The scrollbar and list rows no longer drift apart in height.

# MFR Construction Set 1.0.0 (22.10.2026)

## New
- Race, Class, Birthsign, Faction windows in the TES CS layout.
- Globals: Rename button, Delete with confirmation.
- Preferences: "Remember window layout" and "Open form windows pinned".
## Changes
- Skills: fields aligned, arrows, Home and End work, there is a Pin checkbox.
- The language switch moved to Preferences.
- Missing label translations added.

# MFR Construction Set 0.9.0

## New
- Mesh button: "Choose file…" / "Open in NifSkope" menu (the NifSkope path can be set in MFRCS.ini).
- Arrows, Home and End work in item and spell tables.
## Changes
- Scrollbars are grey, not black.
- Forms stay above the main window and do not hide behind it.
- Effect, attribute and skill lists are alphabetical.

# MFR Construction Set 0.8.0

## Changes
- Look as in original Windows windows: sunken fields and checkboxes, raised buttons, drop-down lists with a separate arrow button, group frames.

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

# MFR Construction Set 0.6.0

## New
- If only masters are loaded, the first edit creates a new plugin with those masters, and a file name is suggested on save.
- Light: "Select Color" button with a palette.
- Container, Leveled Item, Leveled Creature: tables as in TES CS, adding an item by ID.
- NPC and Creature in the TES CS layout: heads and hair by race and sex, faction rank as a list, Items / Spells tabs, skill table.
- Esc closes a form. The "Pin" checkbox keeps a form above other windows.
- Dragging a record from the Object Window into a container, inventory, spells and leveled lists, with a type check.
## Changes
- Forms: Tahoma font, as in TES CS; drop-down lists open on the selected item.
- Apparatus, Door, Misc Item: fields placed as in TES CS.
- Spellmaking, Enchanting, Alchemy: cost, charge and price are calculated as in TES CS with Auto Calculate; for effects without magnitude it is always 1.
- Toolbar icons from the original TES CS.

# MFR Construction Set 0.5.0 (21.10.2026)

## New
- View menu: "Remember window layout" and "Reset window layout".
- Meshes and Icons fields: "enter path manually" checkbox with a check that the file exists.
- Button bar as in TES CS, object type icons in Object Window tables.
## Fixes
- Russian labels in forms no longer overlap the fields.

# MFR Construction Set 0.4.9 (21.10.2026)

## New
- Data Files window as in TES CS: sorting by date, manual load order (Alt+up / Alt+down), "Order by date", selection with Ctrl and Shift, Ctrl+A, bulk enable and disable.
- Limit of 255 plugins.

# MFR Construction Set 0.4.8 (21.10.2026)

## Fixes
- Texture artefacts in the model preview.

# MFR Construction Set 0.4.7 (21.10.2026)

## Changes
- Magic effect flags are view-only, with tooltips.
- Summon04 and Summon05 slots are labelled as places for custom summons.

# MFR Construction Set 0.4.6 (21.10.2026)

## Fixes
- Crash when reloading plugins.

# MFR Construction Set 0.4.5 (21.10.2026)

## Fixes
- The table header does not scroll with the rows.
- Correct names for 16 effects whose GMST is named differently (e.g. Corprus and sEffectCorpus).
- Summon04 and Summon05 effects are shown even in plugins without their own MGEF records.

# MFR Construction Set 0.4.4 (20.10.2026)

## New
- Magic Effects, Sounds and Sound Gen windows in the TES CS layout.
## Changes
- The program window opens maximized.
- Model preview: transparency, back-face culling, BMP files and uncompressed DDS.

# MFR Construction Set 0.4.3 (20.10.2026)

## Changes
- The model preview is shown from the front, rotated with Q and E by 45 degrees.
- Every parameter in MFRCS.ini has a Russian comment.

# MFR Construction Set 0.4.2 (20.10.2026)

## New
- Deleting a record: "mark as deleted" or "cut from plugin" (for a topic, together with its lines).
- File: Compare Plugins and Clean Plugin (removing CS junk).
- Model preview on hover (View, off by default).

# MFR Construction Set 0.4.1 (20.10.2026)

## Changes
- Tables: one scrollbar, fixed header, the mouse wheel works only in the panel under the cursor.

# MFR Construction Set 0.4.0 (20.10.2026)

## New
- Object Window, Cell View and Render Window are separate windows inside the main one, as in TES CS. Title "MFR Construction Set - [plugin] *", a four-panel status bar.
- Dialogue window as in TES CS: Topic, Voice, Greeting, Persuasion, Journal tabs, line list, Speaker Condition, Result, Shared By, HyperLinks, Error Check buttons.

# MFR Construction Set 0.3.0 (20.10.2026)

## New
- Record windows in the TES CS layout, scaled together with the window.
- File selection for the Meshes and Icons fields, icon preview (from Data Files and from BSA).

# MFR Construction Set 0.2.1 (20.10.2026)

## New
- Interface language switch English / Russian.

# MFR Construction Set 0.2.0 (20.10.2026)

## New
- Main window and menu as in TES CS: button bar, status bar, Object Window with object type tabs, Cell View.
- Record windows, lists and sorting as in TES CS.

# MFR Construction Set 0.1.0 (20.10.2026)

## New
- Loading plugins together with masters in load order, record lists with search and filter, record field editing.
- Only changed records are saved, untouched ones stay byte for byte. A backup is made before writing.
