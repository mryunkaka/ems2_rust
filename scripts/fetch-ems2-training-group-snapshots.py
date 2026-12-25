#!/usr/bin/env python3
"""Read EMS2 batch views into a private directory. Never generate or close groups."""
import argparse
import os
import re
import time

import requests

parser = argparse.ArgumentParser()
parser.add_argument("--unit", choices=("roxwood", "alta"), required=True)
parser.add_argument("--output-dir", required=True)
parser.add_argument("--force-login", action="store_true")
args = parser.parse_args()
os.makedirs(args.output_dir, mode=0o700, exist_ok=True)
if os.stat(args.output_dir).st_mode & 0o077:
    raise ValueError("Direktori output harus privat")
base = "https://ems2.saijaan.my.id"
with requests.Session() as session:
    session.get(base + "/auth/login.php", timeout=30).raise_for_status()
    session.post(base + "/auth/login_process.php", data={
        "full_name": os.environ["EMS2_SOURCE_NAME"], "pin": os.environ["EMS2_SOURCE_PIN"],
        "login_unit": args.unit, "force_login": "1" if args.force_login else "0"
    }, allow_redirects=False, timeout=30).raise_for_status()
    url = base + "/dashboard/training_group_generator.php?unit=" + args.unit
    page = session.get(url, timeout=30)
    page.raise_for_status()
    token = re.search(r'name="csrf_token" value="([^"]+)"', page.text)
    if not token:
        raise ValueError("Sesi sumber tidak tersedia")
    for batch in range(1, 27):
        response = session.post(url, data={"csrf_token": token[1], "open_batch": "1", "batch": batch}, timeout=35)
        response.raise_for_status()
        if f"{args.unit.title()} Hospital" not in response.text or f'value="{batch}"' not in response.text:
            raise ValueError(f"Unit atau batch {batch} tidak cocok")
        path = os.path.join(args.output_dir, f"batch-{batch}.html")
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        os.fchmod(fd, 0o600)
        with os.fdopen(fd, "w") as output:
            output.write(response.text)
        time.sleep(0.15)
print("Snapshot tersimpan untuk 26 batch")
