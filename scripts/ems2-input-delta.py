"""List PHP names without an exact spelling in target sources. This is a triage aid, not a parity test."""
from collections import defaultdict
import json
from pathlib import Path
import re
import sys

root = Path(__file__).resolve().parents[1]
index = json.load(sys.stdin)
words = set()
for directory, globs in [('src', ('*.rs',)), ('resources/js', ('*.tsx', '*.ts'))]:
    for pattern in globs:
        for path in (root / directory).rglob(pattern):
            words.update(re.findall(r'[a-zA-Z_]\w*', path.read_text()))

print(f'{len(index)} PHP files')
for category in ('fields', 'actions'):
    pages = defaultdict(list)
    for page, entry in index.items():
        for name in entry[category]:
            pages[name].append(page)
    missing = sorted(set(pages) - words)
    print(f'{category}: {len(missing)} unmatched of {len(pages)} distinct names')
    for name in missing:
        print(f'  {name}: {", ".join(pages[name])}')
