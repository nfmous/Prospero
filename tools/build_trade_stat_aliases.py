"""Build the small PoE1 PoB-text alias table from RePoE translations.

Run this when updating trade stat mappings. The application checks every alias ID
against the current official trade stats response before using it.
"""
import json
import re
import urllib.request
from collections import defaultdict
from pathlib import Path

SOURCE = "https://repoe-fork.github.io/stat_translations.min.json"
DESTINATION = Path(__file__).resolve().parents[1] / "src" / "trade_stat_aliases_poe1.json"

with urllib.request.urlopen(SOURCE, timeout=30) as response:
    records = json.load(response)

aliases = set()
for record in records:
    trade_stats = record.get("trade_stats") or []
    for translation in record.get("English") or []:
        phrase = translation.get("string", "")
        # Conditional transforms, plural forms, and arithmetic handlers need
        # their own parser; do not guess at their resulting values.
        if "[" in phrase or "]" in phrase or not re.fullmatch(r"(?:[^{}]|\{\d+\})+", phrase):
            continue
        if any(handlers for handlers in translation.get("index_handlers", [])):
            continue
        if any(fmt not in ("#", "+#") for fmt in translation.get("format", [])):
            continue
        conditions = translation.get("condition") or []
        if any(condition.get("max", 0) < 0 for condition in conditions):
            continue
        alias = re.sub(r"\{\d+\}", "#", phrase).strip()
        for stat in trade_stats:
            stat_id = stat.get("id", "")
            if alias and stat_id and alias != stat.get("text"):
                aliases.add((alias, stat_id))

by_text_and_group = defaultdict(set)
for alias, stat_id in aliases:
    by_text_and_group[(alias, stat_id.split(".", 1)[0])].add(stat_id)
unambiguous = sorted((alias, stat_id) for (alias, _), ids in by_text_and_group.items() if len(ids) == 1 for stat_id in ids)
DESTINATION.write_text(json.dumps(unambiguous, ensure_ascii=False, separators=(",", ":")) + "\n", encoding="utf-8")
print(f"Wrote {len(unambiguous)} aliases to {DESTINATION}")
