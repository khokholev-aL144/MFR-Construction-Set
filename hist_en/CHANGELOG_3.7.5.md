# MFR Construction Set 3.7.5 (22.12.2026)

Interior generator, caves (all five piece sets):
- Themes take their furnishing from exact lists of locations: Sixth House lairs, egg mines, bandit caves, mages' caves, ebony, glass and diamond mines. If the loaded files have none of these locations, the theme is still recognised by cell contents.
- The diamond mine is also furnished from the other ore mines, with their veins replaced by diamond ones.
- Egg mines get no items that never reach three copies in any single mine. Golden eggs are never placed. An item found in only one location of a long list is not used either.
- Mushrooms no longer grow inside each other. Ore mines and Sixth House lairs have no scattered mushrooms, and egg mines have eggs along the walls instead.
- A campfire is placed only where there is free space around it: not in a narrow passage and not at an opening.
- Decking (platforms, steps, railings, pilings) is placed whole or not at all, together with everything that stood on it.
- Sacks, chests and small items do not hang over a platform edge, a rug does not hang between platforms, and other items do not stick through the decking.
- Dead ends and large halls are not left empty: if almost nothing remains there after the check, items of the chosen theme are added along the walls.
- A flooded part of a location no longer excludes the whole location from the samples.

Style file: new keys cave, deck, open, fill, theme_cells, theme_rare, theme_swap, theme_scatter, theme_fill and shared lines [@name] / use (described at the top of the file). A file from the previous version has to be saved again.

Editor check:
- The generator keeps each model in memory once instead of one copy per opened style.
- "Reload styles" during style analysis restarts the analysis instead of finishing it with the old lines of the file.
- Added a check with damaged plugins: truncated files and corrupted bytes do not crash opening and record parsing.
