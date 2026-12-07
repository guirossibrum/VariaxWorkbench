"""Replay 500/700-targeted proxies against the initialized Workbench 1.75 host.

All firmware bytes, derived preset files, and packed outputs stay in a temporary
private directory. The public report contains only hashes and difference counts.
No device access is performed.
"""
import argparse
import json
import subprocess
import tempfile
from collections import Counter
from pathlib import Path

# Across the archived bank range, including acoustic, resonator and custom rows.
SLOTS = (0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55)
FACTORY_VALID_WORDS = 873
STAMP = frozenset(range(767, 771))
COIL = frozenset((771, 772))
MIX = frozenset(range(754, 764))


def word_at(program, word):
    return int.from_bytes(program[3 * word:3 * word + 3], 'big')


def summarize(left, right, limit):
    """Count exact packed differences; distances use unsigned modular u24."""
    words = [i for i in range(limit) if word_at(left, i) != word_at(right, i)]
    distances = Counter()
    categories = Counter()
    for word in words:
        delta = (word_at(left, word) - word_at(right, word)) & 0xffffff
        distances[str(min(delta, 0x1000000 - delta))] += 1
        category = ('store_stamp' if word in STAMP else 'coil_gain' if word in COIL
                    else 'mix_inputs' if word in MIX else 'other')
        categories[category] += 1
    return {'changed_words': len(words), 'categories': dict(categories),
            'distances': dict(sorted(distances.items(), key=lambda item: int(item[0]))),
            'coil_indices': [i for i in words if i in COIL],
            'mix_indices': [i for i in words if i in MIX]}


def verify(args, temp):
    from coefficient_oracle import CoefficientOracle
    from inspect_firmware import preserve
    from verify_factory_programs import (
        ARCHIVE_SHA256, checked_program, digest, firmware_program, load_models,
        original_programs,
    )
    archive = args.archive.read_bytes()
    if digest(archive) != ARCHIVE_SHA256:
        raise ValueError('unexpected source archive hash')
    if subprocess.check_output([args.renderer, 'math-profile'], text=True).strip() != 'host-std-v1':
        raise ValueError('renderer is not host-std-v1')
    reference = temp / 'reference'
    subprocess.run([args.extractor, '--variax-reference', reference, args.archive],
                   check=True, stdout=subprocess.DEVNULL)
    presets = temp / 'presets'
    presets.mkdir()
    for index, slot in enumerate(SLOTS):
        data = bytearray((reference / f'slot-{slot:02d}.vwm').read_bytes())
        if data[12:16] != b'PINF' or data[24:28] != bytes.fromhex('00070004'):
            raise ValueError('unexpected original preset header')
        data[24:28] = bytes.fromhex('00070000')
        preserve(presets / f'{index}.vwm', data)
    oracle = CoefficientOracle(artifact_root=args.artifact_root)
    initial, manifest, models_hash = load_models(oracle, temp)
    isolated_dir = temp / 'isolated'
    isolated_dir.mkdir()
    def isolated(settings, _mask):
        oracle.write(oracle.OBJECT, initial)
        return oracle.generate(settings)
    isolated_programs, classes = original_programs(
        args.artifact_root, isolated_dir, presets, isolated, count=len(SLOTS))
    sequential_dir = temp / 'sequential'
    sequential_dir.mkdir()
    oracle.write(oracle.OBJECT, initial)
    sequential_programs, _ = original_programs(
        args.artifact_root, sequential_dir, presets,
        lambda settings, _mask: oracle.generate(settings), count=len(SLOTS))
    rows = []
    for index, slot in enumerate(SLOTS):
        output = temp / f'render-{index}.packed'
        subprocess.run([args.renderer, 'render-preset', presets / f'{index}.vwm', manifest, output],
                       check=True, stdout=subprocess.DEVNULL)
        actual = checked_program(output.read_bytes())
        original = isolated_programs[index]
        # The factory loader refreshes only this prefix. The other words can be stale.
        stored = firmware_program(reference / f'slot-{slot:02d}.u24le')
        rows.append({
            'source_slot': slot,
            'preset_sha256': digest((presets / f'{index}.vwm').read_bytes()),
            'initialized_host_vs_rust': summarize(original, actual, 1092),
            'initialized_host_vs_archived_300_600_prefix': summarize(original, stored, FACTORY_VALID_WORDS),
            'initialized_vs_sample_order_host_prefix': summarize(original, sequential_programs[index], FACTORY_VALID_WORDS),
        })
    return {'schema': 1, 'archive_sha256': digest(archive), 'profile': 'host-std-v1',
            'source_kind': '300_600_factory_settings_retargeted_500_700_proxy',
            'factory_prefix_words': FACTORY_VALID_WORDS, 'oracle_runtime': oracle.RUNTIME_VERSION,
            'native_sha256': oracle.sha256, 'model_hash_map_sha256': models_hash,
            'java_class_sha256': classes, 'rows': rows}


def main():
    from inspect_firmware import preserve
    parser = argparse.ArgumentParser(description=__doc__)
    for flag in ('archive', 'extractor', 'renderer', 'artifact-root', 'report'):
        parser.add_argument(f'--{flag}', type=lambda path: Path(path).resolve(), required=True)
    args = parser.parse_args()
    if args.report.exists():
        parser.error('report destination must be new')
    with tempfile.TemporaryDirectory(prefix='electric-500-700-proxy-') as directory:
        report = verify(args, Path(directory))
    preserve(args.report, (json.dumps(report, indent=2) + '\n').encode())
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
