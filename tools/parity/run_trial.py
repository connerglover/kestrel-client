"""Check Kestrel-only encrypted sessions against a fixed, synthetic lane."""
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess

from frame_evidence import MAX_BYTES, unfilter, validate_png
from local_session import digest, fields, integer, read, require, verify_client_trace

ROOT = Path(__file__).resolve().parents[2]
# This is a small fixture specification, never a four-session manifest.
LANE = {
    "evidence": "fixture", "forward_axis": "z", "forward_sign": 1,
    "spawn": {"feet": [8.5, 3, 15.4], "facing": [0, 0], "dimension": 0, "mode": 0},
    "end": [8.5, 3, 16.6], "ticks": 12,
}
PLAN = json.dumps(LANE, sort_keys=True, separators=(",", ":")).encode()
WIDTH = 128
HEIGHT = 96
INITIAL = ("before", "override", "fallback", "after", "hidden", "walked")
RECONNECT = ("empty", "restored")
STAGES = INITIAL + RECONNECT
RESOURCE_REVISIONS = dict(zip(STAGES, (1, 2, 3, 3, 3, 3, 1, 1)))
OBSERVED = {"before": 48, "override": 48, "fallback": 48, "after": 16, "restored": 16}
CENTER_CHANNEL = {"before": 2, "override": 1, "fallback": 2}


def read_pixels(path, expected_hash):
    with path.open("rb") as stream:
        raw = stream.read(MAX_BYTES + 1)
    require(sha256(raw).hexdigest() == expected_hash, f"{path.name} file digest")
    width, height, channels, rows = validate_png(raw)
    require((width, height) == (WIDTH, HEIGHT), f"{path.name} frame dimensions")
    row_bytes = width * channels
    stride = 1 + row_bytes
    previous = bytearray(row_bytes)
    pixels = bytearray()
    for offset in range(0, len(rows), stride):
        row = bytearray(rows[offset + 1:offset + stride])
        unfilter(row, previous, channels, rows[offset])
        if channels == 4:
            require(row[3::4].count(255) == width, f"{path.name} alpha")
            for start in range(0, row_bytes, channels):
                pixels.extend(row[start:start + 3])
        else:
            pixels.extend(row)
        previous = row
    return bytes(pixels)


def pixel(pixels, x, y):
    index = 3 * (y * WIDTH + x)
    return tuple(pixels[index:index + 3])


def check_actor(visible, hidden, x, bounds, min_pixels, stage):
    # Compare frames at the same pose, with identical terrain and lighting.
    changed = {(px, py) for py in range(HEIGHT) for px in range(WIDTH)
               if pixel(visible, px, py) != pixel(hidden, px, py)}
    marker = {(px, py) for py in (47, 48) for px in (x, x + 1)}
    require(marker <= changed and len(changed) >= min_pixels, f"{stage} actor coverage")
    left, top, right, bottom = bounds
    require(all(left <= px < right and top <= py < bottom for px, py in changed),
            f"{stage} actor bounds")
    for px, py in marker:
        wool_r, wool_g, wool_b = pixel(visible, px, py)
        sky_r, sky_g, sky_b = pixel(hidden, px, py)
        require(wool_r > wool_g > wool_b and sky_r < sky_g < sky_b, f"{stage} actor RGB")
    return changed


def check_resource_pixels(before, override, context):
    # The near block is the only blue texture in the projected marker bounds.
    # Require its complete recoloring and preserve every pixel outside it.
    coverage = 0
    for y in range(HEIGHT):
        for x in range(WIDTH):
            old = pixel(before, x, y)
            new = pixel(override, x, y)
            if 53 <= x < 75 and 37 <= y < 59 and old[0] == old[1] == 0 and old[2] > 0:
                require(new == (0, old[2], 0), f"{context} override marker RGB")
                coverage += 1
            else:
                require(new == old, f"{context} override changed pixels outside the marker")
    require(coverage >= 300, f"{context} resource marker coverage")


def verify_frames(directory, frames, number):
    context = f"run {number}"
    fields(frames, " ".join(STAGES), f"{context} frame stages")
    pixels = {}
    for stage in STAGES:
        record = frames[stage]
        label = f"{number}-{stage}"
        fields(record, "number resource_revision frame_sha256 observation", f"{label} metadata")
        integer(record["number"], 1, 2**64 - 1, f"{label} frame number")
        revision = RESOURCE_REVISIONS[stage]
        integer(record["resource_revision"], revision, revision, f"{label} resource revision")
        digest(record["frame_sha256"], f"{label} frame SHA-256")
        observation = record["observation"]
        if stage in OBSERVED:
            fields(observation, "state section_revision entity_revision", f"{label} observation")
            state = OBSERVED[stage]
            integer(observation["state"], state, state, f"{label} block state")
            for key in ("section_revision", "entity_revision"):
                integer(observation[key], 1, 2**64 - 1, f"{label} {key}")
        else:
            require(observation is None, f"{label} unexpected observation")
        pixels[stage] = read_pixels(directory / f"{label}.png", record["frame_sha256"])

        channel = CENTER_CHANNEL.get(stage, 0)
        for y in range(46, 50):
            for x in range(62, 66):
                rgb = pixel(pixels[stage], x, y)
                require(rgb[channel] > 100 and sum(rgb) == rgb[channel],
                        f"{label} center block RGB")

    for session in (INITIAL, RECONNECT):
        require(all(frames[a]["number"] < frames[b]["number"] for a, b in zip(session, session[1:])),
                f"{context} frame order")
    before = frames["before"]["observation"]
    for stage in ("override", "fallback"):
        require(frames[stage]["observation"] == before, f"{context} {stage} observation changed")
    require(frames["fallback"]["frame_sha256"] == frames["before"]["frame_sha256"],
            f"{context} fallback PNG differs from before")
    check_resource_pixels(pixels["before"], pixels["override"], context)

    after = frames["after"]["observation"]
    require(before["section_revision"] < after["section_revision"], f"{context} section revision")
    require(before["entity_revision"] == after["entity_revision"], f"{context} entity revision")

    actor = check_actor(pixels["after"], pixels["hidden"], 92, (82, 38, 106, 67), 400,
                        f"{context} initial")
    require(all(pixel(pixels["before"], x, y) == pixel(pixels["after"], x, y) for x, y in actor),
            f"{context} stationary actor RGB")
    old_edge = pixel(pixels["hidden"], 75, 48)
    new_edge = pixel(pixels["walked"], 75, 48)
    require(old_edge[0] < old_edge[1] < old_edge[2]
            and new_edge == pixel(pixels["walked"], 64, 48), f"{context} movement pixel")
    require(pixels["walked"] == pixels["empty"], f"{context} fresh reconnect RGB")
    check_actor(pixels["restored"], pixels["empty"], 102, (87, 35, 124, 74), 900,
                f"{context} restored")
    return pixels


def verify(directory):
    fixture, _ = read(directory / "trial.json")
    fields(fixture, "evidence runs frames", "fixture fields")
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
    frames = fixture["frames"]
    require(type(frames) is list and len(frames) == 2, "expected two independent frame sets")
    first, second = (verify_frames(directory, run, number) for number, run in enumerate(frames, 1))
    for stage in STAGES:
        require(first[stage] == second[stage], f"{stage} pixels differ across runs")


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
    print(f"Verified two encrypted walk and idle reconnect pairs and {2 * len(STAGES)} GPU frames "
          f"in out/{names[0]}. "
          "Kestrel fixtures only. No server saves or vanilla comparisons.")


if __name__ == "__main__":
    main()
