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
