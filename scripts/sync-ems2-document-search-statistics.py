#!/usr/bin/env python3
"""Refresh the source full-text index row estimate used for search ranking."""
import argparse
import json
import os
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    php = """require getenv('EMS2_SOURCE_ROOT').'/config/database.php';
      $estimate=$pdo->query("SELECT TABLE_ROWS FROM information_schema.TABLES
        WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME='document_files'")->fetchColumn();
      $count=$pdo->query('SELECT COUNT(*) FROM document_files')->fetchColumn();
      echo json_encode([(int)$estimate,(int)$count], JSON_THROW_ON_ERROR);"""
    estimate, count = json.loads(subprocess.check_output(["php", "-r", php], text=True))
    if estimate < 1 or count < 1:
        raise RuntimeError("Source document statistics unavailable")
    print(f"Source estimated rows={estimate}, actual rows={count}")
    if args.apply:
        sql = f"""INSERT INTO document_search_statistics(id,source_estimated_rows,source_rows)
          VALUES (1,{estimate},{count}) ON CONFLICT(id) DO UPDATE SET
          source_estimated_rows=excluded.source_estimated_rows,source_rows=excluded.source_rows,
          refreshed_at=CURRENT_TIMESTAMP;"""
        subprocess.run(["docker","exec","-i","ems2-rust-postgres","sh","-c",
          'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
          input=sql, text=True, check=True)
        print("Statistics synchronized")


if __name__ == "__main__":
    main()
