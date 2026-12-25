import unittest
from ems2_salary_links import confirmed_links


class SalaryLinkTests(unittest.TestCase):
    def setUp(self):
        self.row = dict(source_id=7, source_medic_id=None, medic_user_id=None, unit_code="alta",
                        period_start="2026-01-01", period_end="2026-01-07", medic_name="Historical",
                        total_transaksi=2, total_item=3, total_rupiah=101, bonus_40=40)
        self.other = dict(self.row, source_id=8, source_medic_id=5, medic_user_id=15,
                          period_start="2026-01-08", period_end="2026-01-14")
        self.group = dict(self.row, source_medic_id=5, medic_user_id=15)
        self.user = dict(id=5, unit_code="alta", citizen_id="QA123456")
        self.local = dict(self.user, id=15)

    def check(self, rows=None, groups=None, local=None):
        return confirmed_links(rows or [self.row, self.other], groups or [self.group],
                               [self.user], local or [self.local])

    def test_requires_separate_period_and_unique_account(self):
        self.assertEqual(self.check(), {7: 15})
        self.assertEqual(self.check(rows=[self.row]), {})
        self.assertEqual(self.check(local=[dict(self.local, citizen_id="QA123457")]), {})
        self.assertEqual(self.check(local=[self.local, dict(self.local, id=16)]), {})
        self.assertEqual(self.check(local=[dict(self.local, unit_code="roxwood")]), {})
        self.assertEqual(self.check(rows=[self.row, self.other, dict(self.row, source_id=9)]), {})

    def test_rejects_conflicting_or_incomplete_evidence(self):
        for field, value in [("total_item", 4), ("total_transaksi", 3), ("total_rupiah", 99),
                             ("medic_name", "Other"), ("medic_user_id", None), ("source_medic_id", 8)]:
            self.assertEqual(self.check(groups=[dict(self.group, **{field: value})]), {})
        self.assertEqual(self.check(groups=[self.group, dict(self.group, source_medic_id=9, medic_name="Other")]), {})
        self.assertEqual(self.check(rows=[self.row, self.other, dict(self.other, source_id=10, source_medic_id=6)]), {})
        self.assertEqual(self.check(rows=[dict(self.row, bonus_40=0), self.other]), {})
