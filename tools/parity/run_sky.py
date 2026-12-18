"""Verify repeated offscreen daylight changes in an encrypted Kestrel fixture."""
import os
import re
import subprocess

from local_session import digest, fields, integer, read, require
from run_trial import ROOT, pixel, read_pixels

STAGES = ("noon", "rain", "storm", "night", "restored")
SKY = (4, 4, 4, 4)
MARKER = (62, 46, 4, 4)


def verify(directory):
    fixture, _ = read(directory / "sky.json")
    fields(fixture, "schema evidence frames", "sky fixture fields")
    integer(fixture["schema"], 1, 1, "sky fixture schema")
    require(fixture["evidence"] == "fixture", "only synthetic observations allowed")
    frames = fixture["frames"]
    fields(frames, " ".join(STAGES), "sky frame stages")
    pixels = {}
    for stage in STAGES:
        digest(frames[stage], f"{stage} frame SHA-256")
        pixels[stage] = read_pixels(directory / f"{stage}.png", frames[stage])
    require(pixels["noon"] == pixels["restored"], "restored frame differs from noon")

    for name, (left, top, width, height) in (("sky", SKY), ("marker", MARKER)):
        for y in range(top, top + height):
            for x in range(left, left + width):
                previous = None
                for stage in STAGES[:-1]:
                    red, green, blue = pixel(pixels[stage], x, y)
                    if name == "marker":
                        require(red == green == 0 and blue > 0, f"{stage} marker RGB at {x},{y}")
                    else:
                        require(0 < red < green < blue, f"{stage} sky RGB at {x},{y}")
                    require(previous is None or blue < previous,
                            f"{stage} {name} blue did not decrease at {x},{y}")
                    previous = blue
    return pixels


def capture():
    result = subprocess.run(
        ["cargo", "test", "-p", "kestrel-client", "--offline", "--locked", "--test", "play",
         "online::viewport::sky::gpu_encrypted_daylight", "--", "--exact", "--ignored", "--nocapture"],
        cwd=ROOT, env={**os.environ, "KESTREL_KEEP_SKY": "1"},
        stdout=subprocess.PIPE, text=True, encoding="utf-8", errors="replace",
    )
    print(result.stdout, end="")
    result.check_returncode()
    names = re.findall(r"^Kestrel sky: (sky-[a-zA-Z0-9_-]+)$", result.stdout, re.MULTILINE)
    require(len(names) == 1, "missing or ambiguous sky fixture output")
    return ROOT / "out" / names[0]


def main():
    first = capture()
    expected = verify(first)
    second = capture()
    require(first != second, "sky fixture reused its output directory")
    actual = verify(second)
    for stage in STAGES:
        require(expected[stage] == actual[stage], f"{stage} pixels differ across runs")
    print(f"Verified ten GPU frames in out/{first.name} and out/{second.name}. Kestrel fixtures only.")


if __name__ == "__main__":
    main()
