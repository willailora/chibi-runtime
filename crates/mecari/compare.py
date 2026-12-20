"""Compare a reference and dump, either two JSONL files or two directories."""

import argparse
import json
from itertools import zip_longest
from pathlib import Path


def difference(a, b, key=""):
    if type(a) != type(b):
        return key, a, b
    if isinstance(a, dict):
        for k in dict.fromkeys([*a, *b]):
            if k not in a or k not in b:
                return key + "." + k, a.get(k, "<missing>"), b.get(k, "<missing>")
            diff = difference(a[k], b[k], key + "." + k)
            if diff:
                return diff
    elif isinstance(a, list):
        for i, (x, y) in enumerate(zip(a, b)):
            diff = difference(x, y, f"{key}[{i}]")
            if diff:
                return diff
        if len(a) != len(b):
            return key + ".length", len(a), len(b)
    elif a != b:
        return key, a, b


def compare(ref, dump, limit):
    total = errors = 0
    with ref.open(encoding="utf8") as f, dump.open(encoding="utf8") as g:
        for total, (x, y) in enumerate(zip_longest(f, g), 1):
            a, b = (json.loads(z) if z else None for z in (x, y))
            diff = difference(a, b)
            if diff:
                errors += 1
                if errors <= limit:
                    key, expected, actual = diff
                    print(f"{ref.stem} #{total} {(a or b)['text']} {key} "
                          f"expected {str(expected)[:100]!r}, got {str(actual)[:100]!r}")
    print(f"{ref.stem} {total-errors}/{total}")
    return errors


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ref", type=Path)
    parser.add_argument("dump", type=Path)
    parser.add_argument("--limit", type=int, default=5)
    args = parser.parse_args()
    if args.ref.is_dir():
        failures = sum(compare(args.ref / name, args.dump / name, args.limit)
                       for name in ("targeted.jsonl", "notices.jsonl", "corpus.jsonl"))
    else:
        failures = compare(args.ref, args.dump, args.limit)
    raise SystemExit(bool(failures))
