# MFR Construction Set 4.0.0 (26.12.2026)

Render window: exterior cells and loading speed.
- Fixed a bug of versions 3.9.8 and 3.9.9: in exterior cells the landscape was drawn as huge coloured stripes across the screen. Water and the placeholder boxes of objects without a model were distorted too. Plugins were not affected.
- Cells load faster: textures are unpacked in the background and models get more time in every frame. Until its texture is ready, a part is shown without it.
- When you move to a neighbouring exterior cell, the models and textures already loaded stay, and only new ones are loaded.
- The camera stands at the cell being loaded at once instead of waiting at the old place. If you turn or move the view while loading, it stays that way. Fly mode is available before loading ends.
