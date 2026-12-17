"""Local-only comparison of paired observations. Does not launch either client."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import sys
import tempfile

HERE = Path(__file__).resolve().parent
SUITES = ("pvp", "client", "world", "render")
SHA = r"[0-9a-f]{64}"
SLUG = r"[a-z][a-z0-9]*(?:-[a-z0-9]+)*"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique(pairs):
    out = {}
    for key, value in pairs:
        require(key not in out, "duplicate JSON field")
        out[key] = value
    return out


def read(path):
    with path.open("rb") as f:
        data = f.read(8_388_609)
    require(len(data) <= 8_388_608, "input exceeds 8 MiB")
    return json.loads(data.decode("utf-8-sig"), object_pairs_hook=unique)


def digest(data):
    payload = json.dumps(data, sort_keys=True, separators=(",", ":"), allow_nan=False)
    return hashlib.sha256(payload.encode()).hexdigest()


def catalog():
    tests, groups = {}, set()
    for suite in SUITES:
        for group in read(HERE / (suite + ".json")):
            require(set(group) == {"id", "name", "fixture", "cases"}, "invalid group")
            gid = group["id"]
            require(gid.startswith(suite+"-") and re.fullmatch(SLUG, gid) and gid not in groups, gid)
            groups.add(gid)
            require(group["name"] and group["fixture"] and group["cases"], gid)
            actions = set()
            for slug, action, fields in group["cases"]:
                key = gid + "/" + slug
                require(re.fullmatch(SLUG, slug) and key not in tests, key)
                require(action.strip() and action not in actions, key)
                actions.add(action)
                keys = fields.split()
                require(keys and len(set(keys)) == len(keys) and all(
                    re.fullmatch("[a-z][a-z0-9_]*", k) for k in keys), key)
                spec = dict(id=key, target="1.8.9", group=group["name"],
                            fixture=group["fixture"], action=action, fields=keys)
                tests[key] = dict(**spec, spec_sha256=digest(spec))
    return tests


def observation(doc, role, case):
    require(isinstance(doc, dict) and set(doc) == {"role","target","build_sha256",
            "spec_sha256","input_sha256","run_id","complete","values","id"}, "wrong observation fields")
    require(doc["role"] == role and doc["target"] == case["target"] and
            doc["id"] == case["id"] and doc["spec_sha256"] == case["spec_sha256"],
            "wrong client, version, case or specification")
    for key in ("build_sha256", "input_sha256"):
        require(re.fullmatch(SHA, doc[key]), "invalid " + key)
    require(doc["complete"] is True and re.fullmatch(r"[a-zA-Z0-9_-]{1,64}", doc["run_id"]),
            "missing run id or incomplete observation")
    values = doc["values"]
    require(isinstance(values, dict) and set(values) == set(case["fields"]), "unexpected or absent observable")
    for key, value in values.items():
        require(value is not None, "missing " + key)
        if key.endswith("_trace"):
            require(isinstance(value,list) and value, "empty or invalid trace")
    digest(values)  # Reject non-finite numbers at any depth.
    return values


def difference(a, b, path):
    if type(a) is not type(b):
        return path + " (type)"
    if isinstance(a, dict):
        if a.keys() != b.keys():
            return path + " (keys)"
        for key in sorted(a):
            diff = difference(a[key], b[key], path + "[" + json.dumps(key) + "]")
            if diff:
                return diff
    elif isinstance(a, list):
        for i, (x,y) in enumerate(zip(a,b)):
            diff = difference(x, y, f"{path}[{i}]")
            if diff:
                return diff
        if len(a) != len(b):
            return f"{path}[{min(len(a),len(b))}] (length)"
    elif a != b:
        return path
    return None


def compare(case, reference, candidate):
    a = observation(reference, "vanilla", case)
    b = observation(candidate, "kestrel", case)
    require(reference["input_sha256"] == candidate["input_sha256"], "input hashes differ")
    require(reference["run_id"] != candidate["run_id"] and
            reference["build_sha256"] != candidate["build_sha256"], "runs must be distinct")
    for key in case["fields"]:
        diff = difference(a[key], b[key], key)
        if diff:
            return diff
    return None


def record_repeat(directory, group, cases, build):
    """Publish a small local receipt only after both complete runs agree."""
    require(re.fullmatch(SLUG, group), "invalid group ID")
    first = next(iter(cases.values()))
    suite = dict(id=group, name=first["group"], fixture=first["fixture"],
                 cases=[[slug, case["action"], " ".join(case["fields"])] for slug, case in cases.items()])
    receipt = {"spec": digest(suite), "observer": build}
    directory.mkdir(exist_ok=True, parents=True)
    require(directory.resolve(strict=True) == directory, "redirected repeat directory")
    with tempfile.NamedTemporaryFile(dir=directory, delete=False) as f:
        tmp = Path(f.name)
        f.write(json.dumps(receipt).encode())
    try:
        tmp.replace(directory / (group + ".json"))
    finally:
        tmp.unlink(missing_ok=True)


def repeat(tests, group, first, second, *, receipts=None):
    """Recheck same-build Kestrel observations. This can never establish a vanilla match."""
    cases = {key.split("/")[1]: case for key, case in tests.items() if key.startswith(group + "/")}
    require(cases, "unknown group")
    expected = {slug + ".kestrel.json" for slug in cases}
    builds, runs = set(), set()
    for folder in (first, second):
        require({p.name for p in folder.glob("*.kestrel.json")} == expected,
                f"{folder}: unexpected or incomplete case set")
    for slug, case in cases.items():
        results = []
        inputs = set()
        for folder in (first, second):
            record = read(folder / (slug + ".kestrel.json"))
            results.append(observation(record, "kestrel", case))
            manifest = folder / (slug + ".input.json")
            with manifest.open("rb") as f:
                data = f.read(8_388_609)
            require(len(data) <= 8_388_608 and hashlib.sha256(data).hexdigest() == record["input_sha256"],
                    f"{slug}: missing or altered fixture manifest")
            metadata = json.loads(data, object_pairs_hook=unique)
            require(isinstance(metadata, dict) and metadata.get("id") == case["id"]
                    and metadata.get("spec_sha256") == case["spec_sha256"], f"{slug}: wrong manifest")
            require(record["run_id"] not in runs, f"{slug}: duplicate run")
            runs.add(record["run_id"])
            builds.add(record["build_sha256"])
            inputs.add(record["input_sha256"])
        require(len(inputs) == 1, f"{slug}: input hashes differ")
        diff = difference(*results, case["id"])
        require(not diff, f"observations differ at {diff}")
    require(len(builds) == 1, "observer build differs")
    if receipts is not None:
        record_repeat(receipts, group, cases, next(iter(builds)))
    return len(cases)


def markdown(tests):
    yield "# Kestrel and Minecraft Java Edition 1.8.9"
    yield f"\n{len(tests)} planned differential cases. No paired gameplay results. A matching case covers only that input."
    yield "\nUse the same fixture, settings, input timeline and sampling rules for both runs. Compare the listed fields in order. Block the case if either run lacks the required evidence. See tools/parity/README.md for the contract."
    for suite in SUITES:
        subset = [c for c in tests.values() if c['id'].startswith(suite+'-')]
        yield f"\n## {suite.upper()} · {len(subset)} cases"
        last = None
        for c in subset:
            group, slug = c['id'].split('/')
            if group != last:
                last = group
                yield f"\n### {c['group']} · `{group}`\n\n{c['fixture']}\n"
                yield "| Case | Identical input | Compare |\n|---|---|---|"
            action = c['action'].replace('|', r'\|')
            yield f"| `{slug}` | {action} | " + ", ".join(f"`{f}`" for f in c["fields"]) + " |"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", nargs="?", help="group/slug. Omit to list all cases")
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--compare", nargs=2, type=Path, metavar=("VANILLA", "KESTREL"))
    action.add_argument("--repeat", nargs=2, type=Path, metavar=("FIRST", "SECOND"),
                        help="check two complete Kestrel runs of a group using the same observer")
    action.add_argument("--markdown", action="store_true", help="print the full test plan")
    args = parser.parse_args()
    tests = catalog()
    if args.repeat:
        if not args.case:
            parser.error("specify a group ID")
        count = repeat(tests, args.case, *args.repeat,
                       receipts=HERE.parents[1] / "out" / "harness-status")
        print(args.case, count, "repeatable Kestrel observations. No vanilla comparison.")
        return 0
    if args.markdown:
        if args.case or args.compare:
            parser.error("--markdown lists the whole plan")
        print("\n".join(markdown(tests)))
        return 0
    if not args.case:
        if args.compare:
            parser.error("specify the case ID")
        for key, case in tests.items():
            print(key, case["action"])
        print(len(tests), "planned cases")
        return 0
    if args.case not in tests:
        parser.error("unknown case")
    case = tests[args.case]
    if not args.compare:
        print(json.dumps(case, indent=2))
        return 0
    diff = compare(case, *map(read, args.compare))
    print(args.case, "first difference at " + diff if diff else "observations match")
    return int(bool(diff))


if __name__ == "__main__":
    if not sys.stdout.isatty():
        sys.stdout.reconfigure(encoding="utf-8")
    try:
        sys.exit(main())
    except (ValueError, TypeError, OSError, RecursionError) as error:
        print("Cannot compare:", error, file=sys.stderr)
        sys.exit(2)
