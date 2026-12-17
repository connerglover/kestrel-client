"""Append an explicit public review event. No chat transcripts, tools or credentials are ingested."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
from rubric import CRITERIA, VISUAL, compose, score

ROOT = Path(__file__).resolve().parents[2] / "out" / "reviews"
ROLES = ("basic", "advanced", "expert")
SURFACES = ("html", "native")
STATES = ("started", "testing", "finding", "estimate", "final", "blocked", "moment")



MOODS = ("curious", "pleased", "delighted", "confused", "frustrated", "bored", "ugly", "stuck", "relieved")
PLAN = Path(__file__).with_name("plan.json")
ELEMENTS = [row[0] for row in json.loads(PLAN.read_text("utf-8"))["tasks"]]

def record(role, surface, revision, state, note, ratings=None, reasons=None,
           element=None, reaction=None, design=None, stress=None, visual=None):
    if state == "final" and (not stress or not 20 <= len(stress.strip()) <= 400):
        raise ValueError("Record the persona-specific stress action, expected outcome and actual result.")
    if state == "final" and (not reasons or (element and design not in ("clear","revise"))):
        raise ValueError("Finals require a reason for each rating and a design verdict for GUI screens.")
    if reasons is not None and (len(reasons) != len(CRITERIA) or any(
            not isinstance(r, str) or not 1 <= len(r.strip()) <= 200 for r in reasons)):
        raise ValueError("Give a short observation for every criterion.")
    if element and element not in ELEMENTS:
        raise ValueError("Unknown element")
    if state == "moment" and (not reaction or not element or design
            or len(note) > 320 or not note.strip().startswith(("I ", "I’", "I'"))):
        raise ValueError("Give a first-person account of a specific interaction, its expected result and impact.")
    if reaction and reaction not in MOODS:
        raise ValueError("Unknown reaction")
    if role not in ROLES or surface not in SURFACES or state not in STATES:
        raise ValueError("Unknown reviewer, surface or event type")
    if type(revision) is not int or not 1 <= revision <= 10000:
        raise ValueError("Use an integer revision")
    if not 0 < len(note.strip()) <= 540 or any(ord(ch) < 32 for ch in note):
        raise ValueError("Use one plain line of at most 540 characters")
    if (ratings is not None) != (state in ("estimate","final")):
        raise ValueError("Estimates and finals require percentage ratings. Other events have none.")
    if ratings is not None:
        ratings = compose(visual, ratings)
    elif visual is not None:
        raise ValueError("Only rate visual design during estimate or final")
    result = score(role, ratings) if ratings is not None else None
    event = dict(time=datetime.now(timezone.utc).isoformat(timespec="milliseconds"),
                 role=role, surface=surface, revision=revision, state=state,
                 note=note.strip(), score=result, rubric=4, visual=visual, ratings=ratings, reasons=reasons, stress=stress,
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
    p.add_argument("--stress", help="What happened under a realistic stress case?")
    p.add_argument("--visual", nargs=len(VISUAL), type=int, help=", ".join(VISUAL))
    p.add_argument("--ratings", nargs=len(CRITERIA)-1, type=int, help=", ".join(CRITERIA[1:]))
    p.add_argument("--reasons", nargs=len(CRITERIA), help="Short observations in criterion order")
    p.add_argument("--element",choices=ELEMENTS)
    p.add_argument("--reaction",choices=MOODS)
    p.add_argument("--design",choices=("clear","revise"))
    record(**vars(p.parse_args()))
