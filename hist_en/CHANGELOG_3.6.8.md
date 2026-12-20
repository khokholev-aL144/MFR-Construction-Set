# MFR Construction Set 3.6.8 (15.12.2026)

Interior Generator (beta), ancestral tombs — following the 3.6.7 feedback:
- Braziers are moved up to the nearest wall (if it is within 96 units) instead of standing a step away from it.
- Creatures are no longer placed in an ash pit or other tall furnishing (altars, chests).
- light_sconce00 sconces hang only on in_velothismall_dj_01 door jambs, as in the game: some jambs get them as jambs in the game do (on both sides of the door), and there are none elsewhere.
- A body on an altar lies only on an empty altar and without urns; such altars are rare, as in the game.
- A chest touching a wall is moved up to 48 units away from it, or removed if there is no room. Before, a chest on the floor was taken for a static sunk into the floor and was not checked against walls.
- Items added to an altar no longer cut into small chests and urns on it (a bow inside a small chest).
- Bones and chests rest on the floor by the lowest point of their model rather than by their bounding box: rotated bones no longer float and are sunk slightly into the floor.
- Slightly more creatures: no closer than 512 units to each other and at least one per 7 pieces.
- light_sconce10 is rarer: no closer than 384 units to each other (in the game's tombs they are about 400 apart on average).

Organize Resources:
- Water, blood and lava textures (and the textures of their models) go to q; the models themselves follow their record type.
- Harvestable plants (containers) go to o, static plants go to f.
- u now gets only rugs, tapestries, banners and signs.
- Magic effect textures go to e instead of v. A texture shared with a model stays in the model's folder.

New MFRCS_interiors.ini keys: near, attach, to_wall; ensure accepts creatures. A file from 3.6.7 is not used.
