"""Check the arithmetic and the documents of the document benchmark without a window."""
import codecs
import hashlib
import json
from pathlib import Path
import runpy
import tempfile
import unittest
import xml.etree.ElementTree as xml

bench = runpy.run_path(str(Path(__file__).with_name('benchmark-open.py')))
MIB = 1 << 20


def stage(name, at, **extra):
    return {'stage': name, 'process_ms': at * 1000, 'ms': 1.0, 'extra': extra}


class Watcher(unittest.TestCase):
    # The process started 100 seconds before it finished.
    paged = [stage('opened', 1), stage('settled', 6), stage('promoted', 7), stage('settled', 100)]

    def test_every_verdict_needs_a_change_it_could_see(self):
        self.assertTrue(bench['covered'](self.paged, [1002, 1050], 1100))
        self.assertFalse(bench['covered'](self.paged, [1002], 1100))

    def test_changes_too_early_or_too_late_do_not_count(self):
        self.assertFalse(bench['covered'](self.paged, [1000.5, 1050], 1100))
        self.assertFalse(bench['covered'](self.paged, [1005, 1050], 1100))


class Closing(unittest.TestCase):
    def rounds(self, freed, growth=0):
        return [[50 * MIB, 100 * MIB + i * growth, (100 - freed) * MIB + i * growth]
                for i in range(12)]

    def test_a_kept_document_fails(self):
        self.assertTrue(bench['released'](self.rounds(60)))
        self.assertFalse(bench['released'](self.rounds(10)))

    def test_growth_fails(self):
        self.assertTrue(bench['released'](self.rounds(60, MIB // 2)))
        self.assertFalse(bench['released'](self.rounds(60, 2 * MIB)))


class Verdicts(unittest.TestCase):
    def problem(self, control=False, current=True, clean=True, **extra):
        settled = stage('settled', 2, **{'warning': None} | extra)
        return bench['problem']([stage('undone', 1, clean=clean), settled], control, current)

    def test_a_good_run_passes(self):
        self.assertIsNone(self.problem())
        self.assertIsNone(self.problem(control=True, warning='changed'))

    def test_an_older_build_may_have_the_old_faults(self):
        for fault in ({'warning': 'changed'}, {'clean': False}):
            self.assertIsNotNone(self.problem(**fault))
            self.assertIsNone(self.problem(current=False, **fault))

    def test_every_build_must_keep_the_document(self):
        for fault in ({'control': True}, {'described': False}, {'restored': False}):
            self.assertIsNotNone(self.problem(current=False, **fault))


class Rows(unittest.TestCase):
    def test_names_and_percentiles(self):
        keys = [[n * 1000, n * 2000, n * 10] for n in range(1, 21)]
        row = bench['flatten']([stage('opened', 1, paged=True), stage('promoted', 2),
                                stage('typed', 3, keys_us=keys, renders=20),
                                stage('undone', 4, clean=False)])
        self.assertTrue(row['paged'])
        self.assertEqual(row['full_promoted.ms'], 1)
        self.assertEqual(row['full_typed.dispatch_p50_ms'], 10.5)
        self.assertEqual(row['full_typed.dispatch_p95_ms'], 19)
        self.assertEqual(row['full_typed.callback_p95_ms'], 38)
        self.assertIs(row['full_undone.clean'], False)

    def test_table(self):
        rows = [{'variant': 'baseline', 'a.peak_rss': n * MIB, 'a.clean': n > 1}
                for n in (1, 2, 6)]
        text = bench['report']['table'](rows, 'variant', ['baseline', 'candidate'],
                                        bench['measured'](rows))
        self.assertIn('| a.peak_rss (MiB) | 2.00 | 6.00 | 1.00 | 6.00 |  |  |  |  |', text)
        self.assertIn('| a.clean | 2/3 |', text)


class Documents(unittest.TestCase):
    def make(self, name, mib, text=None):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / name
            bench['write_fixture'](path, mib, text)
            return path.read_bytes()

    def test_sizes_on_both_sides_of_a_limit(self):
        for mib in (.001, .5, 1, 9.99):
            self.assertEqual(len(self.make('a.log', mib)), int(mib * MIB))
        for text in bench['TEXTS']:
            size = len(self.make('a.log', .1, text))
            self.assertTrue(.099 * MIB < size <= .1 * MIB, text)

    def test_encodings_and_line_ends(self):
        self.assertTrue(self.make('a.log', .01, 'utf-16').decode('utf-16').endswith('dog\n'))
        self.assertNotIn(b'\n', self.make('a.log', .01, 'cr'))
        self.assertNotIn(b'\n', self.make('a.log', .01, 'long'))

    def test_saved_ranges(self):
        for text, encoding in ((None, 'utf-8'), ('utf-16', 'utf-16-le')):
            mark = codecs.BOM_UTF16_LE if text else b''
            with tempfile.NamedTemporaryFile() as f:
                f.write(mark + 'abc'.encode(encoding))
                f.flush()
                self.assertEqual(bench['ranges_digest'](Path(f.name), text),
                                 hashlib.sha256(mark + 'zabcw'.encode(encoding)).hexdigest())

    def test_languages_are_valid(self):
        self.assertGreater(len(json.loads(self.make('a.json', .1))), 1000)
        self.assertGreater(len(xml.fromstring(self.make('a.xml', .1))), 900)
        for name in bench['SOURCES']:
            self.assertGreaterEqual(len(self.make(f'a.{name}', .1)), int(.1 * MIB), name)


if __name__ == '__main__':
    unittest.main()
