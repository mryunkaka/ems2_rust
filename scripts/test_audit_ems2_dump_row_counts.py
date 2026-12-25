import importlib.util
from pathlib import Path
import unittest


spec = importlib.util.spec_from_file_location("dump_counts", Path(__file__).with_name("audit-ems2-dump-row-counts.py"))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class DumpCountsTest(unittest.TestCase):
    def test_ignores_sql_punctuation_in_strings(self):
        lines = [
            "-- INSERT INTO ignored\n",
            "INSERT INTO \x60items\x60 (\x60id\x60,\x60value\x60) VALUES (1,'a; (b), ''c'''),\n",
            "(2,'escaped \\' quote'),(3,NULL);\n",
            "INSERT INTO \x60items\x60 VALUES (4,\"x;y\");\n",
            "INSERT INTO \x60other\x60 VALUES (1,func(2,3));\n",
        ]
        self.assertEqual(module.dump_counts(lines), {"items": 4, "other": 1})

    def test_multiline_string_and_insert_header(self):
        lines = ["INSERT INTO \x60a\x60 (\x60v\x60)\n", "VALUES ('line one;\n", "line two'),('last');\n"]
        self.assertEqual(module.dump_counts(lines), {"a": 2})

    def test_rejects_truncated_insert(self):
        with self.assertRaises(ValueError):
            module.dump_counts(["INSERT INTO \x60a\x60 VALUES (1,'unfinished\n"])


if __name__ == "__main__":
    unittest.main()
