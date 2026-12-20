# MFR Construction Set 2.5.5 (12.11.2026)

## Fixes
- Render Window: a creature whose model in the record is only a skeleton without geometry is drawn using the x-version of the model next to it, as in the game (used to be a red cube).
- Render Window: models with a NiCollisionSwitch node are displayed (used to be a red cube).
- Render Window: model parts hidden by a visibility animation at the start (lightning, flashes) are not drawn, as in TES CS.
- Render Window: the scale from the creature form (Scale) is applied.
- Render Window: without Bright Light, a cell with zero lighting (Ambient and Sunlight) stays dark, as in TES CS. Previously default light was used instead of zero.
