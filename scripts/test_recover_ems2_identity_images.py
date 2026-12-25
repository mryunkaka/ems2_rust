import importlib.util
import io
import json
import os
import subprocess
import time
import uuid
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image

spec = importlib.util.spec_from_file_location(
    "identity_recovery", Path(__file__).with_name("recover-ems2-identity-images.py"))
recovery = importlib.util.module_from_spec(spec)
spec.loader.exec_module(recovery)


def jpeg():
    output = io.BytesIO()
    Image.new("RGB", (32, 20), "white").save(output, "JPEG")
    return output.getvalue()


class IdentityRecoveryTests(unittest.TestCase):
    def test_only_matching_legacy_paths_are_accepted(self):
        self.assertEqual(recovery.legacy_path("storage/identity/AB/photo.jpg", "AB"),
                         Path("storage/identity/AB/photo.jpg"))
        for path in ("storage/identity/OTHER/photo.jpg", "storage/identity/AB/../photo.jpg",
                     "storage/identity/AB/photo.php", "storage/identity/AB/../../secret.jpg",
                     "storage/identity/AB/evil\\photo.jpg"):
            self.assertIsNone(recovery.legacy_path(path, "AB"))

    def test_image_validation_and_private_deduplicated_copy(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            relative = Path("storage/identity/AB/photo.jpg")
            source = root / relative
            source.parent.mkdir(parents=True)
            source.write_bytes(jpeg())
            data = recovery.image_bytes(root, relative)
            destination = root / "private"
            name = recovery.save_image(destination, data)
            self.assertEqual(recovery.save_image(destination, data), name)
            self.assertEqual((destination / name).read_bytes(), data)
            self.assertEqual((destination / name).stat().st_mode & 0o077, 0)
            source.write_bytes(b"not an image")
            self.assertIsNone(recovery.image_bytes(root, relative))

    def test_symlink_outside_source_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory, tempfile.TemporaryDirectory() as other:
            root = Path(directory).resolve()
            relative = Path("storage/identity/AB/photo.jpg")
            (root / relative).parent.mkdir(parents=True)
            external = Path(other) / "photo.jpg"
            external.write_bytes(jpeg())
            (root / relative).symlink_to(external)
            self.assertIsNone(recovery.image_bytes(root, relative))

    def test_update_uses_conditional_transaction(self):
        changes = [{"kind": "master", "id": 1, "citizen_id": "AB",
                    "image_path": "storage/identity/AB/photo.jpg", "new_path": "identity-scans/test.jpg"}]
        with patch.object(recovery, "database") as database:
            recovery.update_paths("qa", changes)
            sql = database.call_args.args[1]
            self.assertIn("BEGIN;", sql)
            self.assertIn("m.image_path=r.image_path", sql)
            self.assertIn("v.citizen_id=r.citizen_id", sql)
            self.assertIn("COMMIT;", sql)


@unittest.skipUnless(os.environ.get("EMS2_QA_POSTGRES") == "1", "requires disposable Docker PostgreSQL")
class IdentityRecoveryPostgresTests(unittest.TestCase):
    def test_dry_run_apply_and_repeat(self):
        container = "ems2-identity-qa-" + uuid.uuid4().hex[:12]
        subprocess.run(["docker", "run", "--rm", "-d", "--name", container,
                        "-e", "POSTGRES_PASSWORD=qa", "-e", "POSTGRES_USER=qa",
                        "-e", "POSTGRES_DB=qa", "postgres:18-alpine"],
                       check=True, stdout=subprocess.DEVNULL)
        try:
            for _ in range(60):
                if subprocess.run(["docker", "exec", container, "pg_isready", "-h", "127.0.0.1", "-U", "qa"],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
                    break
                time.sleep(1)
            else:
                self.fail("PostgreSQL did not start")
            recovery.database(container, """
                CREATE TABLE identity_master (id bigint PRIMARY KEY,citizen_id text,image_path text);
                CREATE TABLE identity_versions (id bigint PRIMARY KEY,citizen_id text,image_path text);
                INSERT INTO identity_master VALUES (1,'AB','storage/identity/AB/photo.jpg');
                INSERT INTO identity_versions VALUES (2,'AB','storage/identity/AB/photo.jpg'),
                  (3,'OTHER','storage/identity/AB/photo.jpg');
            """)
            with tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                image = root / "storage/identity/AB/photo.jpg"
                image.parent.mkdir(parents=True)
                image.write_bytes(jpeg())
                destination = root / "private"
                command = ["python3", str(Path(recovery.__file__)), "--source-root", str(root),
                           "--storage-root", str(destination), "--container", container]
                dry = json.loads(subprocess.check_output(command, text=True))
                self.assertEqual(dry["counts"], {"recoverable": 2, "invalid_path": 1})
                self.assertFalse(destination.exists())
                applied = json.loads(subprocess.check_output(command + ["--apply"], text=True))
                self.assertEqual(applied["references_submitted"], 2)
                self.assertEqual(len(list((destination / "identity-scans").glob("*.jpg"))), 1)
                self.assertEqual(len(recovery.records(container)), 1)
                repeated = json.loads(subprocess.check_output(command + ["--apply"], text=True))
                self.assertEqual(repeated["references_submitted"], 0)
        finally:
            subprocess.run(["docker", "stop", container], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


if __name__ == "__main__":
    unittest.main()
