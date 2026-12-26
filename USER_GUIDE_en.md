# Getting started

## Loading and saving

Open File → Data Files. File → Open file opens a single ESP or ESM directly; an ESM is loaded as a source, never as the active file. Filter by filename; double left-click ticks a file and double right-click toggles the active plugin. Change load order with Alt+Up/Down or restore date order. ESM masters are sources; edits go to an ESP. Ctrl+S saves the active plugin, Save As creates a separate file, Save as ZIP with Resources builds an archive to move or publish (the plugin with your current edits and all files its records refer to, such as models, textures, icons, book pictures and sounds, in their Data Files folders; files of the game itself are not added and files not found are listed), and MFRCS_backup beside the editor (or beside the plugin when the editor folder is read-only) holds previous versions; without a backup the file is not saved. If the active ESP changed on disk after loading, use Save As to preserve your edits in a separate file. A save failure keeps your edits open.

In File → Data Files, select a plugin or master file and click Edit author and description. Click Save metadata to update those header fields and keep the file date. If the editor cannot encode your text, choose a compatible plugin encoding in Preferences and reopen the file. Auto uses Windows-1251 when its sample contains only ASCII.

## Windows and preferences

Use File → Preferences to set language, scale, plugin encoding, whether new forms open in the center or in a cascade, window placement, and the paths to Morrowind, OpenMW and NifSkope. Data directories in the same window adds extra data folders (see FAQ). Adjust Zoom with − and + in steps of 0.05, or click 1.00 to reset it. Under Render Window: snapping, − and + adjust the grid step by 1 unit and the angle step by 0.5°. The 128 and 45 buttons restore the defaults. Separate windows can move to another monitor. Use View to show or hide Object Window, Render Window, Cell View Window and Object Palette. The same menu controls hover preview and layout memory. Reset Window Layout restores the initial arrangement. Pin keeps a form above the working panels. Object Palette, Dialogue and Landscape Edit Settings all have Pin. In an embedded Dialogue window, Maximize appears after you expand the form.

# Objects and searching

On the Static tab, choose a Static set. Building sets have a second list with All, Exteriors and Interiors. Furniture, plants and rocks have no such list because they are not split by area. The text filter works within that set. Sets are built from the IDs and model names in the loaded files, so they cover Tamriel Data, OAAB and other masters of any version. Each set and area shows its number of statics, and empty sets are hidden. For Tamriel Data records the area comes from the ID (_x_ for exteriors, _i_ for interiors).

Use Revert to master from an overridden record’s context menu. Ctrl+Z restores the override. Individual INFO rows have their own revert command. A reverted topic keeps the active plugin’s responses attached to the master topic. In Dialogue, master topics present in the active ESP are highlighted in green. A topic stays green when its header matches the master and its responses remain in the ESP.

## Object Window and Cell View

Choose a record tab, then filter by ID, name or other enabled columns. Preferences controls case sensitivity and regular expressions. Shift+click selects a range; Ctrl+click toggles individual rows; Ctrl+A selects visible rows. The button beside the filter selects results. Show Modified Only limits the list to the active plugin. Blue indicates a new record; green indicates a change to a master record. When you delete an object, a checkbox in the confirmation window also removes its placed copies in cells and its entries in leveled lists and inventories, so nothing points to a missing object; Ctrl+Z restores everything in one step.

In Cell View, type the start of a cell name to jump to it, including Cyrillic names. Double-click a cell to open it in Render Window. Right-click a cell to copy its name or all of its contents: after Copy cell contents, Ctrl+V in Render Window pastes the objects under the cursor, and Ctrl+Shift+V with nothing selected keeps their original coordinates. To move a placed instance while retaining its reference number, enable cross-cell moves in Preferences and use Move to Cell in its context menu.

Turn on View → Object Window: tiles to browse model previews with their IDs. When a model shows no geometry, the editor uses its x-version, as the game does for animated creatures. If that is empty too, the tile shows an icon instead: a flame, a magic effect, smoke, a lamp for lights without a model, or a cube with a question mark. The Object Window, Render Window and Cell View move only when dragged by the title bar, so clicks on tab buttons and lists do not shift them. Double-click a tile to open its regular object form. When you scroll, the editor renders visible tiles first. Hover previews are available in table view. Open View → Object Palette to collect records across tabs. Drop records onto the palette or choose Add to object palette from the context menu. Drag them from the palette into Render Window. Use Palette sets, enter a name, and click Save set to keep a collection across sessions. Select its name to restore it. To delete a saved set, right-click its name, choose Delete set… and confirm. Records already in the palette remain available. Records unavailable in the current plugins remain in the saved set. Palette entries show their type and icon, and the palette follows the Object Window mode. On the Static tab, Tile size shares the row with the model set filters. Use Tile size to set both grids to 1×, 1.5×, 2×, or 3×. Hover a tile to see record properties, including armor and weapon stats. Creature tiles start facing the viewer. Q and E rotate the model. Click in the Object Window list or grid and type the beginning of an ID to jump to a record.

