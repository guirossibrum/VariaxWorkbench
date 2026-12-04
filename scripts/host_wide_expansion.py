"""Build the #33 fivefold synthetic corpus without private oracle inputs."""

from collections import Counter
from itertools import product
import json
import platform
import random

from host_wide_corpus import (
    ACOUSTICS, BODIES, BODY, ENABLE1, ENABLE2, PHASE, PICKUP1, PICKUP2, PICKUPS,
    SAVE_TONE, SERIES, TONE, TRIM, TUNING, TWELVE, Case, defaults, float_bits,
)
from host_wide_pilot import (
    DETUNE, MIX, SPREAD, TUNING_SHIFTS, active_key, corpus_sha256, pinned_baseline, settings_key,
)


SEED = 33_060_017_505
WIRING_BODIES = tuple(body for body in BODIES if body not in ACOUSTICS)
TUNING_BODIES = (0x03100000, 0x03100003, 0x0310000D, 0x03100012,
                 0x03100013, 0x03100015, 0x03100017, 0x0310001B)
QUOTAS = {'wiring': 5600, 'twelve-string': 1728, 'alternate-tuning': 960, 'predicate': 1000}
NAMED_OFFSETS = {
    'Drop D': (-2, 0, 0, 0, 0, 0),
    'Open G': (-2, -2, 0, 0, 0, -2),
    'Open D': (-2, 0, 0, -1, -2, -2),
    'DADGAD': (-2, 0, 0, 0, -2, -2),
}
SMOKE_PER_STRATUM = 8


def wire_candidates(body, historical_pairs, rng):
    # A complete rotation gives every pickup a turn in both slots. Prefer
    # rotations with few exclusions before taking partial rotations.
    offsets = list(range(1, len(PICKUPS)))
    rng.shuffle(offsets)
    rotations = [
        [(first, PICKUPS[(index + offset) % len(PICKUPS)]) for index, first in enumerate(PICKUPS)
         if (first, PICKUPS[(index + offset) % len(PICKUPS)]) not in historical_pairs]
        for offset in offsets
    ]
    rotations.sort(key=len, reverse=True)
    base = defaults(body)
    for rotation in rotations:
        for first, second in rotation:
            for series, phase in product((0, 1), repeat=2):
                yield base | {PICKUP1: first, PICKUP2: second, SERIES: series, PHASE: phase}


def rotations(profiles):
    return [row[offset:] + row[:offset] for row in profiles for offset in range(len(row))]


def twelve_candidates(body):
    detunes = rotations((
        (-100, -50, -0.5, 0.5, 50, 100),
        (-99.5, -37.25, 0, 12.5, 25, 87.5),
        (-75, -12.25, 1.5, 3.75, 42.5, 99.5),
        (-37.5, -11, -4.5, 13.5, 67, 99),
        (-95, -40, -2.5, 4.5, 37, 75),
    ))
    mixes = rotations((
        (0, 0.125, 0.375, 0.5, 0.875, 1),
        (0, 0.875, 0.375, 0.25, 0.125, 1),
        (0.0625, 0.25, 1, 0, 0.75, 0.9375),
        (1, 0.25, 0.0625, 0.375, 0.625, 0),
        (0.875, 0.0625, 0.75, 0.125, 0.5, 0.25),
    ))
    base = defaults(body) | {TUNING: 1, **dict(zip(TUNING_SHIFTS, NAMED_OFFSETS['DADGAD'], strict=True))}
    spreads = (0, 0.5, 12.25, 25)
    # Visit all mix and detune profiles before taking another combination of
    # either profile. Spread varies alongside, never as the only difference.
    for step in range(len(mixes)):
        for index, detune in enumerate(detunes):
            mix = mixes[(index + step) % len(mixes)]
            yield base | {
                **dict(zip(DETUNE, map(float_bits, detune), strict=True)),
                **dict(zip(MIX, map(float_bits, mix), strict=True)),
                SPREAD: float_bits(spreads[(step + index) % len(spreads)]),
            }


def tuning_candidates(body, rng):
    base = defaults(body) | {TUNING: 1}
    for shifts in (*NAMED_OFFSETS.values(), *rotations(((-12, 12, -11, 11, -1, 1),))):
        yield base | dict(zip(TUNING_SHIFTS, shifts, strict=True))
    for _ in range(240):
        shifts = tuple(rng.choice((-12, -7, -5, -2, -1, 0, 1, 2, 5, 7, 12)) for _ in TUNING_SHIFTS)
        yield base | dict(zip(TUNING_SHIFTS, shifts, strict=True))


