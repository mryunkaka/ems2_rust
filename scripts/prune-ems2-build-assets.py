#!/usr/bin/env python3
"""Remove obsolete Vite assets after the deployment grace period."""
import argparse
import json
from pathlib import Path
import re
import time

ROOT = Path(__file__).resolve().parents[1] / "public/build"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--grace-hours", type=int, default=24)
    args = parser.parse_args()
    if args.grace_hours < 1:
        parser.error("Grace period must be at least one hour")
    manifest = json.loads((ROOT / "manifest.json").read_text())
    assets = ROOT / "assets"
    if not isinstance(manifest, dict) or not manifest or not assets.is_dir():
        raise SystemExit("Build manifest or assets missing")
    files = {p.name: p for p in assets.iterdir() if p.is_file() and not p.is_symlink()}
    keep = set()
    for entry in manifest.values():
        for value in [entry.get("file", ""), *entry.get("css", []), *entry.get("assets", [])]:
            if value.startswith("assets/"):
                keep.add(Path(value).name)
    cutoff = time.time() - args.grace_hours * 3600
    keep.update(name for name, path in files.items() if path.stat().st_mtime >= cutoff)
    # Older open tabs and chunks can reference other assets outside the manifest.
    pending = list(keep)
    visited = set()
    while pending:
        name = pending.pop()
        if name in visited or name not in files:
            continue
        visited.add(name)
        path = files[name]
        if path.suffix not in {".js", ".css", ".json", ".svg"}:
            continue
        content = path.read_text(errors="replace")
        for candidate in re.findall(r"[A-Za-z0-9_][A-Za-z0-9_.-]*\.[A-Za-z0-9]+", content):
            if candidate in files and candidate not in keep:
                keep.add(candidate)
                pending.append(candidate)
    obsolete = [path for name, path in files.items() if name not in keep]
    size = sum(path.stat().st_size for path in obsolete)
    if args.apply:
        for path in obsolete:
            path.unlink()
    print(f"{'Removed' if args.apply else 'Eligible'} {len(obsolete)} assets, {size // 1024} KiB")


if __name__ == "__main__":
    main()
