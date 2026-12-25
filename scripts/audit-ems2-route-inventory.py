#!/usr/bin/env python3
"""Check source sidebar coverage and documented Rust GET routes."""
import argparse
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", type=Path, required=True)
    args = parser.parse_args()
    sidebar = (args.source_root / "partials/sidebar.php").read_text()
    source = set(re.findall(r"sidebarItem\('/dashboard/([^']+\.php)'", sidebar))
    excluded = {name for name in source if re.search(r"quiz.*weekly|weekly.*quiz", name, re.I)}
    inventory = {}
    for line in (ROOT / "MIGRATION_STATUS.md").read_text().splitlines():
        if not line.startswith("| `/dashboard/"):
            extra = re.search(r"`(/dashboard/[a-zA-Z0-9_]+\.php)` → (?:`)?(/dashboard/[a-zA-Z0-9_/-]+)", line)
            if extra:
                inventory[extra.group(1).removeprefix("/dashboard/")] = extra.group(2)
            continue
        parts = line.split("|")
        original = re.search(r"/dashboard/([^/`]+\.php)", parts[1])
        target = re.search(r"/dashboard(?:/[a-zA-Z0-9_/-]+)?", parts[3])
        if original and target:
            inventory[original.group(1)] = target.group().rstrip("/")
    routes = (ROOT / "src/routes/web.rs").read_text()
    aliases = dict(re.findall(
        r'\(\s*"(/dashboard/[^"]+\.php)"\s*,\s*"([^"]+)"\s*,?\s*\)',
        (ROOT / "src/http/handlers/legacy_dashboard.rs").read_text(),
    ))
    patterns = re.findall(r'route\.get\(\s*"([^"]+)"', routes)
    handlers = dict(re.findall(r'route\.get\(\s*"([^"]+)"\s*,\s*([\w:]+)', routes))
    def matches(pattern, path):
        expression = re.escape(pattern)
        expression = re.sub(r'\\\{[^}]+\\\}', '[^/]+', expression)
        return re.fullmatch(expression, path) is not None
    missing = sorted(source - excluded - inventory.keys())
    unregistered = {name: path for name, path in inventory.items()
                    if not any(matches(pattern, path) for pattern in patterns)}
    missing_aliases = {}
    for name, path in inventory.items():
        source_path = "/dashboard/" + name
        same_handler = source_path in handlers and handlers[source_path] == handlers.get(path)
        if aliases.get(source_path) != path and not same_handler:
            missing_aliases[name] = path
    dashboard_files = {
        "/dashboard/" + path.name for path in (args.source_root / "dashboard").glob("*.php")
        if not re.search(r"quiz.*weekly|weekly.*quiz", path.name, re.I)
    }
    # Detail routes share a handler through the explicit resource path list.
    detail_list = re.search(
        r'for path in \[(.*?)\]\s*\{\s*route\.get\(path,\s*legacy_dashboard::resource_detail\)',
        routes, re.S,
    )
    detail_paths = set(re.findall(r'"(/dashboard/[^"]+\.php)"', detail_list.group(1))) if detail_list else set()
    direct_paths = set(re.findall(r'route\.(?:get|post|put|patch|delete)\(\s*"(/dashboard/[^"]+\.php)"', routes))
    uncovered = sorted(dashboard_files - aliases.keys() - direct_paths - detail_paths)
    missing_targets = {source: target for source, target in aliases.items()
                       if not any(matches(pattern, target) for pattern in patterns)}
    print(f"Source sidebar pages={len(source)} excluded={len(excluded)} documented={len(inventory)}")
    print(f"Missing inventory={missing}")
    print(f"Unregistered GET routes={unregistered}")
    print(f"Missing or mismatched legacy aliases={missing_aliases}")
    print(f"Source dashboard PHP files={len(dashboard_files)} uncovered={uncovered}")
    print(f"Legacy aliases without registered GET target={missing_targets}")
    raise SystemExit(bool(missing or unregistered or missing_aliases or uncovered or missing_targets))


if __name__ == "__main__":
    main()