def predicate_candidates():
    # Imported synthetic files exercise both sides of the native 100-ohm
    # resistance predicate. Electrical editor menus cannot enter these deltas.
    base = defaults(0x03100003) | {SAVE_TONE: 1}
    pairs = (
        ((0x03110001, 0x03110000), 1, 1000.0, 0.022),
        ((0x03118001, 0x03118000), 0, 500.0, 0.047),
    )
    deltas = (0.0, 0.099, -0.099, 0.101, -0.101)
    tones = (0.0, 0.125, 0.375, 0.875, 1.0)
    for trim in (-20.0, -12.125, -0.125, 1.25, 6.0, 2.5):
        for pair, series, resistance, capacitance in pairs:
            for reverse, phase, delta, tone in product((False, True), (0, 1), deltas, tones):
                first, second = pair[::-1] if reverse else pair
                yield base | {
                    PICKUP1: first, PICKUP2: second, SERIES: series, PHASE: phase,
                    262144: float_bits(resistance + delta), 262146: float_bits(resistance),
                    262147: float_bits(capacitance), TONE: float_bits(tone), TRIM: float_bits(trim),
                }


def expansion_cases(baseline):
    rng = random.Random(SEED)
    exact = {settings_key(case) for case in baseline}
    active = {active_key(case) for case in baseline}
    expansion = []

    def take(group, quota, candidates):
        added = 0
        for params in candidates:
            case = Case(group, f'33X {len(expansion):05}', params)
            settings, visible = settings_key(case), active_key(case)
            if settings in exact or visible in active:
                continue
            exact.add(settings)
            active.add(visible)
            expansion.append(case)
            added += 1
            if added == quota:
                return
        raise ValueError(f'{group}: {added}/{quota} new active cases available')

    for body in WIRING_BODIES:
        historical_pairs = {(p[PICKUP1], p[PICKUP2]) for case in baseline
                            if (p := case.parameters)[BODY] == body and p[ENABLE1] and p[ENABLE2]}
        take('wiring', QUOTAS['wiring'] // len(WIRING_BODIES), wire_candidates(body, historical_pairs, rng))
    for body in TWELVE:
        take('twelve-string', QUOTAS['twelve-string'] // len(TWELVE), twelve_candidates(body))
    for body in TUNING_BODIES:
        take('alternate-tuning', QUOTAS['alternate-tuning'] // len(TUNING_BODIES), tuning_candidates(body, rng))
    take('predicate', QUOTAS['predicate'], predicate_candidates())
    return expansion


def smoke_cases(baseline, expansion):
    # Sample the span of each stratum in the original expansion order. This
    # smoke sequence has its own ordered lifetime; the full replay uses every
    # baseline and expansion row in order in one engine.
    selected = baseline[:4]
    for group in QUOTAS:
        rows = [case for case in expansion if case.group == group]
        selected += [rows[index * (len(rows) - 1) // (SMOKE_PER_STRATUM - 1)]
                     for index in range(SMOKE_PER_STRATUM)]
    return selected


def expansion_manifest(baseline, expansion):
    exact = {settings_key(case) for case in baseline}
    active = {active_key(case) for case in baseline}
    baseline_exact = len(exact)
    baseline_active = len(active)
    groups = {}
    for group, quota in QUOTAS.items():
        rows = [case for case in expansion if case.group == group]
        if len(rows) != quota:
            raise ValueError(f'{group}: expected {quota} new active cases, got {len(rows)}')
        by_body = Counter()
        for case in rows:
            settings, visible = settings_key(case), active_key(case)
            if settings in exact or visible in active:
                raise ValueError(f'{case.name}: duplicate or dormant-only change in {group}')
            exact.add(settings)
            active.add(visible)
            by_body[f'{case.parameters[BODY]:08x}'] += 1
        groups[group] = {'new_active': len(rows), 'by_body': dict(sorted(by_body.items()))}
    if len(expansion) != len(active) - baseline_active:
        raise ValueError('unclassified cases in expansion')
    pickup_coverage = {}
    for body in WIRING_BODIES:
        wires = [case.parameters for case in expansion
                 if case.group == 'wiring' and case.parameters[BODY] == body]
        pickup_coverage[f'{body:08x}'] = {
            'ordered_pairs': len({(p[PICKUP1], p[PICKUP2]) for p in wires}),
            'pickup_1': [f'{value:08x}' for value in sorted({p[PICKUP1] for p in wires})],
            'pickup_2': [f'{value:08x}' for value in sorted({p[PICKUP2] for p in wires})],
        }
    return {
        'schema': 1,
        'environment': {'python': platform.python_version(), 'system': platform.system(),
                        'machine': platform.machine(), 'libc': list(platform.libc_ver())},
        'seed': SEED,
        'baseline_sha256': corpus_sha256(baseline),
        'baseline_executions': len(baseline),
        'baseline_distinct_settings': baseline_exact,
        'baseline_distinct_active_keys': baseline_active,
        'expansion_sha256': corpus_sha256(expansion),
        'expansion_executions': len(expansion),
        'groups': groups,
        'wiring_pickup_coverage': pickup_coverage,
        'ordered_executions': len(baseline) + len(expansion),
        'ordered_sha256': corpus_sha256(baseline + expansion),
        'combined_distinct_settings': len(exact),
        'combined_distinct_active_keys': len(active),
        'smoke_sha256': corpus_sha256(smoke_cases(baseline, expansion)),
    }


if __name__ == '__main__':
    baseline, _report = pinned_baseline()
    print(json.dumps(expansion_manifest(baseline, expansion_cases(baseline)), indent=2))
