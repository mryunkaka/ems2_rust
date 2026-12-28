"""Reconcile missing Roxwood profiles. Feed one idle slot at a time into the Firefox queue."""
import json
import os
import re
import sqlite3
import subprocess
import time
from pathlib import Path

os.umask(0o077)
root = Path.home() / '.local/state/ems2-mdt-backfill'
root.mkdir(mode=0o700, exist_ok=True)
db = sqlite3.connect(root / 'checkpoint.db', isolation_level=None)
db.execute("CREATE TABLE IF NOT EXISTS jobs(cid TEXT PRIMARY KEY, attempts INTEGER DEFAULT 0, state TEXT DEFAULT 'pending', stamp TEXT, retry REAL DEFAULT 0)")

def sql(query):
    result = subprocess.run(['docker','exec','-i','ems2-rust-postgres','psql','-XAtq','-v','ON_ERROR_STOP=1','-U','ems_rox','-d','ems2_rust'],
                            input="SET statement_timeout='12s';\n"+query, text=True, capture_output=True, timeout=18)
    if result.returncode:
        raise RuntimeError('PostgreSQL backfill failed')
    return result.stdout.strip()

def reconcile():
    ids = sql("""WITH buyers AS (
      SELECT upper(coalesce(nullif(btrim(i.citizen_id),''),btrim(s.consumer_name))) cid, max(s.created_at) latest
      FROM pharmacy_summary_sales s LEFT JOIN identity_master i ON i.id=s.identity_id
      WHERE lower(coalesce(s.unit_code,'roxwood'))='roxwood' GROUP BY 1)
      SELECT cid FROM buyers b LEFT JOIN consumer_profiles p ON p.citizen_id=b.cid
      WHERE NOT EXISTS (SELECT FROM consumer_mdt_checks c WHERE c.unit_code='roxwood' AND c.citizen_id=b.cid AND c.result IN ('verified','empty')) AND cid ~ '^[A-Z0-9]{6,20}$' AND cid ~ '[A-Z]' AND nullif(btrim(p.name),'') IS NULL
      ORDER BY (length(cid)=8) DESC, latest DESC NULLS LAST, cid""").splitlines()
    db.execute('BEGIN')
    db.execute('CREATE TEMP TABLE IF NOT EXISTS live(cid TEXT PRIMARY KEY)')
    db.execute('DELETE FROM live')
    db.executemany('INSERT INTO live VALUES(?)', ((cid,) for cid in ids))
    db.execute("UPDATE jobs SET state='inactive' WHERE state IN ('pending','review') AND cid NOT IN (SELECT cid FROM live)")
    db.execute("INSERT OR IGNORE INTO jobs(cid) SELECT cid FROM live ORDER BY rowid")
    db.execute("UPDATE jobs SET state='pending',attempts=0,retry=0 WHERE cid IN (SELECT cid FROM live) AND (state IN ('inactive','checked','saved') OR (state='review' AND retry<=?))",(time.time(),))
    db.execute('COMMIT')

def report():
    counts = dict(db.execute('SELECT state,count(*) FROM jobs GROUP BY state'))
    (root/'progress.tmp').write_text(json.dumps(dict(counts,updated=int(time.time()))))
    (root/'progress.tmp').replace(root/'progress.json')
    return counts

