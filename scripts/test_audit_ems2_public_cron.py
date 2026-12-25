import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("public_cron_audit", Path(__file__).with_name("audit-ems2-public-cron.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class PublicCronAuditTests(unittest.TestCase):
    def fixture(self, base):
        source, root = base / "source", base / "target"
        for folder in (source / "public", source / "cron", root / "src/routes", root / "deploy"):
            folder.mkdir(parents=True)
        for name in audit.PUBLIC.keys() | audit.PUBLIC_HELPERS:
            (source / "public" / name).touch()
        for name in audit.CRON.keys() | audit.EXCLUDED_CRON.keys():
            (source / "cron" / name).touch()
        routes = [f'route.{method.lower()}("/public/{name}", handler);'
                  for name, methods in audit.PUBLIC.items() for method in methods]
        (root / "src/routes/web.rs").write_text("\n".join(routes))
        for unit, command in audit.COMMANDS.items():
            (root / "deploy" / f"ems2-rust-{unit}.service").write_text(f"ExecStart=/app {command}\n")
            (root / "deploy" / f"ems2-rust-{unit}.timer").touch()
        return source, root

    def test_complete_inventory(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, root = self.fixture(Path(tmp))
            errors, units = audit.audit(source, root)
            self.assertEqual(errors, [])
            self.assertEqual(set(units), set(audit.COMMANDS))

    def test_detects_new_files_missing_methods_and_wrong_commands(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, root = self.fixture(Path(tmp))
            (source / "public/new.php").touch()
            (source / "cron/new.php").touch()
            (root / "src/routes/web.rs").write_text('route.get("/public/index.php", handler);')
            (root / "deploy/ems2-rust-birthday.service").write_text("ExecStart=/app wrong\n")
            errors, _ = audit.audit(source, root)
            self.assertIn("Unclassified public file: new.php", errors)
            self.assertIn("Unclassified cron: new.php", errors)
            self.assertIn("Missing route: POST /public/index.php", errors)
            self.assertIn("Unexpected ExecStart: ems2-rust-birthday.service", errors)


if __name__ == "__main__":
    unittest.main()
