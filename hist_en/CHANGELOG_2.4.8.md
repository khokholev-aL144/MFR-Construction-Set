# MFR Construction Set 2.4.8 (04.11.2026)

## Fixes
- Script compiler: IDs shorter than 4 characters ("Vos", "aoz", "Rat", "Ken") are written with a trailing null, as in TES CS. This caused "Unable to find dialogue topic/journal" and "Infix to postfix" errors in the game.
- Spellmaking: for abilities, curses, diseases and blights the Duration and Spell Cost fields are disabled and always 0.

## New
- Clean Plugin: sets Duration and Spell Cost to 0 for abilities, curses, diseases and blights.
