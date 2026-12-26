"""Check how the order file is derived, without building or starting anything."""
from pathlib import Path
import runpy
import unittest

order = runpy.run_path(str(Path(__file__).with_name('order-file.py')))

PROFILE = '''Counters:
  rspad_gpui.0123456789abcdef-cgu.03;_ZN4core3ptr13drop_in_place17h0123456789abcdefE:
    Hash: 0x05c21930833ae697
    Counters: 3
    Block counts: [0, 2, 0]
  _ZN4gpui3app3App3run17hfedcba9876543210E:
    Hash: 0x09b7820837a80440
    Counters: 2
    Block counts: [7, 1]
  _ZN4gpui3app3App5never17h1111111111111111E:
    Hash: 0x00424e57c6707adf
    Counters: 2
    Block counts: [0, 0]
  _ZN4gpui5entry17h2222222222222222E:
    Hash: 0x01e049588fc3534d
    Counters: 1
    Block counts: []
Instrumentation level: IR  entry_first = 0  instrument_loop_entries = 0
Functions shown: 4
Total functions: 4
Maximum function count: 7
'''


class Counts(unittest.TestCase):
    def test_only_functions_that_ran_with_the_name_the_linker_uses(self):
        self.assertEqual(order['ran'](PROFILE), {
            '__ZN4core3ptr13drop_in_place17h0123456789abcdefE': 2,
            '__ZN4gpui3app3App3run17hfedcba9876543210E': 7,
        })

    def test_same_name_in_two_files_keeps_the_larger_count(self):
        twice = PROFILE.replace('rspad_gpui.0123456789abcdef-cgu.03;', 'other-cgu.1;') + PROFILE
        name = '__ZN4core3ptr13drop_in_place17h0123456789abcdefE'
        self.assertEqual(order['ran'](twice.replace('[0, 2, 0]', '[0, 9, 0]', 1))[name], 9)


class Order(unittest.TestCase):
    def test_launch_first_then_busiest_and_only_known_symbols_once(self):
        launch = {'_b': 1, '_a': 5, '_gone': 9}
        use = {'_a': 100, '_c': 3, '_d': 3}
        lines = order['arrange']([launch, use], {'_a', '_b', '_c', '_d', '_unused'})
        self.assertEqual(lines, ['_a', '_b', '_c', '_d'])


class Match(unittest.TestCase):
    def test_counts_the_functions_of_the_application_itself(self):
        binary = Path('target/release/rspad-gpui')
        launch = {'__ZN10rspad_gpui6editor3Pad3new17h0000000000000001E': 1,
                  '__ZN10rspad_gpui4main17h0000000000000002E': 1,
                  '__ZN4gpui3app3App3run17h0000000000000003E': 1}
        same = set(launch)
        # Another feature set gives the application's functions other hashes.
        other = {'__ZN10rspad_gpui6editor3Pad3new17hffffffffffffffffE',
                 '__ZN4gpui3app3App3run17h0000000000000003E'}
        self.assertEqual(order['matching'](launch, binary, same), (2, 2))
        self.assertEqual(order['matching'](launch, binary, other), (0, 2))


class Layout(unittest.TestCase):
    def test_pages_touched_and_pages_needed(self):
        # Four functions of 100 bytes, one at the start of each of four pages.
        table = [(0x1000 * n, f'_f{n}') for n in range(4)]
        spread = order['spread']
        self.assertEqual(spread(table, 0, 0x4000, {'_f0', '_f3'}, 0x1000), (2, 2))
        # Side by side the same two functions share a page.
        table = [(0, '_f0'), (100, '_f3'), (200, '_f1'), (0x1000, '_f2')]
        self.assertEqual(spread(table, 0, 0x4000, {'_f0', '_f3'}, 0x1000), (1, 1))

    def test_function_across_a_page_boundary_and_last_one_up_to_the_end(self):
        table = [(0xff0, '_long'), (0x1010, '_next'), (0x3000, '_last')]
        spread = order['spread']
        self.assertEqual(spread(table, 0, 0x3800, {'_long'}, 0x1000), (2, 1))
        self.assertEqual(spread(table, 0, 0x3800, {'_last'}, 0x1000), (1, 1))
        self.assertEqual(spread(table, 0, 0x3800, set(), 0x1000), (0, 0))


if __name__ == '__main__':
    unittest.main()
