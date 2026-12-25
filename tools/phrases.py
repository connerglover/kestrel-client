"""List the interface text that a language is missing: python -B tools/phrases.py [de]

Without a language it lists all of it. Each line is English as the files in
crates/interface/src/words write it, with {} for what changes."""
import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
WORDS = HERE / "crates/interface/src/words"
THEMES = ["themes/kestrel/theme.kui", "themes/kestrel/game.kui"]
CODE = ["apps/launcher/src", "crates/account/src", "crates/bridge/src", "crates/overlay/src",
        "crates/stock/src", "mod/src/kestrel"]
LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"', re.S)


def shown(text):
    """Whether this reads as something for people, not as a name or a value in code."""
    fixed = text.replace("{}", "")
    if "{}{}" in text or not re.search(r"[A-Za-z]{2}", fixed) or "minecraft:" in text:
        return False
    if re.search(r"^[#./\\<]|[<>=_|]|^M\d|\.(kui|json|png|rs|wgsl|ttf)$", fixed):
        return False
    return text[0].isupper() or (text.startswith(("{}", "“")) and " " in text)


def described(value, out):
    """The text in the description of a plugin or of the options."""
    if isinstance(value, list):
        for one in value:
            described(one, out)
    elif isinstance(value, dict):
        for key, one in value.items():
            if key == "choices":
                out.update(c for c in one if isinstance(c, str))
            elif key == "unit" and len(one.strip()) > 2:
                out.add("{}" + one)
            elif isinstance(one, str) and key in ("name", "label", "note", "group", "low", "high"):
                out.add(one)
            else:
                described(one, out)


def code(source, out):
    """Sentences in Rust or Java, without what tests say."""
    source = re.split(r"\n\s*#\[cfg\(test\)\]\n\s*mod ", source)[0]
    source = re.sub(r"^\s*(//|\*|/\*|#\[).*$", "", source, flags=re.M)
    for text in LITERAL.findall(source):
        text = re.sub(r"\\\n\s*", "", text).replace('\\"', '"')
        text = re.sub(r"\{[a-z_0-9.:?]*\}", "{}", text)
        if text[:1].isupper() and (" " in text.strip()):
            # Java adds what changes after the text.
            out.add(text if text == text.rstrip() else text + "{}")


def everything():
    out = set()
    run = ["cargo", "run", "-q", "-p", "kestrel-interface", "--example", "phrases", *THEMES]
    found = subprocess.run(run, cwd=HERE, check=True, capture_output=True, encoding="utf-8")
    out.update(found.stdout.splitlines())
    for path in sorted((HERE / "plugins/client").glob("*.rs")):
        for text in re.findall(r'plugin!\(\s*r(#+)"(.*?)"\1', path.read_text("utf-8"), re.S):
            described(json.loads(text[1]), out)
    described(json.loads((HERE / "crates/overlay/src/game.json").read_text("utf-8")), out)
    for path in sorted((HERE / "shaders").glob("*/pack.json")):
        described(json.loads(path.read_text("utf-8")), out)
    for folder in CODE:
        for path in sorted((HERE / folder).rglob("*.*")):
            if path.suffix in (".rs", ".java") and "walk" not in str(path):
                code(path.read_text("utf-8"), out)
    return sorted(t for t in out if t and shown(t))


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    known = set()
    if len(sys.argv) > 1:
        lines = (WORDS / f"{sys.argv[1]}.txt").read_text("utf-8").splitlines()
        known = {line.split("\t")[0] for line in lines}
    print("\n".join(t for t in everything() if t not in known))
