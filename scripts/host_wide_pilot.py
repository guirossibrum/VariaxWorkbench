"""Build and inventory the #33 synthetic pilot without private oracle inputs."""

from collections import Counter
from dataclasses import replace
import hashlib
import json
from pathlib import Path
import random

from host_wide_corpus import (
    ACOUSTICS, BODY, ENABLE1, ENABLE2, PHASE, PICKUP1, PICKUP2, PICKUPS, SAVE_TONE,
    SERIES, SITAR, TAPER, TONE, TRIM, TUNING, TWELVE, Case, cases, defaults, float_bits,
)


SEED = 330600175
BASELINE_REPORT = Path(__file__).resolve().parents[1] / 'docs/host-wide-corpus.json'
BASELINE_SETTINGS = 2322
TUNING_SHIFTS = range(327681, 327687)
DETUNE = range(327687, 327693)
MIX = range(327693, 327699)
SPREAD = 327699
ACOUSTIC_DORMANT = {
    PICKUP1, PICKUP2, ENABLE1, ENABLE2, PHASE, SERIES,
    131074, 131075, 131076, 196610, 196611, 196612,
    262144, TAPER, 262146, 262147, TONE, SAVE_TONE,
}


def settings_key(case):
    return tuple(sorted((key, value & 0xffffffff) for key, value in case.parameters.items()))


def active_key(case):
    # Classify documented dormant editor fields. The exact map is still the
    # denominator and all stored fields are passed to the original oracle.
    params = case.parameters
    body = params[BODY]
    dormant = set()
    if body in ACOUSTICS:
        dormant.update(ACOUSTIC_DORMANT)
    elif not params[SAVE_TONE]:
        dormant.add(TONE)
    if body == SITAR or not params[TUNING]:
        dormant.update(TUNING_SHIFTS)
    if body not in TWELVE or not params[TUNING]:
        dormant.update((*DETUNE, *MIX, SPREAD))
    if body == SITAR:
        dormant.add(TUNING)
    return tuple((key, value) for key, value in settings_key(case) if key not in dormant)


def corpus_bytes(corpus):
    return ''.join(case.line() + '\n' for case in corpus).encode('ascii')


def corpus_sha256(corpus):
    return hashlib.sha256(corpus_bytes(corpus)).hexdigest()


def pinned_baseline():
    baseline = list(cases())
    report = json.loads(BASELINE_REPORT.read_text())
    if (len(baseline) != report['full_corpus_size']
            or corpus_sha256(baseline) != report['corpus_sha256']
            or len({settings_key(case) for case in baseline}) != BASELINE_SETTINGS):
        raise ValueError('the pinned #180 baseline bytes, order or settings count changed')
    return baseline, report


def pilot_cases():
    rng = random.Random(SEED)
    for body in (0x03100000, 0x03100003, 0x0310000D):
        first, second = rng.sample(PICKUPS, 2)
        for series, phase in ((0, 0), (0, 1), (1, 0), (1, 1)):
            yield Case('wiring', f'33 Wire {body & 0xff:02x} {series}{phase}', defaults(body) | {
                PICKUP1: first, PICKUP2: second, SERIES: series, PHASE: phase,
                131074: float_bits(1.375), 196610: float_bits(7.875),
            })
    for body in TWELVE:
        for step in range(4):
            shifts = (-2, 0, 0, 0, -1, -2)
            detune = (-100.0, -42.5, -0.5, 0.5, 37.25, 100.0)
            mix = (0.0, 0.125, 0.375, 0.625, 0.875, 1.0)
            rotated_detune = detune[step:] + detune[:step]
            rotated_mix = mix[step:] + mix[:step]
            yield Case('twelve-string', f'33 Twelve {body & 0xff:02x} {step}', defaults(body) | {
                TUNING: 1,
                **dict(zip(TUNING_SHIFTS, shifts, strict=True)),
                **{key: float_bits(value) for key, value in zip(DETUNE, rotated_detune, strict=True)},
                **{key: float_bits(value) for key, value in zip(MIX, rotated_mix, strict=True)},
                SPREAD: float_bits((0, 0.5, 12.25, 25)[step]),
            })
    tunings = (
        ('Drop D', (-2, 0, 0, 0, 0, 0)),
        ('Open G', (-2, -2, 0, 0, 0, -2)),
        ('DADGAD', (-2, 0, 0, -2, -2, -2)),
        ('Extremes', (-12, 12, -11, 11, -1, 1)),
    )
    for body in (0x03100003, 0x03100012, 0x03100013):
        for name, shifts in tunings:
            yield Case('alternate-tuning', f'33 {name} {body & 0xff:02x}', defaults(body) | {
                TUNING: 1, **dict(zip(TUNING_SHIFTS, shifts, strict=True)),
            })
    # This imported synthetic file stratum probes the original special pair
    # predicate, including near-equality values absent from the editor choices.
    for pair, series, resistance, capacitance in (
        ((0x03110001, 0x03110000), 1, 1000.0, 0.022),
        ((0x03118001, 0x03118000), 0, 500.0, 0.047),
    ):
        for phase in (0, 1):
            for offset, delta in enumerate((0.0, 0.05, 0.15)):
                yield Case('predicate', f'33 Predicate {series} {phase} {offset}', defaults(0x03100003) | {
                    PICKUP1: pair[0], PICKUP2: pair[1], PHASE: phase, SERIES: series,
                    262144: float_bits(resistance + delta), 262146: float_bits(resistance),
                    262147: float_bits(capacitance), SAVE_TONE: 1, TONE: float_bits(0.375),
                    TRIM: float_bits(-0.125),
                })
    dormant = defaults(0x03100012)
    yield Case('dormant-control', '33 Dormant acoustic', dormant | {TAPER: 1, TONE: float_bits(0.625)})
    anchor = Case('renamed-control', '33 Renamed anchor', dormant)
    yield anchor
    yield replace(anchor, group='replay-control')


def inventory(baseline, pilot):
    exact = {settings_key(case) for case in baseline}
    active = {active_key(case) for case in baseline}
    baseline_settings = len(exact)
    baseline_active = len(active)
    rows = []
    for case in pilot:
        settings, visible = settings_key(case), active_key(case)
        if settings in exact:
            classification = 'repeated-settings'
        elif visible in active:
            classification = 'dormant-only'
        else:
            classification = 'new-active'
        rows.append({'name': case.name, 'group': case.group, 'coverage': classification})
        exact.add(settings)
        active.add(visible)
    return {
        'baseline_sha256': corpus_sha256(baseline),
        'baseline_executions': len(baseline),
        'baseline_distinct_settings': baseline_settings,
        'baseline_distinct_active_keys': baseline_active,
        'pilot_seed': SEED,
        'pilot_sha256': corpus_sha256(pilot),
        'pilot_executions': len(pilot),
        'pilot_counts': dict(Counter(row['coverage'] for row in rows)),
        'pilot_cases': rows,
        'combined_distinct_settings': len(exact),
        'combined_distinct_active_keys': len(active),
    }


if __name__ == '__main__':
    baseline, _report = pinned_baseline()
    print(json.dumps(inventory(baseline, list(pilot_cases())), indent=2))
