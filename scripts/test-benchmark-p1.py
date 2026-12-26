"""Verify P1 timing and completeness checks without a graphical login."""
from pathlib import Path
import runpy
import unittest
from unittest.mock import patch
import subprocess

p1 = runpy.run_path(str(Path(__file__).with_name('benchmark-p1.py')))
stages = p1['startup']['stage_times']
summarize = p1['summarize']


class Startup(unittest.TestCase):
    row = dict(run_ms=120, kit_ms=127, window_ms=169, init_ms=170, frame_callback_ms=192.3)

    def test_intervals_cover_first_callback(self):
        times = stages(self.row, '40000 45000 120100 129000 130000')['stages_ms']
        self.assertAlmostEqual(sum(times.values()), 192.3)
        self.assertEqual(times['launch'], 75)
        self.assertEqual(times['open_window'], 39)

    def test_out_of_order_or_missing(self):
        for line in ['0 0 0 0 0', '1 2 3', '1000 130000 130001 130002 130003']:
            with self.assertRaises(ValueError):
                stages(self.row, line)


class Runner(unittest.TestCase):
    def test_isolated_load_and_cleanup(self):
        homes, copies = [], []

        def fake_process(command, **kwargs):
            if command[0] == 'ditto':
                command[2].mkdir()
                return subprocess.CompletedProcess(command, 0)
            if command[0] == p1['startup']['REGISTER']:
                self.assertEqual(command[1], '-u')
                self.assertTrue(command[2].is_dir())
                copies.extend(command[2:])
                return subprocess.CompletedProcess(command, 0)
            home = Path(kwargs['env']['HOME'])
            homes.append(home)
            self.assertTrue(home.name.startswith('test-gpui-'))
            self.assertTrue(command[0].is_relative_to(home))
            self.assertTrue((home / 'narrow-window').is_file())
            self.assertEqual(command[1:], ['--probe-quit', '--probe-input', '--probe-workload'])
            fixture = home / 'scroll.txt'
            self.assertEqual(fixture.stat().st_size, 64 * 1024**2)
            with fixture.open('rb') as f:
                self.assertEqual(len(f.readline()), 64)
            (home / 'workload.json').write_text('{"complete":true}')
            return subprocess.CompletedProcess(command, 0, stderr='')

        with patch('subprocess.run', side_effect=fake_process):
            data = p1['startup']['run'](Path('NotepadRRCheck.app'), 440, None, workload=True)
        self.assertTrue(data['complete'])
        self.assertEqual(len(homes), 1)
        self.assertEqual(copies, [homes[0] / 'NotepadRRCheck.app'])
        self.assertFalse(homes[0].exists())


class Workload(unittest.TestCase):
    def setUp(self):
        self.data = dict(rss_bytes=[1 << 20] * 5, tabs_before_file=20, file_ready_us=19000,
                         typing=[[500, 8000]] * 113 + [[900, 10000]] * 7,
                         scroll=[[150, 8100, 48]] * 120)

    def test_metrics_and_budget(self):
        result = summarize(self.data)
        self.assertEqual(result['rss_mib']['empty'], 1)
        self.assertEqual(result['typing']['callback_ms'], dict(median=8, p95=10))
        self.assertEqual(result['typing']['callbacks_over_120hz_budget'], 7)
        self.assertEqual(result['scroll']['distance_px'], 5760)
        self.assertEqual(result['file_ready_ms'], 19)

    def test_callback_jitter_and_long_intervals(self):
        events = [[5, 8334]] * 118 + [[5, 12500], [5, 16667]]
        typing = summarize(dict(self.data, typing=events))['typing']
        self.assertEqual(typing['callbacks_over_120hz_budget'], 120)
        self.assertEqual(typing['callbacks_over_12_5_ms'], 1)
        self.assertEqual(typing['max_callback_ms'], 16.667)

    def test_incomplete_measurements(self):
        for changes in (dict(typing=[]), dict(scroll=[[1, 2]]*120), dict(tabs_before_file=1),
                        dict(rss_bytes=[None]*5), dict(rss_bytes=[42]*4),
                        dict(typing=[[8, 7]]*120), dict(scroll=[[0, 0, 1]]*120),
                        dict(scroll=[[1, 2, float('nan')]]*120)):
            with self.assertRaises(ValueError):
                summarize(dict(self.data, **changes))

    def test_unmoved_or_wrong_direction(self):
        for distance in (0, -48):
            with self.assertRaises(ValueError):
                summarize(dict(self.data, scroll=[[1, 2, distance]]*120))


if __name__ == '__main__':
    unittest.main()
