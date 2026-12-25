#!/usr/bin/env python3
"""Compare the Rust summary trait calculation with EMS2 historical answers privately."""
import os
from pathlib import Path
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
if not os.environ.get("EMS2_SOURCE_ROOT"):
    raise SystemExit("EMS2_SOURCE_ROOT required")

with tempfile.TemporaryFile(mode="w+b") as fixture:
    subprocess.run(["php", str(root / "scripts/audit-ems2-historical-traits.php")],
                   stdout=fixture, check=True)
    fixture.seek(0)
    # An anonymous temporary file prevents a persistent copy of applicant answers.
    with tempfile.NamedTemporaryFile(mode="w+b", prefix="ems2-trait-audit-") as private:
        import shutil
        shutil.copyfileobj(fixture, private)
        private.flush()
        subprocess.run(["cargo", "test", "--lib", "historical_trait_parity", "--", "--ignored", "--nocapture"],
                       cwd=root, env={**os.environ, "EMS2_TRAIT_AUDIT_FILE": private.name}, check=True)
