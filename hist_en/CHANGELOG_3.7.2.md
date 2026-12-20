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
