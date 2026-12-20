# MFR Construction Set 3.3.2 (04.12.2026)

## Data directories

- Preferences → Data directories manages folder order. Later folders win when paths match. Loose files take precedence over BSA assets.
- Import the selected openmw.cfg to read data, an existing data-local, and fallback-archive. Data Files controls plugin load order and shows the effective file path when names match.
- Saving an existing ESP uses its original path. New plugins can use a separate folder. Resource search, previews, rendering, and checks use the configured folders.

## Checks and dialogue
- Every World Testing window waits for Start so the scope can be selected before the check runs.

- Dialogue Conflicts finds matching topic and object IDs and names both records and source files.
- Check All validates placed references and RefNums, teleport destinations, leveled lists, record values, and resource paths. A missing sound includes its SOUN ID and stored path. An available MP3 fallback is identified separately.
- Both checks support active-file and all-loaded-files scopes, navigation to records, and TXT export.
- Compare Dialogue Conditions matches the exact topic name and INFO ID, reports missing responses, and shows both values for each changed condition. The comparison can be exported to TXT.
