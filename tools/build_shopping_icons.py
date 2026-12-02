"""Refresh PoE1 shopping item art paths from RePoE's exported item data."""
import json
import urllib.request
from pathlib import Path

ROOT = "https://repoe-fork.github.io/"
DESTINATION = Path(__file__).resolve().parents[1] / "src" / "shopping_icons_poe1.json"


def fetch(name):
    with urllib.request.urlopen(ROOT + name, timeout=30) as response:
        return json.load(response)


def art_path(item):
    path = (item.get("visual_identity") or {}).get("dds_file", "")
    if path.startswith("Art/2DItems/") and path.endswith(".dds") and ".." not in path:
        return path[:-4] + ".png"
    return None


base = {}
for item in fetch("base_items.min.json").values():
    name, path = item.get("name"), art_path(item)
    if name and path and item.get("release_state") != "unreleased":
        base.setdefault(name, path)

unique = {}
for item in fetch("uniques.min.json").values():
    name, path = item.get("name"), art_path(item)
    if name and path and not item.get("is_alternate_art"):
        unique.setdefault(name, path)

DESTINATION.write_text(json.dumps({"base": base, "unique": unique}, ensure_ascii=False, separators=(",", ":")) + "\n", encoding="utf-8")
print(f"Wrote {len(base)} base and {len(unique)} unique art paths")
