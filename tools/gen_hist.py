"""Regenerate the histories embedded in the RU/EN editor windows."""
from pathlib import Path

root = Path(__file__).resolve().parents[1]
for folder, output in (("hist", "CHANGELOG.txt"), ("hist_en", "CHANGELOG_en.txt")):
    files = sorted((root / folder).glob("CHANGELOG_*.md"),
                   key=lambda p: tuple(map(int, p.stem.removeprefix("CHANGELOG_").split("."))),
                   reverse=True)
    (root / output).write_text("\n\n".join(p.read_text(encoding="utf-8-sig").strip() for p in files) + "\n", encoding="utf-8")
