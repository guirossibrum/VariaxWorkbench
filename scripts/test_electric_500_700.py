"""Offline checks for the packed-word comparison and replay evidence."""
import json
import unittest
from pathlib import Path

from verify_electric_500_700 import FACTORY_VALID_WORDS, SLOTS, summarize

ROOT = Path(__file__).resolve().parents[1]


def packed(changes):
    data = bytearray(3276)
    for index, value in changes.items():
        data[index * 3:index * 3 + 3] = value.to_bytes(3, 'big')
    return data


class ElectricProxyComparison(unittest.TestCase):
    def test_valid_prefix_boundaries_categories_and_modular_distance(self):
        left = packed({754: 1, 767: 2, 771: 0xffffff, 872: 3, 873: 4, 1091: 5})
        result = summarize(left, packed({}), FACTORY_VALID_WORDS)
        self.assertEqual(result['changed_words'], 4)
        self.assertEqual(result['categories'], {'mix_inputs': 1, 'store_stamp': 1,
                                                'coil_gain': 1, 'other': 1})
        self.assertEqual(result['distances'], {'1': 2, '2': 1, '3': 1})
        self.assertEqual(result['coil_indices'], [771])
        self.assertEqual(result['mix_indices'], [754])
        self.assertEqual(summarize(left, packed({}), 1092)['changed_words'], 6)

    def test_recorded_reference_distinguishes_host_from_factory(self):
        report = json.loads((ROOT / 'tests/fixtures/electric-500-700-proxy-parity.json').read_text())
        self.assertEqual(report['source_kind'], '300_600_factory_settings_retargeted_500_700_proxy')
        self.assertEqual(report['factory_prefix_words'], 873)
        self.assertEqual([row['source_slot'] for row in report['rows']], list(SLOTS))
        for row in report['rows']:
            self.assertEqual(row['initialized_host_vs_rust']['changed_words'], 0)
            self.assertGreater(row['initialized_host_vs_archived_300_600_prefix']['changed_words'], 0)
        coil = [(row['source_slot'], row['initialized_host_vs_archived_300_600_prefix']['coil_indices'])
                for row in report['rows'] if row['initialized_host_vs_archived_300_600_prefix']['coil_indices']]
        self.assertEqual(coil, [(30, [772]), (55, [771, 772])])


if __name__ == '__main__':
    unittest.main()
