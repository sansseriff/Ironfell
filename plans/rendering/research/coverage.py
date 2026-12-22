"""Check the pinned review ledger or expand all seven Git trees to JSON Lines."""
import argparse
import collections
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
PIN = HERE / 'source-coverage.json'
CODE = set('c cc cpp cxx h hh hpp hxx m mm rs fs fsi fsx cs inl inc glsl wgsl vert frag comp metal hlsl slang shader js ts py swift java kt'.split())


def git(repo, *args):
    return subprocess.check_output(['git', '-C', repo, *args]).decode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--references', type=Path,
                        default=Path.home() / 'Documents/PROGRAM_LOCAL/iron-renderer-references')
    parser.add_argument('--expand', action='store_true')
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    base = json.loads(PIN.read_text())
    sources = {}
    for note in sorted(HERE.glob('*.md')):
        for line in note.read_text().splitlines():
            level, sep, rest = line.partition('|')
            if not sep or level not in ('deep', 'reviewed', 'reference', 'redundant', 'excluded'):
                continue
            path, reason = rest.split('|', 1)
            if not reason.strip():
                raise ValueError(line)
            item = sources.setdefault(path, {'status': level, 'notes': []})
            if level == 'deep':
                item['status'] = level
            item['notes'].append(note.name)
    checked = set()
    counts = {}
    for name, commit in base['revisions'].items():
        repo = ROOT if name == 'iron' else args.references / name
        counts[name] = collections.Counter()
        for file in git(repo, 'ls-tree', '-rz', '--name-only', commit).split(chr(0)):
            path = name + '/' + file
            if not file or (name == 'iron' and path not in sources):
                continue
            if path in sources:
                checked.add(path)
                info = sources[path]
            elif file.rsplit('.', 1)[-1].lower() in CODE:
                info = {'status': 'unreviewed'}
            else:
                info = {'status': 'excluded', 'reason': 'Outside first-pass source extension list'}
            counts[name][info['status']] += 1
            if args.expand:
                print(json.dumps({'path': path, **info}))
    for path, info in sources.items():
        if path.startswith('cargo/'):
            if not any((Path.home()/'.cargo/registry/src').glob('*/'+path[6:])):
                raise ValueError(path)
            checked.add(path)
            if args.expand:
                print(json.dumps({'path':path, **info}))
    if sources.keys() - checked:
        raise ValueError(sorted(sources.keys() - checked))
    result = dict(revisions=base['revisions'], counts=counts, files=sources)
    if args.write:
        PIN.write_text(json.dumps(result, indent=2, sort_keys=True)+'\n')
    elif result != base:
        raise ValueError('Coverage drift. Review the source ledger before using --write.')
    print(len(checked), 'unique named files checked', file=sys.stderr)


if __name__ == '__main__':
    main()
