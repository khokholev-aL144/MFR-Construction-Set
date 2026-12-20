# MFR Construction Set 3.6.6 (15.12.2026)

Interior Generator (beta), ancestral tombs:
- Internal audit against all 88 ancestral tombs of the game: pieces, joints, plugs, furnishing. Furnishing and piece frequency now come only from interiors with Ancestral Tomb in the name (before, temples and towers were mixed in, which brought foreign pieces into tombs).
- Tombs now use the pieces they are really built from: galleries with altars along the walls, their ends and corners, tiled halls. The narrow corridor with a side opening that showed the void does not occur in the game's tombs and is no longer used.
- More furnishing, closer to the game: urns with ashes stand on the altars with items nearby; sounds (moans, whispers) are no denser than in the game. Common scripted containers (urns) are no longer dropped as quest items.
- New Creatures field (with creatures on): as in the game; any undead; undead of a Hlaalu, Redoran or Telvanni tomb; vampires with a clan choice; daedra without clannfears. Only creature lists present in the loaded files are used.
- Ray check: 36 tomb dungeons and 20 halls have no gaps into the void (hundreds of rays before the fixes).
- The hall entrance tile was placed sideways (the door opening was picked by a chance match of a tile edge with a corridor) — fixed; Vivec halls have fewer gaps as well.
- The exit door is not placed at the wide end of a gallery that a door frame cannot close.

Generator window:
- On first selection a style is learned step by step with a progress bar, the window no longer freezes; switching back to it is instant.
- The window opens with the first style of the alphabetical list.

New MFRCS_interiors.ini keys: cells (furnishing only from cells with these words in the name), creatures (creature sets). A file from 3.6.5 is not used.
