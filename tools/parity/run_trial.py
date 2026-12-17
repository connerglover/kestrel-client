"""Check Kestrel-only encrypted sessions against a fixed, synthetic lane."""
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess

from local_session import fields, read, require, verify_client_trace

ROOT = Path(__file__).resolve().parents[2]
# This is a small fixture specification, never a four-session manifest.
LANE = {
    "evidence": "fixture", "forward_axis": "z", "forward_sign": 1,
    "spawn": {"feet": [8.5, 3, 15.4], "facing": [0, 0], "dimension": 0, "mode": 0},
    "end": [8.5, 3, 16.6], "ticks": 12,
}
PLAN = json.dumps(LANE, sort_keys=True, separators=(",", ":")).encode()


def verify(directory):
    fixture, _ = read(directory / "trial.json")
    fields(fixture, "evidence runs", "fixture fields")
    require(fixture["evidence"] == "fixture", "only synthetic observations allowed")
    runs = fixture["runs"]
    require(type(runs) is list and len(runs) == 2, "expected two independent runs")
    # Use the same comparison path as --client-traces without inventing
    # reference captures, server files or proof of a real login.
    for sequence, run in enumerate(runs, start=2):
        fields(run, "initial reconnect", "trial pair")
        header = {"schema": 1, "sequence": sequence, "evidence": "fixture",
                  "manifest_sha256": sha256(PLAN).hexdigest()}
        expected = {**header, "spawn": LANE["spawn"],
                    "movement": {"saved_feet": LANE["end"], "held_ticks": LANE["ticks"]},
                    "reconnect": {"dimension": 0, "feet": LANE["end"]}}
        verify_client_trace({**header, **run}, expected, LANE)
    require(runs[0] == runs[1], "different results on repeated input")


def main():
    result = subprocess.run(
        ["cargo", "test", "-p", "kestrel-client", "--offline", "--locked", "--test", "play",
         "online::viewport::trial::gpu_trial_records_two_encrypted_walk_and_reconnect_pairs",
         "--", "--exact", "--ignored", "--nocapture"],
        cwd=ROOT, env={**os.environ, "KESTREL_KEEP_TRIAL": "1"},
        stdout=subprocess.PIPE, text=True, encoding="utf-8", errors="replace",
    )
    print(result.stdout, end="")
    result.check_returncode()
    names = re.findall(r"^Kestrel trial: (trial-[a-zA-Z0-9_-]+)$", result.stdout, re.MULTILINE)
    require(len(names) == 1, "missing or ambiguous trial output")
    verify(ROOT / "out" / names[0])
    print(f"Verified two encrypted walk and idle reconnect pairs in out/{names[0]}. "
          "Kestrel fixtures only. No server saves or vanilla comparisons.")


if __name__ == "__main__":
    main()
