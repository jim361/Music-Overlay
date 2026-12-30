import io
import unittest

from summarize_overlay import read_samples, summarize

HEADER = "elapsed_s,working_set_mib,private_commit_mib,handles,cpu_one_core_pct\n"


def report(rows):
    return summarize(read_samples(io.StringIO(HEADER + rows)))


class ObservationTests(unittest.TestCase):
    def test_four_hour_fixture_separates_peaks_and_idle_windows(self):
        rows = ["0,20,3,110,\n"]
        for t in range(30, 14401, 30):
            values = "20,3,110,0.2" if t <= 300 else "22,4,112,0.4"
            if t == 7200:
                values = "50,10,220,80"
            rows.append(f"{t},{values}\n")
        result = report("".join(rows))
        self.assertIn("Samples: 481", result)
        self.assertNotIn("Partial log", result)
        self.assertIn("working_set_mib: median 22 | peak 50", result)
        self.assertIn("private_commit_mib: 3 -> 4", result)
        self.assertIn("handles: 110 -> 112 | delta +2.000", result)
        self.assertIn("cpu_one_core_pct: 0.2 -> 0.4", result)

    def test_short_log_and_decimal_comma(self):
        result = report('0,"20,5",3,110,\n5,21,3,110,"0,5"\n')
        self.assertIn("Partial log", result)
        self.assertIn("working_set_mib: median 20.75", result)
        self.assertIn("cpu_one_core_pct: median 0.5", result)
        self.assertNotIn("delta", result)

    def test_gap_and_sparse_window(self):
        result = report("0,20,3,110,\n30,20,3,110,0\n60,20,3,110,0\n14400,20,3,110,0\n")
        self.assertIn("Uneven sampling", result)
        self.assertIn("Too few samples", result)
        self.assertNotIn("delta", result)

    def test_missing_start(self):
        self.assertIn("Partial log", report("14370,20,3,110,0\n14400,20,3,110,0\n"))

    def test_four_hours_with_only_two_readings_does_not_look_continuous(self):
        result = report("0,20,3,110,\n14400,21,3,110,0\n")
        self.assertIn("Uneven sampling", result)
        self.assertIn("Gaps: 1 | longest: 0 to 14400 s", result)
        self.assertNotIn("delta", result)

    def test_reports_the_largest_gap_without_interpolating(self):
        rows = [f"{t},20,3,110,0\n" for t in (0, 30, 60, 180, 210, 240, 600, 630, 660)]
        result = report("".join(rows))
        self.assertIn("Gaps: 2 | longest: 240 to 600 s", result)
        self.assertIn("Samples: 9", result)
        self.assertIn("Partial log", result)

    def test_malformed_logs(self):
        for rows in (
            "",
            "0,20,3,110,\n",
            "0,20,3,110,\n0,20,3,110,0\n",
            "0,20,3,110,\n30,20,3,110,\n",
            "0,20,3,110,\n30,20,3",
            "0,20,3,110,\n30,NaN,3,110,0\n",
        ):
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                report(rows)
        with self.assertRaises(ValueError):
            read_samples(io.StringIO("other,header\n"))


if __name__ == "__main__":
    unittest.main()