In Interior Cell and Exterior Cell, Show modified only limits the left list to cells in the active plugin. Double-click an ID on the right to load the cell, select that specific reference and center the camera on it. The Render Window displays the selected object's type next to its ID. The Delete button in Interior Cell and "Delete cell" in the Cell View right-click menu delete a whole cell (with its path grid), but only a cell added by the active plugin: master cells cannot be deleted. Doors leading to it are not changed (the editor reports how many there are); Ctrl+Z restores. Box selection in the Render Window also takes objects without a model (creature lists, sounds), so Cut removes them with the rest.

Model sets are available for containers, lights, doors, activators, armor, clothing, weapons, books, and miscellaneous items. Every set list shows the number of matching records next to each entry, and empty entries are hidden. On the Misc Item tab, Tableware also recognises glued Tamriel Data and OAAB names (T_He_ClayVase, AB_Misc_WoodBowl). On the Creature tab, sets split creatures into animals, fish and water creatures, spiders, insects, kwama and scribs, Dwemer constructs, goblins and trolls, Sixth House creatures, other monsters, plus daedra, undead and humanoids. Service creatures (craft_, effect_, targets, dummies and the like) appear only under All models. On the Body Part tab, choose a type (skin, clothing, armor) and a body part. On the Leveled Item tab, Contents shows only lists that hold nothing but the chosen kind, nested lists included: weapons by type, armor by part and weight class (light, medium, heavy), clothing by type, jewelry (rings, amulets), potions, ingredients, books, scrolls, misc items, tools, apparatus and lights. A list with 9 long blades and 1 short blade does not appear under Long blade. The armor weight class uses the item weight and the game settings iHelmWeight… and fLightMaxMod / fMedMaxMod. Crafting stations lists the aL Craft activators and fixed bellows. The light filter uses the record's off-by-default flag. The grid button on the right of the toolbar toggles tiles. The icon preview shows transparency, bounds, and image dimensions, with 1×, 2× and fit modes.

In the Object Window, combine the clothing quality and type filters, including rings, amulets, shirts and pants. The spell and enchantment filters use the type stored in the record. Potion quality uses the ID suffix or model and icon names, with unrecognized items listed under Other. NPC tiles show the head and hair when the models are available.

Right-click a record in Object Window and choose Copy object record to put the full base record on the system clipboard. In another MFRCS window choose Edit → Paste object record: the record goes to the active plugin and is selected on its tab. Resource paths are kept, and an existing ID is never overwritten. Edit → Duplicate (Ctrl+D) copies the selected record into the active plugin under a new ID ending in _copy.

## Find, replace and usage

Ctrl+F searches placed instances; F3 and F2 go to the next and previous matches. Edit → Text Finder searches text, including regular expressions; click a result to open its record, script or reply. Edit → Mesh Finder accepts the cell name from BetaComment.txt (type it or pick it from a filterable list of all cells), an object ID or NIF path and X, Y, Z coordinates. It selects the nearest matching instance and shows its distance from the entered point. Use Search & Replace (Ctrl+H) to swap IDs in placed references; when an object is selected in the Render Window, its ID fills Search for and the next ID of the same type fills Replace with. It also covers leveled lists, containers and inventories. Review results before applying. If nothing can be replaced, the window says why. It remembers its checkboxes and the last IDs until the editor closes, and confirmation is disabled when the requested selection or current cell is unavailable. Use Info in the context menu shows uses of the selected record.

## Changing an ID

Change the ID in the record form and press Save. Answer No to "Create New Object?": the editor finds every place that holds the old ID and lists them (record type, its ID and what changes in it). Change ID applies the replacement, Ctrl+Z undoes all of it. Yes creates a copy with the new ID; the old object and its references stay as they were.

Cells, inventories, leveled lists, AI packages, replies with their conditions and results, scripts and other records are changed. Scripts are recompiled automatically; a script that does not compile keeps the old ID and is named in a report. Masters are not changed: with "Also change records of masters" the active plugin gets copies of the records needed, without it only plugin records change. Files loaded after the active one are not changed, the window shows their count. Plugins that are not loaded and lua mods are not checked. A global variable is renamed the same way in its own window.

## Models and forms

Hover over a model record for a preview. Use the model field to browse or open the model in NifSkope; set its executable in Preferences. The icon path menu can choose a file, preview it, or open it in the image editor configured in Preferences. Icons from BSA archives open as temporary copies. Add Animation File in an NPC form lets you assign an animation. Drag records from Object Window into supported fields or into Render Window. In an NPC or creature form, AI Data → Services accepts more than four travel destinations: Travel Services shows four routes per page, and you pick the cell for a new route from the dropdown in the next empty row.