def notify_stall(unclaimed):
    message = ("Periksa ekstensi EMS2 dan login dashboard Roxwood di Firefox."
               if unclaimed else "Buka Profiles MDT di Firefox. Selesaikan verifikasi Cloudflare atau Steam jika diminta.")
    print(message, flush=True)
    try:
        subprocess.run([
            "gdbus", "call", "--session", "--dest", "org.freedesktop.Notifications",
            "--object-path", "/org/freedesktop/Notifications", "--method",
            "org.freedesktop.Notifications.Notify", "EMS2", "0", "firefox",
            "Antrean MDT tertunda", message, "[]", "{}", "30000",
        ], timeout=5, check=True, stdout=subprocess.DEVNULL)
    except (OSError, subprocess.SubprocessError):
        try:
            subprocess.Popen(["xmessage", "-timeout", "30", "-title", "EMS2 MDT", message],
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        except OSError:
            print("Notifikasi desktop MDT tidak tersedia.", flush=True)

stalled = 0
next_notice = 0
failures = 0
next_sync = 0
while True:
    if time.monotonic() >= next_sync:
        reconcile()
        next_sync = time.monotonic()+15
    counts = report()
    if not counts.get('pending') and not counts.get('active'):
        time.sleep(3)
        continue
    job = db.execute("SELECT j.cid,attempts,state,stamp FROM jobs j LEFT JOIN live l ON l.cid=j.cid WHERE state='active' OR (state='pending' AND retry<=?) ORDER BY state,attempts,l.rowid LIMIT 1",(time.time(),)).fetchone()
    if not job:
        time.sleep(3)
        continue
    cid, attempts, state, stamp = job
    if not re.fullmatch('[A-Z0-9]{6,20}',cid):
        raise ValueError('Invalid ID')
    ready = f"EXISTS(SELECT 1 FROM consumer_profiles WHERE citizen_id='{cid}' AND nullif(btrim(name),'') IS NOT NULL)"
    checked = f"EXISTS(SELECT FROM consumer_mdt_checks WHERE citizen_id='{cid}' AND unit_code='roxwood' AND result IN ('verified','empty'))"
    if state == 'pending':
        row = sql(f"""WITH queued AS (
          INSERT INTO pharmacy_mdt_requests(citizen_id,requested_by)
          SELECT '{cid}',5 WHERE NOT {checked} AND NOT {ready} AND NOT EXISTS(
            SELECT 1 FROM pharmacy_mdt_requests q WHERE q.requested_at>now()-interval '90 seconds'
            AND NOT EXISTS(SELECT FROM consumer_mdt_checks c WHERE c.unit_code='roxwood' AND c.citizen_id=q.citizen_id AND c.result IN ('verified','empty'))
            AND (q.requested_at>now()-interval '15 seconds' OR NOT EXISTS(
              SELECT 1 FROM consumer_profiles p WHERE p.citizen_id=q.citizen_id AND nullif(btrim(p.name),'') IS NOT NULL)))
          ON CONFLICT (citizen_id) DO UPDATE
          SET requested_at=now(), requested_by=EXCLUDED.requested_by, claimed_at=NULL
          WHERE pharmacy_mdt_requests.requested_at<=now()-interval '90 seconds'
          RETURNING extract(epoch FROM requested_at))
          SELECT CASE WHEN {ready} THEN 'saved' WHEN {checked} THEN 'checked' ELSE (SELECT * FROM queued)::text END""")
        if row in ('saved','checked'):
            db.execute("UPDATE jobs SET state=? WHERE cid=?",(row,cid))
            continue
        if row:
            db.execute("UPDATE jobs SET state='active',stamp=? WHERE cid=?",(row,cid))
        time.sleep(5)
        continue
    if not re.fullmatch(r'[0-9]+[.][0-9]+',stamp):
        raise ValueError('Invalid checkpoint')
    owned = f"citizen_id='{cid}' AND requested_by=5 AND extract(epoch FROM requested_at)={stamp}"
    status = sql(f"""SELECT CASE WHEN {ready} THEN 'saved'
        WHEN {checked} THEN 'checked'
        WHEN NOT EXISTS(SELECT 1 FROM pharmacy_mdt_requests WHERE {owned}) THEN 'lost'
        WHEN claimed_at IS NULL AND EXISTS(
           SELECT 1 FROM pharmacy_mdt_requests WHERE citizen_id<>'{cid}' AND requested_at>now()-interval '15 seconds') THEN 'yield'
        WHEN claimed_at IS NULL AND requested_at<now()-interval '75 seconds' THEN 'unclaimed'
        WHEN claimed_at < now()-interval '30 seconds' THEN 'unresolved'
        ELSE 'wait' END FROM (SELECT 1) t LEFT JOIN pharmacy_mdt_requests ON {owned}""")
    if status == 'wait':
        time.sleep(4)
        continue
    if status != 'lost':
        extra = " AND claimed_at IS NULL" if status in ('yield','unclaimed') else ''
        removed = sql(f"DELETE FROM pharmacy_mdt_requests WHERE {owned}{extra} RETURNING 1")
        if not removed and extra:
            continue
    if status in ('saved','checked'):
        stalled = 0
        failures = 0
        db.execute("UPDATE jobs SET state=?, stamp=NULL WHERE cid=?",(status,cid))
    else:
        if status in ('unclaimed','unresolved'):
            stalled += 1
            if stalled >= 3 and time.monotonic() >= next_notice:
                notify_stall(status == 'unclaimed')
                next_notice = time.monotonic() + 900
        failures += int(status not in ('yield','unclaimed'))
        attempts += int(status == 'unresolved')
        db.execute("UPDATE jobs SET state=?,attempts=?,retry=?,stamp=NULL WHERE cid=?",
                   ('review' if attempts>=2 else 'pending',attempts,time.time()+(300 if attempts>=2 else (5 if status=='yield' else 30)),cid))
    report()
    time.sleep(120 if failures>=4 else 6)
