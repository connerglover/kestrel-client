"""Check local reviewer evidence. Only assemble after the lead resolves open findings."""
import argparse
from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
import tempfile

import bundle_workspace
from check_trace import summarize
from report import PLAN, ROLES
from server import events


SIZES = {(1280, 800), (720, 480)}
OUT = bundle_workspace.OUTPUT.parent


def verdict(rows):
    if sorted(row["role"] for row in rows) != sorted(ROLES):
        return False, "missing or duplicate reviewer"
    if any(row.get("rubric") != 4 or row.get("design") != "clear" for row in rows):
        return False, "unresolved design review"
    references = {row.get("comparison", {}).get("client") for row in rows}
    if not all(references) or len(references) != 1:
        return False, "missing or inconsistent benchmark"
    scores = [Decimal(str(row["score"])) for row in rows]
    total, spread = sum(scores), max(scores) - min(scores)
    return total >= 27 and spread <= 1, f"{total:.3f} points, {spread:.3f} spread"


def audit(plan, reports):
    # Scope follows the actual ordered walkthrough, including the two
    # cross-screen checks. Do not fall back to an older passing round.
    ids = [task[0] for task in plan["tasks"]]
    screens = ids[ids.index("welcome"):ids.index("audit")]
    complete = bool(screens)
    for screen in screens:
        reviews = [e for e in reports if e.get("element") == screen and e["surface"] == "html"]
        rounds = [int(key.split("/")[-1]) for key in plan["reviewChanges"]
                  if key.startswith(f"html/{screen}/")]
        latest = max([1, *rounds, *(e["revision"] for e in reviews)])
        finals = [e for e in reviews if e["revision"] == latest and e["state"] == "final"]
        passed, reason = verdict(finals)
        if passed:
            url = (bundle_workspace.SOURCE / "workspace.html").as_uri() + "#" + screen
            for role in ROLES:
                sizes = set()
                stem = f"gui{latest}-{role}-{screen}"
                traces = [OUT / (stem + ".zip"), *sorted(OUT.glob(stem + "-attempt*.zip"))]
                for path in traces:
                    if not path.is_file():
                        passed = False
                        continue
                    if path.resolve() != path or not summarize(path, url, viewports=sizes):
                        passed = False
                if not SIZES.issubset(sizes):
                    print(screen, role, "missing trace sizes", sorted(SIZES - sizes))
                    passed = False
        print("PASS" if passed else "OPEN", screen, latest, reason)
        complete &= passed
    return complete


def assemble(expected):
    data = bundle_workspace.bundle().encode()
    if sha256(data).hexdigest() != expected or bundle_workspace.OUTPUT.read_bytes() != data:
        raise SystemExit("The draft differs from the reviewed export.")
    path = OUT / "GUI.html"
    if path.resolve() != path or path.is_symlink():
        raise SystemExit("Redirected output path.")
    with tempfile.NamedTemporaryFile(dir=OUT, suffix=".html", delete=False) as f:
        tmp = Path(f.name)
        f.write(data)
    try:
        bundle_workspace.check(tmp)
        if data != bundle_workspace.bundle().encode():
            raise SystemExit("Sources changed during smoke tests.")
        tmp.replace(path)
    finally:
        tmp.unlink(missing_ok=True)
    print(path, len(data), expected)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--assemble", metavar="REVIEWED_SHA256",
                        help="Write out/GUI.html after manual review of all outstanding findings")
    args = parser.parse_args()
    if not audit(json.loads(PLAN.read_text("utf-8")), events()):
        raise SystemExit(1)
    if args.assemble:
        assemble(args.assemble)
