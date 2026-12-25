"""Refresh the gateway CSP after editing the inline tablet entry script."""
import base64
import hashlib
import re
from pathlib import Path

directory = Path(__file__).resolve().parents[1] / 'deploy/hospitals'
script, = re.findall(rb'<script>(.*?)</script>', (directory / 'tablet-entry.html').read_bytes(), re.S)
digest = base64.b64encode(hashlib.sha256(script).digest()).decode()
gateway = directory / 'gateway.conf'
config, count = re.subn(r"script-src 'sha256-[^']+'", f"script-src 'sha256-{digest}'", gateway.read_text())
if count != 1:
    raise ValueError('Expected one tablet script policy')
gateway.write_text(config)