# Rendering and world editing

## Camera and selection

World → Go To Cell opens a cell by name or by grid (x,y). T gives a north-up top view, C switches to isometric, B shows exterior borders following the terrain, and F drops selected objects onto the surface. Shift turns the camera in place unless orbit is enabled in Preferences. Drag from empty space to box-select; hold Ctrl to add to a selection. Use the Edit menu or Ctrl+C/X/V for placed instances. Select a destination instance before pressing Ctrl+Shift+V to paste onto its position. A single copy also takes the destination’s rotation and scale. Dragging or rotating a placed editor marker commits the change on mouse release. Ctrl+Z undoes one action per press. Undoing an added object before the plugin is saved frees its number: MAX_REF returns to the previous value, never below the numbers already written to the file. For groups, the last selected source is the anchor and the group keeps its offsets. With no destination selected, Ctrl+Shift+V uses the copied transforms. Drag an object while holding Alt to snap it to a surface. Preferences controls whether the model tilts and which side should meet the surface.

Right-drag a group to rotate it around a shared center. Preferences → Group rotation restores rotation around individual centers. Movement sensitivity adjusts camera and object controls, the landscape brush, and clipping distance. FOG works outside. Press H in Render Window for Landscape Editing. Use Pin in Landscape Editing and Dialogue to keep either above the other editor windows.

## Fly Mode

Load a cell, hover over the Render Window and press F9, or choose View → Fly Mode. Change the shortcut in Preferences. Move the mouse to look around, use WASD to fly, E to rise and Q to descend. Shift speeds up movement. In exteriors, the editor loads the surroundings as you cross cell boundaries.

Left-click to select the object under the crosshair. Ctrl+left-click adds or removes it from the selection. Middle-click moves the camera toward the nearest visible surface with a small offset. Hold the right mouse button to carry an object in front of the camera and release to apply. After leaving Fly, Ctrl+Z undoes the move.

Esc or the Fly shortcut releases the cursor. Losing window focus also exits Fly. If you are carrying an object, exiting cancels that move. The camera can pass through geometry.

## Q menu, layers and preview

In outline selection mode, the selected object’s colored guides are labeled X, Y and Z. For a group selection, one object carries the labels. The third section of the status bar counts objects, model triangles, lights, NPCs and creatures in the loaded cell, plus selection totals. Exterior totals cover the current cell. Hover over this section to see the selected record ID. Select in Cell View at the end of the Q menu opens the selected object's cell in Cell View, selects its row and scrolls the list to it; the camera does not move.

View → Preview Window opens a separate creature preview inside the editor. Select a creature first, drag a Creature record from Object Window into the preview, or use Open in Preview Window from its context menu. Pick a group such as Idle or Hit when it is available in the model. Use Play, Pause, Rewind, Loop or the time slider to inspect the animation. Drag the model or use the arrow keys over the preview to rotate it, and use the wheel to zoom. Preview Window has Pin.

Focus Render Window, select an object and press Q. The menu can align objects, set snap axes, change rotation or scale, hide the selection, land or water, assign layers, save a QuickStart view or set a game test position. View → Layers Window manages up to 32 layers. Pin keeps the panel above other working windows; Ctrl+number toggles visibility and Shift+number toggles highlighting.

View also controls fog, smoke, bright lighting (A), light radius (L), markers (M), wireframe (W), and collision (F4). Press F8 or Print Screen to step the preview animation; a selected creature plays a sound if one is available. Use F8 if Windows intercepts Print Screen.

## NPC ownership

Right-click an NPC in Cell View and choose Ownership, or select the NPC in Render Window and choose Ownership from the Q menu. The table shows personally owned references in the NPC's cell. Double-click a row to move the camera. Items, containers, activators and the NPC use distinct overlay colors. Assign owner to selection applies to references selected in the cell. Clear owner applies to the selected row. Closing the window removes the overlay. The Ownership window has Pin.

## QuickStart and in-game testing

Choose Save State to QuickStart in the Q menu to return to the current cell and view when the editor restarts. To test in-game, set a camera or reference position from the same menu, then start the intended engine from the toolbar. Set the paths to Morrowind.exe and openmw.exe in Preferences.

## Landscape, regions and paths

Press H or choose World → Landscape Editing, then choose a height, texture or vertex-color brush and set radius and falloff. Ctrl+Z/Y undo or redo strokes. Each plugin numbers its landscape textures separately, so, like TES CS, the editor copies landscape texture records (LTEX) from other files into the active plugin when it saves the landscape. World → Regions edits regions; Region Painter assigns regions on the grid. World → Edit Cell Path Grid edits points and links in the current cell. Right-click or double-click a surface to add a point. Use Find Isolated Point, Find Below Water and Find Below Terrain to cycle through points in the current cell. Find Below Terrain locates points listed under Points to raise in exterior cells. Save the active plugin to keep edits.

