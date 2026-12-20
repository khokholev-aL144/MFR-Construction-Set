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
