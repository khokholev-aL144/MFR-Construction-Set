# MFR Construction Set 2.8.4 (19.11.2026)

- Save and Exit and Save and Load keep edits open if saving fails or is canceled. Saving rejects a changed active file on disk or another loaded plugin as the destination.
- MFRJSON and Merge Plugins write through temporary files. Parse or write errors preserve existing output. Merge scratch files are cleaned up on failure as well.
- Merge Plugins retains moved and deleted references from external masters. Missing destination cells cause an error before the result is written.
- OpenGL resources are freed on partial shader and buffer creation failures.