# Dialogue and scripts

## Replies and hyperlinks

Open Character → Dialogue. Separate dialogue windows can show different topics and filters. Type the start of a topic to select it, including leading punctuation. Show modified only limits the topic and reply lists to the active plugin. Search topics or replies and use the reply context menu to create a new reply with the same conditions. F2 renames a topic. The sound button shows the path of the reply's sound file; a red path means the file is not in Data Files or archives. For Russian hyperlinks, choose reply, topic or whole plugin, then review the report or export it to TXT. In an ESM links always use @...#. In an ESP they use @...# too, and {...} is kept only when the plugin replies already use it more often. Existing links are left as they are. Preferences can enforce the 512-character editor limit. File → Compare Dialogue Conditions and World Testing → Dialogue Conflicts help compare and check dialogue. Link updates skip the lowercase Russian pronoun «вас» when matching the tower topic «Вас». Existing links are preserved. In response conditions the functions are sorted alphabetically. Local and Not Local offer script variables, Journal offers only journal topics, Item only items that can be picked up, and Not ID only NPCs.

To change a speaker condition of many responses at once, select them with Ctrl, Shift or Ctrl+A and choose Replace ID in the context menu. The window changes the ID, race, class, faction, cell or player faction in the selected responses, the whole topic or all topics; responses of masters are copied to the active plugin. When you delete a topic, Cut out of plugin removes its responses too, while Mark as deleted keeps them in the file.

## Scripts and game data

Gameplay → Edit Scripts opens the MWScript editor. Show modified only below the filter lists only the scripts the active plugin adds or changes. Compile checks for errors and Save writes the script to the active plugin. Start Scripts accepts IDs of existing scripts; double-click a start script to open it in Script Edit. Character → Class has a Playable only filter. Gameplay also opens Globals, Settings, Sounds, Sound Gen and Magic Effects. File → Import Data / Export Data exchanges TES CS tables; review the import result before writing.

# Plugin tools

## Compare, clean and combine

Tools for files and resources are grouped in the File → Functions submenu. File → Compare Plugins shows differences. Clean Plugin operates on records in the active ESP; it does not remove resource files. File → Functions → Merge Plugins creates a new ESP or ESM from the selected inputs. It defaults to MERGED.esp. Choose ESM under Plugin type to produce a master. Put masters before their dependents. By default the earliest plugin keeps its FRMR range and the latest wins when records of the same type share an ID. Choose a Reference Indices priority to preserve the selected base plugin numbers and favor its edits to shared references. Allocation respects MWSE_MAX_REF_INDEX and deleted reference numbers. Duplicate IDs independently selects the preferred record source. Dialogue chains use their existing merge rules. The final MWSE_MAX_REF_INDEX covers the highest reserve and newly allocated numbers. ESP / ESM ↔ JSON converts ESP/ESM to JSON and back. A failed conversion or merge preserves the existing output file. ESP / ESM Converter changes the file type; check master dependencies afterward.

## Reference indices

Update Ref Indices compares an old and a new version of the same plugin. Review the proposed mappings, resolve ambiguities in the form and apply the result. Object Numbers for Merged MTB is a different tool: it translates references between the separate original masters and the merged master.

## Find Unused Records

File → Functions → Find Unused Records checks the records that the active plugin adds: objects, items, actors, leveled lists, spells, enchantments and scripts. A record is unused when no cell has a copy of it and no record, script, response or response condition in any loaded file mentions it. A record mentioned only by other unused records is listed too, and the last column shows which ones. The Also check lua mods checkbox also searches the MWSE and scripts folders of every data folder (MWSE and OpenMW). Save TXT List writes MFRCS_unused_records.txt next to the editor. Double-click opens a record. Remove records one by one or as a selection (right-click → Remove record, Delete, Remove Selected), or all at once with Remove Unused…. Records are removed in memory as one step: check the result and save the plugin; Ctrl+Z restores. Scripts can build IDs at runtime, so review the list before removing.

## Deleted Master Objects

The toolbar button (a grey dashed box with an arrow) and View → Show deleted master objects show the master objects that the active plugin deletes: in the Render Window as grey translucent ghosts where they stood in the master, and in Cell View as struck-through rows. A ghost can be selected but not moved or edited. To bring an object back, select its ghost in the Render Window and choose Restore deleted object in the Q menu (right-click in the Render Window rotates the camera), or in Cell View right-click a struck-through row → Restore. The deletion is removed from the active plugin; if the plugin also changed the object, those changes stay. Ctrl+Z deletes the object again.

