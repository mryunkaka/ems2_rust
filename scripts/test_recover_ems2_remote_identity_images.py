import importlib.util
import io
from pathlib import Path
import unittest
from unittest.mock import MagicMock

from PIL import Image

spec = importlib.util.spec_from_file_location(
    "remote_identity", Path(__file__).with_name("recover-ems2-remote-identity-images.py")
)
remote = importlib.util.module_from_spec(spec)
spec.loader.exec_module(remote)


class RemoteIdentityDownloadTests(unittest.TestCase):
    def response(self, status, content_type, data):
        session = MagicMock()
        response = session.get.return_value.__enter__.return_value
        response.status_code = status
        response.headers = {"Content-Type": content_type}
        response.iter_content.return_value = [data]
        return session

    def test_accepts_verified_jpeg(self):
        buffer = io.BytesIO()
        Image.new("RGB", (8, 8)).save(buffer, format="JPEG")
        data = buffer.getvalue()
        session = self.response(200, "image/jpeg", data)
        self.assertEqual(remote.download(session, Path("storage/identity/QA/a.jpg")), (data, "recoverable"))
        self.assertFalse(session.get.call_args.kwargs["allow_redirects"])

    def test_rejects_missing_redirected_and_invalid_images(self):
        for status, mime, data, expected in [
            (404, "text/html", b"", "http_404"),
            (302, "text/html", b"", "http_302"),
            (200, "text/html", b"login", "unexpected_content"),
            (200, "image/jpeg", b"invalid", "invalid_image"),
        ]:
            with self.subTest(status=status, mime=mime):
                self.assertEqual(remote.download(self.response(status, mime, data), Path("a.jpg")), (None, expected))

    def test_rejects_oversized_response(self):
        data = b"x" * (remote.recovery.MAX_BYTES + 1)
        self.assertEqual(remote.download(self.response(200, "image/jpeg", data), Path("a.jpg")), (None, "too_large"))


if __name__ == "__main__":
    unittest.main()
