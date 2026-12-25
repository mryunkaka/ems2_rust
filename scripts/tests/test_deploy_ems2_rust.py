import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch, MagicMock

spec = importlib.util.spec_from_file_location("deploy_ems2", Path(__file__).parents[1] / "deploy-ems2-rust.py")
deploy = importlib.util.module_from_spec(spec)
spec.loader.exec_module(deploy)


class DeploymentTests(unittest.TestCase):
    def run_deploy(self, failure=None):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            status = root / "monitor/status.json"
            commands = []

            def run(command, **kwargs):
                if command[0] == "git":
                    return MagicMock(returncode=0, stdout="revision")
                commands.append(command)
                return MagicMock(returncode=1 if failure == command[0] else 0)

            with patch.object(deploy, "DIRECTORY", status.parent), patch.object(deploy, "STATUS", status), \
                    patch.object(deploy.subprocess, "run", side_effect=run), patch.object(deploy, "health", return_value=True):
                result = deploy.main()
                return result, json.loads(status.read_text()), commands

    def test_success_records_all_stages(self):
        result, state, commands = self.run_deploy()
        self.assertEqual(result, 0)
        self.assertEqual(state["result"], "success")
        self.assertEqual([c[0] for c in commands], ["npm", "cargo", "target/release/ems2-rust", "systemctl"])
        self.assertEqual(state["events"][-1]["result"], "success")

    def test_failure_stops_before_migration_and_restart(self):
        result, state, commands = self.run_deploy("cargo")
        self.assertNotEqual(result, 0)
        self.assertEqual(state["result"], "failed")
        self.assertEqual([c[0] for c in commands], ["npm", "cargo"])


if __name__ == "__main__":
    unittest.main()