File → Functions → Deleted Master Objects (available with an active plugin) lists all such objects when you click Scan: cell, ID, master, number and note. Right-click a cell in Cell View → Deleted objects of this cell… opens the same report for that cell only, and Whole plugin removes the filter. Double-click or right-click → Show in Render Window goes to the object. Restore one row, a selection (Restore Selected) or everything (Restore All…), as one undo step. Save TXT List writes MFRCS_deleted_master_objects.txt next to the editor. When a master was re-saved in TES CS without the reference index fix, a deletion can point to a number the master doesn't have, or to an object with another ID: such rows are marked in the Note column, so check them before restoring.

## Transfer between plugins

Select placed objects in Render Window (up to 1024 at a time) and choose Edit → Copy for another plugin. The new records of the source plugin that the objects depend on are copied with them, by chain: scripts (and IDs named in their text), enchantments, inventory items, spells, leveled lists, sounds, globals, owners and keys. Master records are not copied. In the other editor, open the destination cell and choose Edit → Paste from another plugin. Choose a mode at the top of the window. Only what already exists pastes only the objects whose records are all in the active plugin's masters or in the plugin itself; the others are skipped and the log says why. Copy new records too adds the missing base records and their new dependencies to the active plugin; records with the same ID are never overwritten, the window lists the new records, and if a new record needs something the loaded files lack, the window says so before pasting. Resolve other issues by supplying a replacement or skipping the affected reference. Resources must be available in Data Files or BSA. Approved masters are appended to the existing master list, preserving its indices. For an exterior cell, keep original coordinates or align the group to its target cell. Transfer allocates fresh FRMRs and can be reverted, with the added records, by one Undo.

## Interior generator

