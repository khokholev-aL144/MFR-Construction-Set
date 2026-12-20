# MFR Construction Set 2.7.0 (13.11.2026)

## New
- File > Update Ref Indices: carries object numbers (ref indices) over from the old version of a plugin to the new one, so saves from the old version do not break when the new version was saved in the old CS and the numbers changed. Objects are matched by cell, ID and place (including ones moved up to 256 units). Matching objects get their old numbers, new content gets numbers above all old ones. The window shows how many numbers change, how many objects are new and how many are gone. Different plugins are reported as an error. Only the numbers change, the rest of the file stays byte for byte, and a .bak copy is kept.
