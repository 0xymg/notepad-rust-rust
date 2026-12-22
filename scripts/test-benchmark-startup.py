"""Check the startup measurement contract without opening a macOS window."""
from pathlib import Path
import runpy
import tempfile
import unittest

benchmark = runpy.run_path(str(Path(__file__).with_name("benchmark-startup.py")))
sample = benchmark["sample"]


class LayoutProbe(unittest.TestCase):
    def test_only_valid_layout_inside_input_interval(self):
        row = dict(frame_callback_ms=170, key_start_ms=200)
        parse = benchmark['layout_ms']
        line = 'nrr layout_probe_us=15001 valid=true'
        self.assertEqual(parse('log\n' + line + '\n', row), 15.001)
        for log in ('', line + '\n' + line, line.replace('true', 'false'),
                    line.replace('15001', '-1'), line.replace('15001', '30001')):
            with self.assertRaises(ValueError):
                parse(log, row)

    def test_pairs_include_lookup_and_time_until_input(self):
        base = dict(run=1, width=1000, variant='baseline', focus=True, os_active=True,
                    run_ms=100, frame_callback_ms=140, dispatch_ms=4, key_frame_ms=16,
                    key_start_ms=190, layout_ms=0)
        candidate = dict(base, variant='candidate', frame_callback_ms=120, layout_ms=20)
        result = benchmark['paired_results']([base, candidate])
        self.assertEqual(result['layout_ms'], (20, 0, 1))
        self.assertEqual(result['layout_and_dispatch_ms'], (20, 0, 1))
        self.assertEqual(result['layout_and_key_frame_ms'], (20, 0, 1))
        self.assertEqual(result['input_wait_ms'], (20, 0, 1))
        self.assertEqual(result['start_to_edit_callback_ms'], (0, 0, 1))
        del candidate['layout_ms']
        with self.assertRaisesRegex(ValueError, 'keyboard layout'):
            benchmark['paired_results']([base, candidate])


class LaunchOrder(unittest.TestCase):
    def test_render_counts_distinguish_removing_a_draw_from_moving_it(self):
        base = dict(run=1, width=1000, variant='baseline', focus=True, os_active=True,
                    run_ms=100, frame_callback_ms=140, dispatch_ms=4, key_frame_ms=16,
                    key_start_ms=190, renders_before_key=3, renders_in_dispatch=1,
                    renders_during_key_frame=2)
        candidate = dict(base, variant='candidate', renders_before_key=4,
                         renders_in_dispatch=0, renders_during_key_frame=1)
        compare = benchmark['paired_results']
        result = compare([base, candidate], 1000)
        self.assertEqual(result['renders_in_dispatch'], (-1, 1, 1))
        self.assertEqual(result['renders_before_key'], (1, 0, 1))
        self.assertEqual(result['renders_through_key_frame'], (0, 0, 1))
        candidate['renders_before_key'] = 3
        self.assertEqual(compare([base, candidate], 1000)['renders_through_key_frame'], (-1, 1, 1))
        del candidate['renders_in_dispatch']
        self.assertNotIn('renders_through_key_frame', compare([base, candidate], 1000))

    def test_combined_summary_matches_by_width_and_round(self):
        def row(width, variant, ms, active=True):
            return dict(width=width, run=1, variant=variant, focus=True, os_active=active,
                        run_ms=100, frame_callback_ms=140, dispatch_ms=ms, key_frame_ms=16,
                        key_start_ms=190)
        rows = [row(1000, 'baseline', 4), row(440, 'candidate', 10),
                row(440, 'baseline', 6), row(1000, 'candidate', 2)]
        compare = benchmark['paired_results']
        self.assertEqual(compare(rows)['dispatch_ms'], (1, 1, 2))
        with self.assertRaisesRegex(ValueError, 'Unmatched'):
            compare(rows[:2])
        rows[1]['os_active'] = False
        self.assertEqual(compare(rows)['dispatch_ms'], (-2, 1, 1))
        self.assertEqual(compare(rows, 440), {})

    def test_only_matched_foreground_pairs_contribute(self):
        def row(run, variant, t, active=True):
            return dict(width=440, run=run, variant=variant, focus=True, os_active=active,
                        run_ms=t-10, frame_callback_ms=t, dispatch_ms=2, key_frame_ms=12,
                        key_start_ms=t+40)
        rows = [row(1, 'baseline', 150), row(1, 'candidate', 100),
                row(2, 'candidate', 500, False), row(2, 'baseline', 120)]
        result = benchmark['paired_results'](rows, 440)
        self.assertEqual(result['frame_callback_ms'], (-50, 1, 1))
        self.assertEqual(result['after_run_to_frame_ms'], (0, 0, 1))
        self.assertEqual(result['start_to_edit_callback_ms'], (-50, 1, 1))
        with self.assertRaisesRegex(ValueError, 'Unmatched'):
            benchmark['paired_results'](rows[:-1], 440)
        with self.assertRaisesRegex(ValueError, 'Duplicate'):
            benchmark['paired_results'](rows + rows, 440)
        with self.assertRaisesRegex(ValueError, 'frame scheduling'):
            benchmark['paired_results']([dict(rows[0], forced_refresh=True),
                                          dict(rows[1], forced_refresh=False)], 440)

    def test_menu_time_is_part_of_the_key_interval(self):
        base = dict(run=1, width=440, variant='baseline', focus=True, os_active=True,
                    run_ms=100, frame_callback_ms=140, dispatch_ms=2, key_frame_ms=30,
                    key_start_ms=190, native_menu_during_key_ms=10, native_menu_ms=10)
        candidate = dict(base, variant='candidate', native_menu_during_key_ms=4,
                         key_start_ms=196)
        compare = benchmark['paired_results']
        result = compare([base, candidate], 440)
        self.assertEqual(result['native_menu_during_key_ms'], (-6, 1, 1))
        self.assertEqual(result['native_menu_ms'], (0, 0, 1))
        self.assertEqual(result['key_start_ms'], (6, 0, 1))
        self.assertEqual(result['key_frame_ms'], (0, 0, 1))
        del candidate['native_menu_during_key_ms']
        self.assertNotIn('native_menu_during_key_ms', compare([base, candidate], 440))

    def test_matched_pairs_alternate_builds_and_balance_widths(self):
        order = list(benchmark["launch_order"](6))
        self.assertEqual(len(order), 24)
        first_widths = []
        for i in range(6):
            batch = order[i*4:i*4+4]
            first_widths.append(batch[0][0])
            self.assertEqual({row[2] for row in batch}, {i+1})
            self.assertEqual({row[0] for row in batch}, {440, 1000})
            for a, b in (batch[:2], batch[2:]):
                self.assertEqual(a[0], b[0])
                self.assertEqual({a[1], b[1]}, {"baseline", "candidate"})
        self.assertEqual(first_widths.count(440), 3)
        for width in (440, 1000):
            starts = [variant for w, variant, _ in order[::2] if w == width]
            self.assertEqual(starts.count("baseline"), 3)
            self.assertTrue(all(a != b for a, b in zip(starts, starts[1:])))