File → Functions → Interior Generator (beta) builds a room or a dungeon (rooms, corridors, junctions, dead ends) from the modular pieces of the chosen style in the open interior cell. 19 styles are built in: Imperial towns (plaster), stone, Imperial fort, Daedric ruins, Telvanni, Hlaalu, large Hlaalu and Nordic barrow and Redoran (on a grid), plus Dwemer ruins, Velothi towers, Vivec, Ancestral tomb, five caves and the Dunmer stronghold (joined at openings). The list (alphabetical) shows only styles whose pieces are in the loaded files, with the piece count in brackets. The window opens with the first style of the list. On first selection a style is learned from the game's interiors (models, joints, joint checks, furnishing): this takes a few seconds and a progress bar is shown; after that switching to it is instant until the loaded files change. Every style can build a Room: in off-grid styles it is one hall of the style (caves: an entrance, passages and a hall; Dwemer, stronghold and Vivec: a hall of tiles at the chosen size). Caves have one exit with a door in it (set its destination by hand); passages lead down, as in the game's caves. Town styles get no model-less lights, fire only together with its hearth, and windows never face corridors. The editor measures the openings of every piece from its NIF, so the seams match and stairs, level changes and windows never end up in passages. Off-grid pieces (Dwemer, caves) are joined only the way they are joined in the game's cells, without overlaps, and leftover openings are closed with plugs or end pieces; for them you set a piece count, branching and dead ends instead of a grid. Furnishing (lights, furniture and clutter, containers, items, creatures) comes from the real interiors of the loaded .esm files: a cell gets what stood in the same piece in the game, together with what it stands on, without scripted objects, gold or keys. After layout the furnishing is checked against the geometry: anything floating is removed, large items are lowered to the floor, and rugs do not lie on each other. The Theme field (caves and the stronghold) picks which interiors the furnishing comes from: Sixth House lair, egg mine, bandits, mages, grotto, ebony, glass and diamond mines, neutral NPC dwelling; the number in brackets is how many furnishing snapshots the theme has. Cave themes use exact lists of locations (the theme_cells lines of the style file); if the files have none of them, cell contents are used. In caves a campfire is placed only where there is free space and never in a passage, decking is placed whole or not at all, mushrooms do not grow inside each other, items do not hang over edges, and dead ends and large halls left empty get items of the theme along the walls. Styles with themes have no "any" theme: the furnishing always comes from one theme. A grotto is flooded as in the game: on creation the cell is filled with water above the vaults (the Flood the cell checkbox), and seaweed, shells and bubbles come from the game's grottoes. Hlaalu has the Townsfolk house theme with two layouts. House: rooms stand next to each other, the front door opens into the first one, floors are joined by a stair, and furnishing is made of places taken from the game's houses (a bed, a table with chairs, a shelf with dishes, a corner with chests); you set the number and size of rooms, floors, density and the variant. Dungeon: rooms with corridors, junctions and dead ends, furnished with the same things. One wall of one piece holds at most one tapestry, and beams never cover it. The Shop theme works the same way, and the Goods list picks the trade: smith, pawnbroker, general goods, clothier, alchemist, books, enchanter. The room at the entrance is the sales room: a counter with room for the merchant behind it and shelves of goods, taken from the game's shops; the owner's bed, table and belongings are in the other rooms. The Items checkbox is on for a shop from the start, because the shelves are empty without it. Set the merchant and the owner of the items yourself. The Manor theme has two floors: a spacious parlor with laid tables at the entrance and bedrooms in the other rooms. The Tavern theme has a large hall with a counter, stools and tables, and guest beds, shelves and supplies in the other rooms; Items are on from the start, so that there are drinks on the counter. For these themes Hall side sets the size of the first room. The Farm theme is one room by default: a bed, a plain table, and barrels, sacks and baskets of supplies. The Guard tower theme is a tower of three floors with one room each: a bunk, a table, shelves and weapon racks; Items is on from the start. Redoran has seven themes. In House mode, Hut, Guard tower (two floors) and Tavern place a ready shell from the game and furnish it anew each time. House under Skar, Shop (with the same Goods list), Manor (with a large hall) and Guard quarters (a passage with bedrooms on both sides) build rooms of large pieces with partitions. Imperial towns have five themes: Cottage and Guard tower (a ready shell from the game), Two-storey house, Shop (with the same Goods list) and Tavern. The Imperial fort has four: Garrison, Prison (a guard room and a corridor of cells), Mission and office, and Chapel (a hall with an altar and benches). In Dungeon mode each of these themes gives rooms and corridors with its own furniture. With creatures on, the Ancestral tomb style has a Creatures field: As in the game (as in the furnishing snapshots), any undead (in_tomb_…_all lists, or lists without an ending if there are none), undead of a Hlaalu, Redoran or Telvanni tomb, vampires (with a second Clan field) and daedra (without clannfears); the number in brackets is how many such lists the loaded files have. Tomb pieces and furnishing are learned only from interiors whose name contains Ancestral Tomb: galleries with altars and urns on them, tiled halls, corridors. The middle of a tiled hall stays free for walking: middle tiles get only bones, webs, creatures and sounds, sometimes an ash pit in the middle; altars and the rest go along the edges. Braziers and skull spears are rare and stand by the walls, sconces hang on door jambs, free altars and ash heaps get 1–3 items (a body only on an empty altar), there is at least one loot chest per 12 pieces and at least one creature per 7 pieces; creatures are never placed inside altars, pits or other furnishing, chests are moved away from walls, and bones are sunk slightly into the floor. Settings: size, number of rooms (with several levels, one value per level), room size, twistiness, share of dead ends, loops, doors to rooms, number of levels (1–10), furnishing density and the variant number; every number has − and + buttons. Another variant gives a new one, and the same number always gives the same layout. The two doors of a room always lead to different corridors. Levels lie one under another with enough height between them: in grid styles they are joined by a stair flight beyond the edge of the level (stairs down, a turn and a corridor back), in off-grid styles by the style's stairs and ramps; without stairs, by a pair of load doors that already have their destinations; styles without stairs and doors have one level. The scheme on the right shows rooms, corridors, red doors, the green exit and the yellow passage to the stair to the next level; with several levels, buttons 1…N above it show each one. If not all rooms fit, the line under the scheme says how many did. Create in Cell and Close are at the bottom of the window. Create in Cell places everything into the active plugin under the camera or at the cell origin; Ctrl+Z removes it all in one step. The exit door is an ordinary door: set its destination yourself. Styles can be changed and added: Save styles to a file for editing writes MFRCS_interiors.ini next to the editor (the format is described inside, including themes and the lists of statics used as furnishing); after editing press Reload styles. A file saved by another version of the editor is ignored (the window says so): save the styles again. Pieces must sit on a grid with their centre in the middle of the cell (or use mode = free to join them at openings), including pieces from other plugins.

# Resources

## Reload resources in memory

Use the blue circular-arrows button at the right of the toolbar after adding or replacing a NIF, texture or icon. It rereads configured data folders and archives and refreshes the scene and previews without restarting the editor.

## Organize Resources

Load an active ESP, open File → Functions → Organize Resources and scan. Choose standard folders, MFR, or a custom folder up to four characters long. Review the proposed paths and rename the ones that exceed the limit on the Needs attention tab: only these block Apply, and the reason is shown next to the button. Name collisions is for reference: a copy gets a number, or is not made if an identical file already exists. Notes lists missing and unreadable files, which stay as they are. If a texture is found in a nearby folder of the mod, its path is fixed in the copied mesh. Apply creates copies and updates references; Ctrl+S saves the ESP. Then click Old Files: the editor finds the former locations of the organized files and moves them to the MFRCS_removed_resources_… folder beside the EXE. A file stays where it is if another plugin, mesh, script or settings file in Data Files needs it; the window shows which one. Recognized plant statics go in f, harvestable plants (containers) in o. Lights and unlit light models go in l. Rugs, tapestries, banners and signs go in u. Water, blood and lava textures (and the textures of their models) go in q, magic effect textures in e. Save Plan as TXT writes the proposed changes (what moves where, what needs attention, name collisions) to a text file without changing anything.

