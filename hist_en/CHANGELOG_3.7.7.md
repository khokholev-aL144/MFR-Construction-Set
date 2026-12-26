# MFR Construction Set 3.7.7 (22.12.2026)

Interior generator, caves: objects no longer float or sink.
- Mushrooms stand on their stems. Some used to be placed by the middle of the model and sank up to the cap.
- On a slope, support is looked for under the base of an object, not under its whole bounding box, so the bottom touches the floor on every side. Scattered objects are not placed where it is too steep.
- A pole torch is planted in the floor and no longer "rests" on grass.
- Added crates and barrels are lowered to the floor again after being moved away from a wall.
- Plank doors come with their rock frame and threshold, as in the game's caves. A door without a frame is not left in the middle of a hall.

Style file: door frames were added to decor_keep of the caves. A file from the previous version has to be saved again.
