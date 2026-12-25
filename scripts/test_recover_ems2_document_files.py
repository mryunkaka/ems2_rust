import hashlib
import importlib.util
import io
from pathlib import Path
import tempfile
import unittest
import zipfile

spec = importlib.util.spec_from_file_location("document_recovery", Path(__file__).with_name("recover-ems2-document-files.py"))
recovery = importlib.util.module_from_spec(spec)
spec.loader.exec_module(recovery)


class Response:
    def __init__(self, body=b"document", status=200):
        self.body = body
        self.status_code = status
        self.headers = {"Content-Type": "application/octet-stream"}

    def __enter__(self):
        return self

    def __exit__(self, *_):
        return False

    def iter_content(self, _):
        yield self.body


class Session:
    def __init__(self, response):
        self.response = response

    def get(self, *args, **kwargs):
        return self.response


class RecoveryTests(unittest.TestCase):
    def test_rejects_unsafe_paths(self):
        for path in ("../file", "storage/documents/../file", "storage/documents//file",
                     "storage/documents/evil\\file", "/storage/documents/file"):
            self.assertIsNone(recovery.document_path(path))

    def test_dry_run_and_verified_atomic_write(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            row = {"path": "storage/documents/test.txt", "hash": hashlib.sha256(b"document").hexdigest()}
            session = Session(Response())
            self.assertEqual(recovery.recover(session, row, root, False), "recoverable")
            self.assertFalse((root / "documents/test.txt").exists())
            self.assertEqual(recovery.recover(session, row, root, True), "recovered")
            self.assertEqual((root / "documents/test.txt").read_bytes(), b"document")
            self.assertEqual(recovery.recover(Session(Response(b"changed")), row, root, True), "already_present")

    def test_bad_hash_and_missing_source_are_not_written(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            row = {"path": "storage/documents/test.txt", "hash": "0" * 64}
            self.assertEqual(recovery.recover(Session(Response()), row, root, True), "hash_mismatch")
            self.assertEqual(recovery.recover(Session(Response(status=404)), row, root, True), "http_404")
            self.assertEqual(recovery.recover(Session(Response(status=302)), row, root, True), "session_expired")
            self.assertEqual(recovery.recover(Session(Response(status=401)), row, root, True), "session_expired")
            self.assertFalse((root / "documents/test.txt").exists())

    def test_existing_file_hash_is_checked_and_mismatch_is_preserved(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            file = root / "documents/test.txt"
            file.parent.mkdir()
            file.write_bytes(b"changed")
            row = {"path": "storage/documents/test.txt", "hash": hashlib.sha256(b"original").hexdigest()}
            self.assertEqual(recovery.local_status(row, root), "hash_mismatch")
            self.assertEqual(recovery.recover(None, row, root, True), "hash_mismatch")
            self.assertEqual(file.read_bytes(), b"changed")
            row["hash"] = hashlib.sha256(b"changed").hexdigest()
            self.assertEqual(recovery.local_status(row, root), "verified")
            row["hash"] = None
            self.assertEqual(recovery.local_status(row, root), "present_without_hash")

    def test_backup_recovery_checks_content_and_preserves_source(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory).resolve()
            source = base / "backup"
            target = base / "target"
            file = source / "storage/documents/test.pdf"
            file.parent.mkdir(parents=True)
            file.write_bytes(b"%PDF-1.7\nexample")
            row = {"path": "storage/documents/test.pdf", "hash": hashlib.sha256(file.read_bytes()).hexdigest()}
            self.assertEqual(recovery.recover(None, row, target, False, source), "recoverable")
            self.assertFalse(target.exists())
            self.assertEqual(recovery.recover(None, row, target, True, source), "recovered")
            self.assertEqual((target / "documents/test.pdf").read_bytes(), file.read_bytes())
            self.assertEqual(recovery.recover(None, row, target, True, source), "already_present")
            file.write_bytes(b"<html>error</html>")
            self.assertEqual(recovery.recover(None, row, base / "other", True, source), "invalid_content")

    def test_backup_rejects_symlink_escape(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory).resolve()
            source = base / "backup"
            folder = source / "storage/documents"
            folder.mkdir(parents=True)
            outside = base / "private.txt"
            outside.write_text("private")
            (folder / "test.txt").symlink_to(outside)
            row = {"path": "storage/documents/test.txt"}
            self.assertEqual(recovery.recover(None, row, base / "target", True, source), "invalid_path")

    def test_office_files_require_matching_archive_contents(self):
        buffer = io.BytesIO()
        with zipfile.ZipFile(buffer, "w") as archive:
            archive.writestr("word/document.xml", "<document/>")
        self.assertTrue(recovery.valid_content(buffer.getvalue(), ".docx"))
        self.assertFalse(recovery.valid_content(buffer.getvalue(), ".xlsx"))
        self.assertFalse(recovery.valid_content(b"<html>error</html>", ".pdf"))
        self.assertFalse(recovery.valid_content(b"\xff\x00", ".txt"))


if __name__ == "__main__":
    unittest.main()
