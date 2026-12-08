"""Round-trip PODxt empty folders through the Line 6 Edit Java reader.

Arguments: built application, Java executable, and local Line 6 Edit 3.06 JAR.
Synthetic tones and temporary files only; no device access.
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
    with tempfile.TemporaryDirectory(prefix='podxt-empty-folder-') as directory:
        root = Path(directory)
        tone = root / 'tone.l6t'
        original = root / 'original.l6c'
        java = [args.java, '-Djava.awt.headless=true', '-cp', args.jar, ROOT / 'scripts/InspectBundle.java']
        run(args.binary, 'podxt', 'new-tone', tone)
        expected = run(*java, 'create-matrix', tone, original, 'false')
        for ext in ('l6c', 'vwb'):
            source = root / f'input.{ext}'
            created = root / f'created.{ext}'
            deleted = root / f'deleted.{ext}'
            source.write_bytes(augment(original.read_bytes()))
            before = source.read_bytes()
            assert run(*java, 'inspect', source) == expected
            run(args.binary, 'podxt', 'library', 'add-folder', source, created, 'New 🎸')
            assert run(*java, 'inspect', created) == expected.replace('3 banks', '4 banks') + 'bank\t3\tNew 🎸\t0 presets\n'
            rust = run(args.binary, 'podxt', 'library', 'browse', created)
            assert 'bank 4\t"New 🎸"' in rust and rust.count('Preset ') == 5
            for bank, count in ((1, 2), (2, 3)):
                for slot in range(count):
                    assert f'{bank + 1}:{slot + 1}\t"Reference 🎸 {bank} {slot + 1}"\t"Preset {bank}:{slot}"' in rust
            assert created.read_bytes().count(b'unknown-') == before.count(b'unknown-')
            run(args.binary, 'podxt', 'library', 'delete', created, deleted, '4', '--confirm')
            assert run(*java, 'inspect', deleted) == expected
            assert deleted.read_bytes() == before and source.read_bytes() == before
            occupied = created.read_bytes()
            assert subprocess.run([str(args.binary), 'podxt', 'library', 'add-folder', str(source), str(created), 'Again'], capture_output=True).returncode != 0
            assert created.read_bytes() == occupied
            assert subprocess.run([str(args.binary), 'podxt', 'library', 'delete', str(source), str(created), '1', '--confirm'], capture_output=True).returncode != 0
            assert created.read_bytes() == occupied and source.read_bytes() == before
        empty = root / 'empty.l6c'
        fallback = root / 'fallback.l6c'
        run(args.binary, 'podxt', 'library', 'new', empty)
        run(args.binary, 'podxt', 'library', 'delete', empty, fallback, '1', '--confirm')
        assert run(*java, 'inspect', empty) == run(*java, 'inspect', fallback) == 'bundle\tcollection\t1 banks\nbank\t0\tNew Folder\t0 presets\n'
        print('PASS: Line 6 Edit Java and Rust reopen both collection extensions, preserve five tones and unknown chunks, and restore the final empty folder')


if __name__ == '__main__':
    main()
