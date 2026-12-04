"""Offline checks for the bounded synthetic full-program pilot."""

from collections import Counter
from dataclasses import replace
import unittest

from host_wide_corpus import BODY, PHASE, SERIES, TAPER, TONE, TUNING, Case, defaults, float_bits
from host_wide_pilot import (
    TUNING_SHIFTS, active_key, corpus_bytes, inventory, pilot_cases, pinned_baseline, settings_key,
)


class HostWidePilotTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.baseline, cls.reference = pinned_baseline()
        cls.pilot = list(pilot_cases())

    def test_pinned_baseline_and_deterministic_pilot(self):
        original = corpus_bytes(self.baseline)
        combined = corpus_bytes(self.baseline + self.pilot)
        self.assertTrue(combined.startswith(original))
        self.assertEqual(corpus_bytes(self.pilot), corpus_bytes(pilot_cases()))
        self.assertEqual(len(self.pilot), 51)
        counts = inventory(self.baseline, self.pilot)
        self.assertEqual(counts['baseline_sha256'], self.reference['corpus_sha256'])
        self.assertEqual(counts['baseline_distinct_settings'], 2322)
        self.assertEqual(counts['combined_distinct_settings'], 2371)

    def test_new_strata_and_dormant_controls_are_counted_separately(self):
        counts = inventory(self.baseline, self.pilot)
        active_rows = Counter(row['group'] for row in counts['pilot_cases']
                              if row['coverage'] == 'new-active')
        self.assertEqual(active_rows, {
            'wiring': 12, 'twelve-string': 12, 'alternate-tuning': 12, 'predicate': 12,
        })
        self.assertEqual(counts['pilot_counts'], {
            'new-active': 48, 'dormant-only': 1, 'repeated-settings': 2,
        })
        wiring = [case for case in self.pilot if case.group == 'wiring']
        for body in {case.parameters[BODY] for case in wiring}:
            self.assertEqual({(case.parameters[SERIES], case.parameters[PHASE])
                              for case in wiring if case.parameters[BODY] == body},
                             {(0, 0), (0, 1), (1, 0), (1, 1)})
        self.assertEqual(counts['combined_distinct_active_keys'] - counts['baseline_distinct_active_keys'], 48)

    def test_alternate_tunings_store_named_offsets_in_low_to_high_order(self):
        expected = {
            'Drop D': (-2, 0, 0, 0, 0, 0),
            'Open G': (-2, -2, 0, 0, 0, -2),
            'DADGAD': (-2, 0, 0, 0, -2, -2),
            'Extremes': (-12, 12, -11, 11, -1, 1),
        }
        names = Counter()
        for case in self.pilot:
            if case.group == 'alternate-tuning':
                name = case.name.rsplit(' ', 1)[0].removeprefix('33 ')
                with self.subTest(case=case.name):
                    self.assertEqual(case.parameters[TUNING], 1)
                    self.assertEqual(tuple(case.parameters[field] for field in TUNING_SHIFTS),
                                     expected[name])
                names[name] += 1
        self.assertEqual(names, dict.fromkeys(expected, 3))

    def test_identity_uses_stored_bits_and_ignores_names_and_case_labels(self):
        anchor = self.baseline[0]
        renamed = replace(anchor, group='replay', name='Different name')
        self.assertNotEqual(anchor.line(), renamed.line())
        self.assertEqual(settings_key(anchor), settings_key(renamed))
        shift = TUNING_SHIFTS[0]
        signed = replace(anchor, parameters=anchor.parameters | {shift: -2})
        encoded = replace(anchor, parameters=anchor.parameters | {shift: 0xfffffffe})
        self.assertEqual(signed.line(), encoded.line())
        self.assertEqual(settings_key(signed), settings_key(encoded))

    def test_dormancy_depends_on_body_and_saved_tone(self):
        acoustic = self.baseline[0]
        changed = {TONE: float_bits(0.75), TAPER: 1}
        altered = replace(acoustic, parameters=acoustic.parameters | changed)
        self.assertNotEqual(settings_key(acoustic), settings_key(altered))
        self.assertEqual(active_key(acoustic), active_key(altered))
        electric = Case('electric', 'Electric', defaults())
        self.assertNotEqual(active_key(electric),
                            active_key(replace(electric, parameters=electric.parameters | changed)))


if __name__ == '__main__':
    unittest.main()
