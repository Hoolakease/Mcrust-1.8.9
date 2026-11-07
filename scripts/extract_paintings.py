"""Extract 1.8.9 EnumArt dimensions/UVs from the user-supplied Java reference."""
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "reference/GradleMCPBase-main/src/main/java/net/minecraft/entity/item/EntityPainting.java"
entries = re.findall(r'\b[A-Z_0-9]+\("([^"]+)", (\d+), (\d+), (\d+), (\d+)\)', SOURCE.read_text())
paintings = {name: list(map(int, values)) for name, *values in entries}
assert len(paintings) == 26, "Unexpected EnumArt layout; inspect the source before extracting"
(ROOT / "data/paintings.json").write_text(json.dumps(paintings, indent=2) + "\n")
print(f"Recorded {len(paintings)} original paintings")