## Find Unused Resources

Open File → Functions → Find Unused Resources and select Scan Data Files. No active ESP is required. It checks BookArt, Icons, Meshes, Textures and Sound against plugins, models, archives and scripts. On large installations this can take several minutes and temporarily increase CPU usage. When extra data folders are configured, choose the scope first: all folders or the main Data Files only. References are read from the chosen folders; only files in the main Data Files are moved.

Candidates have no known references. Manual Review is left alone by removal. Scan Issues explains incomplete reads. Save TXT List writes beside MFRCS.exe. Remove Unused asks for confirmation, rescans, then moves candidates to MFRCS_removed_resources_… beside the executable. Restore files to their matching folders in Data Files if needed. Scripts can construct paths at runtime, so review the list before moving files.

## Find duplicate resources

Open File → Functions → Find Duplicate Resources and start the scan. No active plugin is required. It checks loose files in BookArt, Icons, Meshes, Textures and Sound, including subfolders. Each group contains byte-identical files, even when their names or extensions differ. The window lists every path. Choose Save to TXT to write that same report to MFRCS_duplicate_resources.txt next to the editor. The scan leaves resources in place. Scan issues are listed at the end of the report.

## Missing textures and resource usage

Use File → Functions → Find Meshes with Missing Textures to check NIF paths against files in data folders and BSA archives. Use Find Resource Usage to look up a model, icon, texture, book image or sound by path or filename. Input is highlighted in red and the scan is disabled when the selected resource does not exist. The missing-textures scan ignores case and checks both .tga and .dds versions of a path. The results include plugins and records, meshes that reference a texture, and supported references to sound IDs. Save to TXT writes the report beside MFRCS. Both tools work without an active plugin. In an object form, the model or icon button menu (and the NPC animation menu) has Show in folder: Explorer opens the folder of the assigned file and selects it; if the file is in a BSA, the archive is selected. If the editor runs through Mod Organizer 2, Reload resources in memory also looks directly in the profile's enabled mod folders, so it sees files added to a mod after launch. Runtime-generated paths are outside the scan. MFRCS_nif.log contains preview diagnostics, including unreadable meshes and skipped blocks. A skipped block can affect parts of a preview.

## NIF texture paths

Open File → Functions → Fix NIF Texture Paths and scan meshes. The tool checks loose .nif files in Data Files/Meshes. You can save the list to TXT before applying changes. Prefix all paths adds Textures/ wherever it is missing. Prefix subfolders only adds it to paths that contain a subfolder. Both update .tga to .dds in external texture references. This operation only edits the references. The result shows how many files changed, any issues, and the location of the original meshes backup.

## Windows thumbnail cache

Confirmed Thumbs.db files have their own tab in Find Unused Resources. Choose Delete Thumbs.db and confirm to delete them permanently. Regular cleanup still backs up resource candidates.

# Compatibility

## Compatibility with TES CS

MFRCS and the original TES Construction Set use the same standard Morrowind ESP/ESM format. You can start in either editor and continue in the other without converting the file. Save and close the plugin in the first editor, then open the same ESP as active with the same masters in the second. Avoid saving the same ESP from both editors at once. Test engine-specific features, such as OpenMW Lua and MWSE, in their respective engines.

## Original TES CS bugs that MFRCS avoids

• A normal save preserves existing cell reference numbers (FRMR). New numbers are allocated above the reserved maximum. This matters to existing saves and dependent plugins.

• Opening a record and confirming without changes does not create an edit. A normal save preserves untouched records byte for byte, including the six editor marker definitions, and avoids adding stray game settings (GMST).

• In World → World Testing, choose All loaded files or Active file only. The latter is disabled when no plugin is active. Checks still use loaded dependencies to resolve records, teleport links and terrain boundaries. Reports include the selected scope.

• World → World Testing checks models, exterior doors without teleports, interiors without a teleport link or NorthMarker, and mismatched terrain seams. The cell tests load each selected type of cell in Render Window and turn the camera. Double-click a linked result to show its object or cell in Render Window. A model without placed instances opens its record properties. The progress count is to the right of the bar. Use Save report below the results to export the current findings and scope as UTF-8 TXT.

• Test / Fix All PathGrids shows the proposed changes. Apply listed path grid repairs writes them to the active plugin. Ctrl+Z undoes the batch. Coincident points and malformed connectivity are reported for manual review.

• In the placed-reference search, F2 moves to the previous result without opening the reference properties.

• Saving a script rejects an overlong ID and shows an error instead of writing an empty script.

## Differences from TES CS

MFRCS edits Morrowind plugins, but does not reproduce every TES CS tool. Grey menu items are unavailable. Use the renderer to inspect objects, materials and lighting, and test appearance and scripts in the target engine. Help → About → Version history lists release changes.

# FAQ

## How do I add more Data Files directories?

