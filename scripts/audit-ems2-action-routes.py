#!/usr/bin/env python3
"""Compare literal source action URLs with registered Rust routes."""
import argparse
import re
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXCLUDED = {
    "/actions/get_farmasi_quiz_state.php",
    "/actions/submit_farmasi_quiz_answer.php",
    "/actions/finish_farmasi_quiz_session.php",
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", type=Path, required=True)
    args = parser.parse_args()
    for directory in ("dashboard", "partials", "assets"):
        if not (args.source_root / directory).is_dir():
            parser.error(f"Source directory missing: {args.source_root / directory}")
    references = defaultdict(set)
    for directory in ("dashboard", "partials", "assets"):
        for path in (args.source_root / directory).rglob("*"):
            if path.suffix not in (".php", ".js"):
                continue
            for url in re.findall(r"""['"](/(?:actions|api)/[\w.-]+\.php)['"]""", path.read_text(errors="replace")):
                references[url].add(str(path.relative_to(args.source_root)))
    web_routes = (ROOT / "src/routes/web.rs").read_text()
    api_routes = (ROOT / "src/routes/api.rs").read_text()
    if not references:
        parser.error("No source action URLs found")
    pattern = r'\.(?:get|post|put|patch|delete)\(\s*"([^"]+)"'
    registered = set(re.findall(pattern, web_routes))
    registered.update("/api" + path for path in re.findall(pattern, api_routes))
    missing = sorted(set(references) - registered - EXCLUDED)
    public_endpoints = set()
    for directory in ("ajax", "api"):
        root = args.source_root / directory
        if not root.is_dir():
            parser.error(f"Source directory missing: {root}")
        public_endpoints.update(f"/{directory}/{path.name}" for path in root.glob("*.php"))
    missing_public = sorted(public_endpoints - registered - EXCLUDED)
    print(f"Referenced action URLs={len(references)}")
    print(f"Excluded weekly quiz URLs={len(set(references) & EXCLUDED)}")
    print(f"Missing registered routes={len(missing)}")
    for url in missing:
        print(f"{url}: {', '.join(sorted(references[url]))}")
    print(f"Source AJAX/API endpoints={len(public_endpoints)}")
    print(f"Missing AJAX/API routes={len(missing_public)}")
    for url in missing_public:
        print(url)
    raise SystemExit(bool(missing or missing_public))


if __name__ == "__main__":
    main()
