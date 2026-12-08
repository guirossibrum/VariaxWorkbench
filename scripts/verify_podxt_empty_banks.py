"""Offline PODxt L6BA empty-bank round trip through the original Java reader.

Pass the built application, Java executable, and local original jar as arguments.
Uses synthetic data; does not access devices.
"""
import argparse
from pathlib import Path
import subprocess
import tempfile
from verify_bundle_matrix import augment

ROOT = Path(__file__).resolve().parents[1]


def run(*args):
    return subprocess.check_output([str(arg) for arg in args], text=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('binary', type=Path)
    parser.add_argument('java', type=Path)
    parser.add_argument('jar', type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='podxt-empty-bank-') as temporary:
        root = Path(temporary)
        tone, original, enriched, created, deleted = [root / name for name in
            ('tone.l6t', 'original.l6b', 'enriched.l6b', 'created.l6b', 'deleted.l6b')]
        java = [args.java, '-Djava.awt.headless=true', '-cp', args.jar, ROOT / 'scripts/InspectBundle.java']
        run(args.binary, 'podxt', 'new-tone', tone)
        expected = run(*java, 'create-matrix', tone, original, 'true')
        enriched.write_bytes(augment(original.read_bytes()))
        assert run(*java, 'inspect', enriched) == expected
        before = enriched.read_bytes()
        run(args.binary, 'podxt', 'library', 'add-empty-bank', enriched, created, 'New 🎸')
        result = run(*java, 'inspect', created)
        assert result == expected.replace('3 banks', '4 banks') + 'bank\t3\tNew 🎸\t0 presets\n'
        rust = run(args.binary, 'podxt', 'library', 'browse', created)
        assert 'New 🎸' in rust and rust.count('Preset ') == 5
        for bank, count in ((1, 2), (2, 3)):
            for slot in range(count):
                assert f'{bank + 1}:{slot + 1}\t"Reference 🎸 {bank} {slot + 1}"\t"Preset {bank}:{slot}"' in rust
        assert created.read_bytes().count(b'unknown-') == before.count(b'unknown-')
        run(args.binary, 'podxt', 'library', 'delete-empty-bank', created, deleted, '4', '--confirm')
        assert run(*java, 'inspect', deleted) == expected
        assert deleted.read_bytes() == before
        assert enriched.read_bytes() == before
        assert subprocess.run([str(args.binary), 'podxt', 'library', 'delete-empty-bank', str(enriched), str(root / 'bad.l6b'), '2', '--confirm'], capture_output=True).returncode != 0
        assert subprocess.run([str(args.binary), 'podxt', 'library', 'add-empty-bank', str(enriched), str(created), 'Again'], capture_output=True).returncode != 0
        print('PASS: Java and Rust reopen 3/4 banks, five PODxt tones, empty banks, UTF-16 names and even unknown chunks; input and existing output preserved')


if __name__ == '__main__':
    main()
