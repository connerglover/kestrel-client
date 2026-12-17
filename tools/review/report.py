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


def record(role, surface, revision, state, note, score=None):
    if role not in ROLES or surface not in SURFACES or state not in STATES:
        raise ValueError("Unknown reviewer, surface or event type")
    if type(revision) is not int or not 1 <= revision <= 10000:
        raise ValueError("Use an integer revision")
    if not 0 < len(note.strip()) <= 540 or any(ord(ch) < 32 for ch in note):
        raise ValueError("Use one plain line of at most 540 characters")
    if (score is not None) != (state in ("estimate", "final")):
        raise ValueError("Only estimates and final verdicts have scores")
    if score is not None and (not math.isfinite(score) or not 0 <= score <= 10):
        raise ValueError("Expected 0 to 10")
    event = dict(time=datetime.now(timezone.utc).isoformat(timespec="milliseconds"),
                 role=role, surface=surface, revision=revision, state=state,
                 note=note.strip(), score=score)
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
    record(**vars(p.parse_args()))
