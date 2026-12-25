import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("dump_schema", Path(__file__).with_name("audit-ems2-dump-schema.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class DumpSchemaTests(unittest.TestCase):
    def test_columns_and_multiple_foreign_keys(self):
        source = """
CREATE TABLE `child` (
  `id` int(11) NOT NULL,
  `parent_id` bigint NOT NULL,
  KEY `idx` (`parent_id`)
) ENGINE=InnoDB;
ALTER TABLE `child`
  ADD CONSTRAINT `one` FOREIGN KEY (`parent_id`) REFERENCES `parent` (`id`) ON DELETE CASCADE,
  ADD CONSTRAINT `two` FOREIGN KEY (`id`) REFERENCES `other` (`id`) ON DELETE SET NULL ON UPDATE CASCADE;
"""
        tables, keys = audit.dump_schema(source.splitlines())
        self.assertEqual(tables, {"child": {"id": "int", "parent_id": "bigint"}})
        self.assertIn(("child", ("parent_id",), "parent", ("id",), "CASCADE", "RESTRICT"), keys)
        self.assertIn(("child", ("id",), "other", ("id",), "SET NULL", "CASCADE"), keys)

    def test_detects_missing_and_changed_relations_and_types(self):
        tables = {"child": {"id": "int", "parent_id": "bigint"}}
        keys = {("child", ("parent_id",), "parent", ("id",), "CASCADE", "RESTRICT")}
        target = {"columns": [{"table_name": "child", "column_name": "id", "data_type": "text"}],
                  "keys": [{"child": "child", "columns": ["parent_id"], "parent": "parent",
                            "parent_columns": ["id"], "on_delete": "a", "on_update": "a"}]}
        result = audit.compare(tables, keys, target)
        self.assertEqual(result["missing_columns"], ["child.parent_id"])
        self.assertEqual(result["type_differences"], [("child.id", "int", "text")])
        self.assertEqual(len(result["missing_foreign_keys"]), 1)

    def test_constraints_check_enum_values_and_index_prefixes(self):
        details, indexes = {}, set()
        tables, _ = audit.dump_schema("""CREATE TABLE `child` (
  `id` int NOT NULL,
  `status` enum('open','closed') DEFAULT NULL,
  `label` varchar(20) DEFAULT NULL
) ENGINE=InnoDB;
ALTER TABLE `child`
  ADD PRIMARY KEY (`id`),
  ADD KEY `status_label` (`status`,`label`);
""".splitlines(), details, indexes)
        target = {
            "columns": [
                {"table_name": "child", "column_name": name, "is_nullable": nullable,
                 "character_maximum_length": length, "numeric_precision": None, "numeric_scale": None,
                 "is_identity": "NO", "column_default": None}
                for name, nullable, length in [("id", "NO", None), ("status", "YES", None), ("label", "YES", 10)]
            ],
            "indexes": [{"table_name": "child", "columns": ["id"], "is_unique": True, "predicate": None}],
            "checks": [{"table_name": "child", "columns": ["status"],
                        "expression": "(status = ANY (ARRAY['open'::text]))"}],
        }
        result = audit.compare_constraints(tables, details, indexes, target)
        self.assertEqual(result["shorter_text_columns"], [("child.label", 20, 10)])
        self.assertEqual(result["enum_differences"], ["child.status"])
        self.assertEqual(result["missing_indexes"], [("child", ("status", "label"), False)])
        self.assertIsNone(audit.normalize_default("NULL::character varying", postgres=True))


if __name__ == "__main__":
    unittest.main()
