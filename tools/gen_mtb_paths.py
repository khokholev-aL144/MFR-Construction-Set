"""Build the embedded list from the extracted vanilla Data Files directory."""
import sys
from pathlib import Path
from zlib import compress

root = Path(sys.argv[1])
keys = set()
for kind in ("Icons", "Meshes", "Textures"):
    folder = root / kind
    if not folder.is_dir():
        raise SystemExit(f"Missing folder: {folder}")
    keys.update(str(file.relative_to(root)).replace("/", "\\").lower()
                for file in folder.rglob("*") if file.is_file())
out = Path(__file__).resolve().parents[1] / "src/app/mtb_paths.zlib"
out.write_bytes(compress(("\n".join(sorted(keys)) + "\n").encode("utf-8"), 9))
print(f"{len(keys)} paths: {out}")
