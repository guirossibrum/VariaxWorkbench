"""Reproducibility and active-coverage checks for the #33 expansion."""

from collections import Counter, defaultdict
from dataclasses import replace
import struct
import unittest

from host_wide_corpus import BODY, ENABLE1, ENABLE2, PHASE, PICKUP1, PICKUP2, PICKUPS, SERIES, TAPER, TUNING, TWELVE
from host_wide_expansion import (
    NAMED_OFFSETS, TUNING_BODIES, WIRING_BODIES, expansion_cases, expansion_manifest, smoke_cases,
)
from host_wide_pilot import DETUNE, MIX, TUNING_SHIFTS, active_key, corpus_sha256, pinned_baseline, settings_key


class HostWideExpansionTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.baseline, cls.reference = pinned_baseline()
        cls.expansion = expansion_cases(cls.baseline)
        cls.manifest = expansion_manifest(cls.baseline, cls.expansion)

    def test_exact_and_active_case_counts_and_reproducibility(self):
        self.assertEqual(self.manifest['baseline_sha256'], self.reference['corpus_sha256'])
        self.assertEqual(self.manifest['baseline_executions'], 2329)
        self.assertEqual(self.manifest['baseline_distinct_settings'], 2322)
        self.assertEqual(self.manifest['ordered_executions'], 11617)
        self.assertEqual(self.manifest['combined_distinct_settings'], 11610)
        self.assertEqual(self.manifest['combined_distinct_active_keys']
                         - self.manifest['baseline_distinct_active_keys'], 9288)
        self.assertEqual(self.manifest['expansion_sha256'], corpus_sha256(expansion_cases(self.baseline)))
        full = self.baseline + self.expansion
        self.assertEqual(self.manifest['ordered_sha256'], corpus_sha256(full))
        self.assertEqual(len({settings_key(case) for case in full}), 11610)

    def test_all_wiring_bodies_and_pickups_in_both_slots(self):
        baseline_pairs = {(p[BODY], p[PICKUP1], p[PICKUP2]) for case in self.baseline
                          if (p := case.parameters)[ENABLE1] and p[ENABLE2]}
        by_body = defaultdict(list)
        by_pair = defaultdict(set)
        for case in self.expansion:
            if case.group == 'wiring':
                p = case.parameters
                self.assertTrue(p[ENABLE1] and p[ENABLE2])
                pair = (p[BODY], p[PICKUP1], p[PICKUP2])
                self.assertNotIn(pair, baseline_pairs)
                by_body[p[BODY]].append(p)
                by_pair[pair].add((p[SERIES], p[PHASE]))
        self.assertEqual(set(by_body), set(WIRING_BODIES))
        self.assertEqual(len(by_pair), 20 * 70)
        self.assertTrue(all(modes == {(0, 0), (0, 1), (1, 0), (1, 1)} for modes in by_pair.values()))
        for body, rows in by_body.items():
            with self.subTest(body=body):
                self.assertEqual(len(rows), 280)
                self.assertEqual({p[PICKUP1] for p in rows}, set(PICKUPS))
                self.assertEqual({p[PICKUP2] for p in rows}, set(PICKUPS))

    def test_tuning_and_predicate_strata(self):
        groups = self.manifest['groups']
        self.assertEqual(groups['twelve-string']['by_body'], {f'{body:08x}': 576 for body in TWELVE})
        self.assertEqual(groups['alternate-tuning']['by_body'], {f'{body:08x}': 120 for body in TUNING_BODIES})
        twelve_profiles = defaultdict(set)
        boundaries = defaultdict(set)
        for case in self.expansion:
            p = case.parameters
            if case.group == 'twelve-string':
                self.assertEqual(p[TUNING], 1)
                twelve_profiles[p[BODY]].add(tuple(p[field] for field in (*DETUNE, *MIX)))
            if case.group == 'alternate-tuning':
                self.assertEqual(p[TUNING], 1)
                offsets = tuple(p[field] for field in TUNING_SHIFTS)
                self.assertTrue(all(-12 <= value <= 12 for value in offsets))
            if case.group == 'predicate':
                volume, tone = (struct.unpack('>f', p[key].to_bytes(4, 'big'))[0]
                                for key in (262144, 262146))
                boundaries[(p[PICKUP1], p[PICKUP2], p[SERIES], p[PHASE])].add(round(volume - tone, 3))
        self.assertEqual({body: len(profiles) for body, profiles in twelve_profiles.items()},
                         dict.fromkeys(TWELVE, 576))
        self.assertEqual(groups['predicate']['new_active'], 1000)
        self.assertEqual(len(boundaries), 8)
        self.assertTrue(all(values == {0.0, 0.099, -0.099, 0.101, -0.101} for values in boundaries.values()))

    def test_named_tunings_use_low_to_high_offsets_on_every_body(self):
        expected = {
            'Drop D': (-2, 0, 0, 0, 0, 0),
            'Open G': (-2, -2, 0, 0, 0, -2),
            'Open D': (-2, 0, 0, -1, -2, -2),
            'DADGAD': (-2, 0, 0, 0, -2, -2),
        }
        offsets_by_body = defaultdict(set)
        for case in self.expansion:
            if case.group == 'alternate-tuning':
                params = case.parameters
                offsets_by_body[params[BODY]].add(tuple(params[field] for field in TUNING_SHIFTS))
        self.assertEqual(NAMED_OFFSETS.keys(), expected.keys())
        for name, offsets in expected.items():
            with self.subTest(tuning=name):
                self.assertEqual(NAMED_OFFSETS[name], offsets)
            for body in TUNING_BODIES:
                with self.subTest(tuning=name, body=body):
                    self.assertTrue(offsets in offsets_by_body[body], f'missing stored offsets {offsets}')

    def test_renames_and_dormant_only_changes_fail_the_quota(self):
        anchor = self.baseline[0]
        renamed = replace(anchor, group='wiring', name='Different name')
        dormant = replace(renamed, parameters=anchor.parameters | {TAPER: 1})
        self.assertNotEqual(settings_key(dormant), settings_key(anchor))
        self.assertEqual(active_key(dormant), active_key(anchor))
        for invalid in (renamed, dormant):
            with self.assertRaisesRegex(ValueError, 'duplicate or dormant-only'):
                expansion_manifest(self.baseline, [invalid, *self.expansion[1:]])

    def test_smoke_spans_all_strata_in_expansion_order(self):
        selected = smoke_cases(self.baseline, self.expansion)
        self.assertEqual(selected[:4], self.baseline[:4])
        self.assertEqual(Counter(case.group for case in selected[4:]),
                         {'wiring': 8, 'twelve-string': 8, 'alternate-tuning': 8, 'predicate': 8})
        names = [case.name for case in selected[4:]]
        self.assertEqual(names, sorted(set(names)))
        self.assertEqual(self.manifest['smoke_sha256'], corpus_sha256(selected))


if __name__ == '__main__':
    unittest.main()
