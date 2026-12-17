"""Observe the Kestrel side only. This does not run the vanilla client."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import uuid

import compare
import pack_fixture

ROOT = Path(__file__).resolve().parents[2]


def shade(channel):
    # Front-facing material under the fixed scene light. Allow 2 codes per
    # channel for transfer-function approximation and GPU UNORM rounding.
    s = channel / 255
    linear = s / 12.92 if s <= .04045 else ((s + .055) / 1.055) ** 2.4
    linear *= .30 + .70 * .35 / (.40**2 + .85**2 + .35**2)**.5
    srgb = linear*12.92 if linear <= .0031308 else 1.055 * linear**(1/2.4) - .055
    return round(255 * srgb)


def identify(sample):
    compare.require(type(sample) is list and len(sample) == 3 and all(
        type(c) is int and 0 <= c <= 255 for c in sample), "Malformed sample")
    names = [key for key, rgb in pack_fixture.COLORS.items()
             if all(abs(c - shade(x)) <= 2 for c, x in zip(sample, rgb))]
    compare.require(len(names) == 1, "Unknown or ambiguous rendered swatch")
    return names[0]


def write(root, name, obj):
    with (root/name).open("xb") as file:
        file.write(pack_fixture.json_bytes(obj))


def run(output):
    binary = ROOT/"target/debug/examples"/("observe_pack.exe" if os.name=="nt" else "observe_pack")
    tests = compare.catalog()
    manifest = pack_fixture.manifest()
    keys = [key for key in tests if key.startswith("render-pack/")]
    compare.require(keys == [case["id"] for case in manifest["cases"]], "Catalog and fixtures differ")
    with binary.open("rb") as file:
        h = hashlib.sha256()
        for chunk in iter(lambda: file.read(1<<20), b""):
            h.update(chunk)
    pack_fixture.generate(output)
    checksum = hashlib.sha256((output/"SHA256SUMS").read_bytes()).hexdigest()
    total = 0
    for case in manifest["cases"]:
        test = tests[case["id"]]
        slug = case["id"].split("/")[1]
        # Start with a fresh renderer per case and retain it for all reloads.
        args = [binary,output/manifest["base"]]
        steps = case["steps"]
        for index, step in enumerate(steps):
            if index:
                args.append("--reload")
            args.extend(output/path for path in step["packs"])
        result = subprocess.run(args, capture_output=True, text=True, timeout=60)
        if result.returncode:
            raise RuntimeError(f"Observer failed for {slug}: {result.stderr[-300:]}")
        samples = [json.loads(line) for line in result.stdout.splitlines()]
        compare.require(len(samples) == len(steps), "Unexpected number of GPU observations")
        observed = [[identify(sw) for sw in pair] for pair in samples]
        inputs = dict(id=test["id"],spec_sha256=test["spec_sha256"],fixture_sha256=checksum,
                      base=manifest["base"],order="highest-first",packs=[s["packs"] for s in steps],
                      readiness="settled after each activation",schema="resource-identity-v1")
        write(output,slug+".input.json",inputs)
        write(output,slug+".pixels.json",dict(samples=samples,adapter=result.stderr.strip()))
        for i,(step,pair) in enumerate(zip(steps,observed)):
            compare.require([step["stone_id"],step["dirt_id"]]==pair, f"{slug} step {i+1} mismatch")
        if slug=="repeat":
            values = dict(stone_ids=[s for s,d in observed],dirt_ids=[d for s,d in observed])
        else:
            values = dict(stone_id=observed[-1][0],dirt_id=observed[-1][1])
        record = dict(id=case["id"],target="1.8.9",role="kestrel",build_sha256=h.hexdigest(),
                      run_id=uuid.uuid4().hex, input_sha256=hashlib.sha256(pack_fixture.json_bytes(inputs)).hexdigest(),
                      spec_sha256=test["spec_sha256"],complete=True,values=values)
        compare.observation(record, "kestrel", test)
        write(output,slug+".kestrel.json",record)
        print(case["id"],observed)
        total += len(steps)
    print(f"Kestrel only: {len(keys)} cases, {total} selections, {total*2} swatches. No vanilla pair.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output",type=Path,help="New local fixture and result directory")
    run(parser.parse_args().output)
