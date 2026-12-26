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
