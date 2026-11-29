#!/usr/bin/env python3
"""Tests for Werkzeuge/check-roadmap.py: python3 Werkzeuge/test_check_roadmap.py"""
import importlib.util, os, unittest

spec = importlib.util.spec_from_file_location("cr", os.path.join(os.path.dirname(os.path.abspath(__file__)), "check-roadmap.py"))
cr = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cr)

HEAD = "| ID | Priority | Area | Item | Status |\n| --- | --- | --- | --- | --- |\n"
GOOD = "Last reviewed: 2026-11-19\n\n" + HEAD + (
    "| SP-001 | 1 | Playback | Smooth. | in progress |\n"
    "| SP-002 | 1 | Library | Old. | done |\n"
    "| SP-003 | 2 | Home | New. | planned |\n")


def rows(*r):
    return "Last reviewed: 2026-11-19\n\n" + HEAD + "".join(r)


class Roadmap(unittest.TestCase):
    def test_good_table_passes(self):
        self.assertEqual(cr.check(GOOD), [])

    def test_duplicate_id(self):
        self.assertTrue(any("duplicate" in p for p in cr.check(rows("| SP-001 | 1 | Library | A. | done |\n", "| SP-001 | 1 | Library | B. | done |\n"))))

    def test_a_new_id_may_sit_above_older_ones_of_a_lower_priority(self):
        self.assertEqual(cr.check(rows("| SP-002 | 1 | Library | A. | done |\n", "| SP-001 | 2 | Library | B. | done |\n")), [])

    def test_priority_range(self):
        self.assertTrue(cr.check(rows("| SP-001 | 8 | Library | A. | done |\n")))
        self.assertTrue(cr.check(rows("| SP-001 | 0 | Library | A. | done |\n")))

    def test_unknown_area_and_status(self):
        self.assertTrue(any("area" in p for p in cr.check(rows("| SP-001 | 1 | Nowhere | A. | done |\n"))))
        self.assertTrue(any("status" in p for p in cr.check(rows("| SP-001 | 1 | Library | A. | maybe |\n"))))

    def test_links_and_breaks_in_cells(self):
        self.assertTrue(cr.check(rows("| SP-001 | 1 | Library | See [x](y). | done |\n")))
        self.assertTrue(cr.check(rows("| SP-001 | 1 | Library | See https://x.y | done |\n")))
        self.assertTrue(cr.check(rows("| SP-001 | 1 | Library | one<br>two | done |\n")))

    def test_done_must_be_last_in_group(self):
        self.assertTrue(any("order" in p for p in cr.check(rows("| SP-001 | 1 | Library | A. | done |\n", "| SP-002 | 1 | Library | B. | planned |\n"))))

    def test_priority_order(self):
        self.assertTrue(any("order" in p for p in cr.check(rows("| SP-001 | 2 | Library | A. | done |\n", "| SP-002 | 1 | Library | B. | done |\n"))))

    def test_review_date(self):
        self.assertTrue(any("Last reviewed" in p for p in cr.check(GOOD.replace("Last reviewed: 2026-11-19\n", ""))))
        self.assertTrue(any("real date" in p for p in cr.check(GOOD.replace("2026-11-19", "2026-13-40"))))

    def test_wrong_cell_count(self):
        self.assertTrue(any("cells" in p for p in cr.check(rows("| SP-001 | 1 | Library | a | b | done |\n"))))

    def test_second_table(self):
        self.assertTrue(any("one block" in p for p in cr.check(GOOD + "\ntext\n\n" + HEAD)))

    def test_header(self):
        self.assertTrue(any("header" in p for p in cr.check(GOOD.replace("| Item |", "| Thing |"))))


if __name__ == "__main__":
    unittest.main()
