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
