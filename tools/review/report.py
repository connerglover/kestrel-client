"""Append an explicit public review event. No chat transcripts, tools or credentials are ingested."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import math

ROOT = Path(__file__).resolve().parents[2] / "out" / "reviews"
ROLES = ("basic", "advanced", "expert")
SURFACES = ("html", "native")
STATES = ("started", "testing", "finding", "estimate", "final", "blocked")


WEIGHTS = {"basic": (4,5,1,0), "advanced": (3.5,2,3.5,1), "expert": (3,1,4,2)}
LUNAR = {"basic": (3,5,1,0), "advanced": (2,2,1.5,0), "expert": (1.5,1,1,0)}

MOODS = ("curious", "pleased", "delighted", "confused", "frustrated", "bored", "ugly", "stuck", "relieved")
PLAN = Path(__file__).with_name("plan.json")
ELEMENTS = [row[0] for row in json.loads(PLAN.read_text("utf-8"))["tasks"]]

def record(role, surface, revision, state, note, score=None, points=None,
           element=None, reaction=None, design=None):
    if element and state == "final" and (design is None or points is None):
        raise ValueError("Report design concerns separately and include points.")
    if element and element not in ELEMENTS:
        raise ValueError("Unknown element")
    if reaction and reaction not in MOODS:
        raise ValueError("Unknown reaction")
    if role not in ROLES or surface not in SURFACES or state not in STATES:
        raise ValueError("Unknown reviewer, surface or event type")
    if type(revision) is not int or not 1 <= revision <= 10000:
        raise ValueError("Use an integer revision")
    if not 0 < len(note.strip()) <= 540 or any(ord(ch) < 32 for ch in note):
        raise ValueError("Use one plain line of at most 540 characters")
    if points is not None:
        if score is not None or len(points) != 4 or any(
            not math.isfinite(p) or not 0 <= p <= cap
            for p, cap in zip(points, WEIGHTS[role])
        ):
            raise ValueError(f"Enter GUI, ease, customization, power within {WEIGHTS[role]}")
        score = round(sum(points), 3)
    if (revision >= (3 if surface == "html" else 2)
            and state in ("estimate", "final") and points is None):
        raise ValueError("Use --points GUI EASE CUSTOMIZATION POWER for this review.")
    if (score is not None) != (state in ("estimate", "final")):
        raise ValueError("Only estimates and final verdicts have scores")
    if score is not None and (not math.isfinite(score) or not 0 <= score <= 10):
        raise ValueError("Expected 0 to 10")
    event = dict(time=datetime.now(timezone.utc).isoformat(timespec="milliseconds"),
                 role=role, surface=surface, revision=revision, state=state,
                 note=note.strip(), score=score, points=points,
                 element=element, reaction=reaction, design=design)
    ROOT.mkdir(parents=True, exist_ok=True)
    with (ROOT / (role + ".jsonl")).open("a", encoding="utf-8") as out:
        out.write(json.dumps(event, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("role", choices=ROLES)
    p.add_argument("surface", choices=SURFACES)
    p.add_argument("revision", type=int)
    p.add_argument("state", choices=STATES)
    p.add_argument("note")
    p.add_argument("--score", type=float)
    p.add_argument("--points", nargs=4, type=float, metavar=("GUI","EASE","CUSTOM","POWER"))
    p.add_argument("--element",choices=ELEMENTS)
    p.add_argument("--reaction",choices=MOODS)
    p.add_argument("--design",choices=("clear","revise"))
    record(**vars(p.parse_args()))