class StartupSamples(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        (self.folder / "stages.tsv").write_text("1000\t2000\t3000\n")
        (self.folder / "init.tsv").write_text("4000\ttrue\n")
        (self.folder / "frames.tsv").write_text("5000\ttrue\n")
        self.input = self.folder / "first-input.tsv"
        self.input.write_text("5100\t25\t8500\ttrue\n")

    def test_times_are_milliseconds(self):
        row = sample(self.folder)
        self.assertEqual(row["key_start_ms"], 5.1)
        self.assertEqual(row["dispatch_ms"], 0.025)
        self.assertEqual(row["key_frame_ms"], 8.5)
        self.assertTrue(row["os_active"])

    def test_foreground_state_is_separate_from_focus(self):
        self.input.write_text("5100\t25\t8500\tfalse\n")
        row = sample(self.folder)
        self.assertFalse(row["os_active"])
        self.assertTrue(row["focus"])

    def test_missing_focus_fails(self):
        (self.folder / "frames.tsv").write_text("5000\tfalse\n")
        with self.assertRaisesRegex(ValueError, "focus"):
            sample(self.folder)

    def test_menu_work_and_synchronous_renders_are_separate(self):
        (self.folder / "ui-work.tsv").write_text("3 1 2 2 4100 3000\n")
        row = sample(self.folder)
        self.assertTrue(row["forced_refresh"])
        self.assertEqual(row["native_menu_during_key_ms"], 3.0)
        self.assertEqual(row["native_menu_ms"], 4.1)
        self.assertEqual(row["renders_in_dispatch"], 1)
        self.assertEqual(row["renders_during_key_frame"], 2)

    def test_normal_frame_scheduling(self):
        counters = self.folder / "ui-work.tsv"
        counters.write_text("2 0 1 1 3000 0 natural 2\n")
        row = sample(self.folder)
        self.assertFalse(row["forced_refresh"])
        self.assertEqual(row["focus_wait_frames"], 2)
        self.assertEqual(row["renders_in_dispatch"], 0)
        self.assertEqual(row["native_menu_during_key_ms"], 0)
        counters.write_text("2 0 1 1 3000 0 natural 31\n")
        with self.assertRaisesRegex(ValueError, "focus wait"):
            sample(self.folder)

    def test_invalid_work_counters_fail(self):
        for line in ("3 2 1 0 0 0", "3 0 1 1 100 101", "3 0 1 1 8800 8600"):
            with self.subTest(line=line), self.assertRaises(ValueError):
                (self.folder / "ui-work.tsv").write_text(line)
                sample(self.folder)

    def test_reject_incomplete_or_impossible_input(self):
        for line in ("", "5100 25 8500", "5100 25 8500 unknown",
                     "4999 25 8500 true", "5100 -1 8500 true", "5100 26 25 true"):
            with self.subTest(line=line), self.assertRaises(ValueError):
                self.input.write_text(line)
                sample(self.folder)

    def test_incomplete_launch_fails(self):
        (self.folder / "init.tsv").unlink()
        with self.assertRaisesRegex(ValueError, "Incomplete launch"):
            sample(self.folder)


if __name__ == "__main__":
    unittest.main()