Open Preferences → Data directories. Add folders or import the selected openmw.cfg. The importer reads data, an existing data-local and fallback-archive from the selected file. Later folders win when paths match. Loose files take precedence over BSA assets. Use Data Files to set plugin load order and hover over a plugin to see its path. Ctrl+S saves a loaded ESP in place. You can set a separate folder for new ESPs. Connect that folder if you want its new plugins to appear in Data Files. Resource cleanup uses the primary Data Files directory beside the editor.

## How do the dialogue checks and comparison differ?

Open World → World Testing → Dialogue Conflicts to find matching topic and object IDs. Check All reports problems with records, placements and assets, including owners set on NPCs, creatures and statics. For a missing sound, it shows the SOUN ID, stored path and any available MP3 fallback. In File → Compare Dialogue Conditions, choose an ESP or ESM. The editor looks for its INFO IDs in the same topics in the loaded data and shows both values for each changed condition. Double-click to open the corresponding loaded response. All three tools export TXT reports. Escape closes the check windows. Double-click a SOUN finding to select its record in Sounds.

## Can I open the same ESP in TES CS?

Yes. Save the plugin in one editor, then open it in the other with the same masters. A normal MFRCS save preserves existing placed reference numbers (FRMR) and keeps untouched records byte for byte. See Compatibility for limits and differences in how the editors save.

## How do I find the exact instance from BetaComment.txt?

Open Edit → Mesh Finder. Enter the cell from the report, an object ID or NIF path, and the X, Y, Z coordinates. For an exterior, you can enter the name and grid, such as Maar Gan (-3,12). The editor selects the nearest matching instance and shows its distance from the entered point. Ctrl+F finds placed instances by ID. Text Finder searches record, script and dialogue text.

You don't have to retype reports. Load BetaComment.txt and openmw.log reads BetaComment.txt next to the editor and in the game folder, and openmw.log from Documents\My Games\OpenMW (where OpenMW writes the BetaComment command). Open report file… takes any such file. The reports appear as a list; clicking a row fills the fields and searches, and ◀ Previous report / Next report ▶ go through them one by one, with viewed ones checked. The report's note is shown under the result. If the report's cell doesn't exist or the object isn't in it, the editor looks for it by coordinates in the neighbouring exterior cells and in all interiors (within 256 units) and says so.

## How do I paste a copy directly onto another instance?

Copy the source object, select the destination instance in Render Window and press Ctrl+Shift+V. A single copy takes the destination’s position, rotation and scale and keeps the copied object ID. Groups and pasting without a destination are described under Rendering and world editing → Camera and selection.

## How do I preview an instance rotation?

Double-click the placed instance in Render Window. When several objects are selected, the selection is kept, and Apply to Selection sets the owner for all of them that can be owned. Type new angles in Reference Data or use its spinner arrows. The render updates before saving, including for placed editor markers. Save in that block commits the reference change. Revert restores the saved values. When a door gets a teleport to another cell, the exit marker is placed next to the door leading back, or, if there is none, at the object nearest the middle of that cell.

## How do I check an individual plugin and save a report?

In World → World Testing, open a check, choose All loaded files or Active file only, and click Start. Active file only requires an active ESP; loaded dependencies still help resolve references and check boundaries. Save report writes the current findings and scope to a TXT file beside the editor. Double-click a linked result to show its object or cell.

## Why does a single path network have points marked for removal?

The network count describes connectivity. A connected point can still be below water. Test / Fix All PathGrids shows each reason separately. In the Path Grid form, use the three search buttons to focus matching points in the current cell. Find Below Terrain locates points listed under Points to raise in exterior cells. Click again to cycle to the next point. Right-click or double-click a surface to add a point, and Ctrl+click a second point to connect or disconnect the pair.

## How do I enlarge the interface and change snap steps?

In Preferences, − and + change Zoom by 0.05, and 1.00 resets it. The contents scale within the existing work windows. Snap steps are under Render Window: snapping; see Getting started → Windows and preferences.

## How do I filter playable classes and add a start script?

In Class, enable Playable only. Start Scripts accepts IDs of existing loaded scripts. An unknown ID appears in red.

## What else does MFRCS offer?

Objects and searching covers filters, model tiles, the palette, change highlighting, copying records between editors, Use Info, and search and replace. Rendering and world editing covers Fly Mode, layers, the Q menu, NPC ownership, landscape and path editing, QuickStart, and launching the game. Dialogue and scripts covers separate dialogue windows, reply search and hyperlink validation. Plugin tools covers cleanup, merging, transfers between plugins, ESP/ESM ↔ JSON, format conversion and FRMR tools. Resources covers duplicate files, missing textures, resource usage and organization. Compatibility compares MFRCS with TES CS.

## Where can I see what changed between releases?

Open Help → About and choose Version history for the release notes. The guide tabs describe current commands and workflows.
