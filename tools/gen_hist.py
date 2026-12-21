"""Regenerate the histories embedded in the RU/EN editor windows."""
from pathlib import Path

root = Path(__file__).resolve().parents[1]
ru = {p.name for p in (root / "hist").glob("CHANGELOG_*.md")}
en = {p.name for p in (root / "hist_en").glob("CHANGELOG_*.md")}
if not ru or ru != en:
    raise SystemExit(f"Expected matching RU/EN version notes. Missing RU: {sorted(en - ru)}, missing EN: {sorted(ru - en)}")

for folder, output in (("hist", "CHANGELOG.md"), ("hist_en", "CHANGELOG_en.md")):
    files = sorted((root / folder).glob("CHANGELOG_*.md"),
                   key=lambda p: tuple(map(int, p.stem.removeprefix("CHANGELOG_").split("."))),
                   reverse=True)
    (root / output).write_text("\n\n".join(p.read_text(encoding="utf-8-sig").strip() for p in files) + "\n", encoding="utf-8")
