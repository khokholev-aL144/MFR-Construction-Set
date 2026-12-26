# MFR Construction Set 3.9.8 (25.12.2026)

Render window, Test Models and Organize Resources.
- Model parts that always face the viewer in the game (the glow of lamps and crystals, portal mist) now turn to the camera both in the render window and in the model preview. Before, they lay flat or could not be seen.
- The glow layer of a texture is drawn, and vertex alpha fades the edges of translucent parts (clouds, mist).
- Translucent objects are drawn from far to near. A sky dome no longer hides glow and mist inside the cell, and the dome itself is not cut off by the view distance.
- The selection outline does not trace the glow.
- A texture missing from its own folder is taken by file name from the Textures root, as in the game.
- Test Models also reports missing textures, with the model name and the texture path.
- Organize Resources: after the old files are moved, all folders left empty are deleted. Nested empty folders, Thumbs.db, desktop.ini and the read-only mark no longer prevent this. The window reports how many folders were deleted.
