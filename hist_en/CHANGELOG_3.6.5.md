# MFR Construction Set 3.6.5 (14.12.2026)

Interior Generator (beta):
- New internal check of piece placement against the real model geometry: rays are cast from the floor of a build in every direction and none may escape into the void; it also checks ceilings, the floor at joints, joints and hall tile neighbours (as in the game's cells), overlaps and unclosed openings. Dozens of 1- and 3-level dungeons and rooms of every size were checked for Dwemer ruins and the Dunmer stronghold.
- Dwemer ruins: doors and plugs use both door leaves, as in the game (before, only one leaf was placed, half of the doorway stayed open, and the plug stood across the opening).
- Dunmer stronghold: dead ends are closed with a solid wall, as in the game (before, with an arched divider you could see the void through).
- Joints that leave a gap between pieces are no longer used; each opening gets a plug that closes it without a gap; pieces no longer clip neighbours with their corners or meet them opening to opening other than as in the game; the same wall is not placed twice. Enabled by the seal key in MFRCS_interiors.ini (set for Dwemer ruins and the stronghold).
- The miners' hearth grill is no longer taken for stuck in a wall on the repeated check.
- New MFRCS_interiors.ini keys: door2 (second door leaf), seal. A file from 3.6.4 is not used.
