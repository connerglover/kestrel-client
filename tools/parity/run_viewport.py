"""Exercise two encrypted, socket-free Kestrel runs and check their actual GPU pixels."""
from hashlib import sha256
import os
from pathlib import Path
import re
import subprocess

import frame_evidence
from local_session import read, require, validate_marker_plan

ROOT = Path(__file__).resolve().parents[2]
PLAN = {"schema": 1, "width": 128, "height": 96,
        "marker": [89, 46, 3, 3], "update": [62, 46, 4, 4]}


def verify(directory):
    plan, _ = read(directory / "markers.json")
    validate_marker_plan(plan)
    require(plan == PLAN, "unexpected marker coordinates")
    fixture, _ = read(directory / "fixture.json")
    runs = fixture["runs"]
    require(fixture["evidence"] == "fixture" and len(runs) == 2, "expected two fixture runs")
    for number, run in enumerate(runs, start=1):
        before, after = run["before"], run["after"]
        for stage, state in (("before", 16), ("after", 48)):
            record = run[stage]
            label = f"{number}-{stage}"
            with (directory / f"{label}.png").open("rb") as stream:
                raw = stream.read(frame_evidence.MAX_BYTES + 1)
            digest = sha256(raw).hexdigest()
            require(digest == record["frame_sha256"], f"{label} file digest")
            require(digest == runs[0][stage]["frame_sha256"], f"{label} unstable frame")
            observed = frame_evidence.pixel_digests(frame_evidence.validate_png(raw), plan)
            require(observed["marker"] == record["marker"], f"{label} stationary marker")
            require(observed["update"] == record["block"], f"{label} block pixels")
            require(record["state"] == state, f"{label} unexpected block state")
        require(before["marker"] == after["marker"], "stationary actor changed")
        require(before["block"] != after["block"], "unchanged block pixels")
        require(0 < before["number"] < after["number"], "frame order")
        require(0 < before["section_revision"] < after["section_revision"], "section order")
        require(0 < before["entity_revision"] == after["entity_revision"], "entity batch changed")


def main():
    result = subprocess.run(
        ["cargo", "test", "-p", "kestrel-client", "--offline", "--locked", "--test", "play",
         "online::viewport::gpu_encrypted_viewport_captures", "--", "--exact", "--ignored", "--nocapture"],
        cwd=ROOT, env={**os.environ, "KESTREL_RETAIN_FIXTURE": "1"},
        stdout=subprocess.PIPE, text=True, encoding="utf-8", errors="replace",
    )
    print(result.stdout, end="")
    result.check_returncode()
    names = re.findall(r"^Kestrel fixture: (viewport-[a-zA-Z0-9_-]+)$", result.stdout, re.MULTILINE)
    require(len(names) == 1, "missing or ambiguous fixture output")
    verify(ROOT / "out" / names[0])
    print(f"Verified four GPU frames and eight RGB regions in out/{names[0]}. Kestrel fixtures only.")


if __name__ == "__main__":
    main()
