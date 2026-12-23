"""Make a source: the JSON file that lets others add your plugins to Kestrel.

Put your built .wasm files in one folder and run

    python tools/plugin-source.py FOLDER --name "My plugins"

It writes source.json beside them. Put the folder online, such as in a GitHub
repository, and share the address of source.json. To release an update, build
the plugin again and run the same command. Its version goes up by itself.
"""
import argparse
import hashlib
import json
from pathlib import Path


def number(data, at):
    value = shift = 0
    while True:
        byte = data[at]
        value |= (byte & 127) << shift
        at, shift = at + 1, shift + 7
        if byte < 128:
            return value, at


def about(data):
    """The description that sits in a plugin's file."""
    if data[:4] != b"\0asm":
        raise ValueError("it isn't a WebAssembly file")
    at = 8
    while at < len(data):
        kind = data[at]
        size, at = number(data, at + 1)
        if kind == 0:
            length, start = number(data, at)
            if data[start:start + length] == b"kestrel":
                return json.loads(data[start + length:at + size])
        at += size
    raise ValueError("it has no Kestrel description")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--name", help="what the source is called")
    parser.add_argument("--note", help="one sentence about it")
    parser.add_argument("--author", help="who made the plugins")
    args = parser.parse_args()
    file = args.folder / "source.json"
    old = json.loads(file.read_text("utf-8")) if file.exists() else {}
    name = args.name or old.get("name")
    if not name:
        parser.error("give the source a --name")
    before = {p["id"]: p for p in old.get("plugins", [])}
    plugins = []
    for path in sorted(args.folder.glob("*.wasm")):
        data = path.read_bytes()
        if len(data) > 512 * 1024:
            parser.exit(1, f"{path.name} is larger than 512 KB.\n")
        try:
            says = about(data)
        except (ValueError, IndexError) as e:
            parser.exit(1, f"{path.name} can't be used: {e}.\n")
        digest = hashlib.sha256(data).hexdigest()
        was = before.get(says["id"], {})
        version = was.get("version", "1.0.0")
        if was and was["sha256"] != digest:
            parts = version.split(".")
            version = ".".join([*parts[:-1], str(int(parts[-1]) + 1)])
        plugins.append({
            "id": says["id"], "name": says["name"], "note": says["note"],
            "author": args.author or was.get("author", ""), "version": version,
            "file": path.name, "sha256": digest,
            "reads": says.get("reads", []), "changes": says.get("changes", []),
        })
    made = {"kestrel": 1, "name": name, "note": args.note or old.get("note", ""), "plugins": plugins}
    file.write_text(json.dumps(made, indent=2, ensure_ascii=False) + "\n", "utf-8", newline="\n")
    print(f"{len(plugins)} plugin{'s' * (len(plugins) != 1)} in {file}")


if __name__ == "__main__":
    main()
