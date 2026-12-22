"""Check actions in a local Playwright trace without displaying typed data or selectors.

A trace can document browser input. It cannot determine whether a task passed.
Use only local traces from the isolated test runs.
"""
import argparse
from collections import Counter
import json
from pathlib import Path
from zipfile import ZipFile

EDITOR = (Path(__file__).resolve().parents[2] / "archive" / "prototypes" / "hud.html").as_uri()
DISPLAY = Path(__file__).with_name("display.html").as_uri()
POINTER = {"mouseClick", "click", "dblclick", "mouseDblclick", "tap", "mouseDown",
           "mouseUp", "mouseWheel", "hover", "selectOption", "dragAndDrop", "check", "uncheck"}
KEYBOARD = {"keyboardPress", "keyboardType", "keyboardDown", "keyboardUp", "press", "type"}
UNSUPPORTED = {"evaluateExpression", "evaluateExpressionHandle", "dispatchEvent",
               "addScriptTag", "addInitScript", "setContent", "evalOnSelector", "evalOnSelectorAll"}


def summarize(path, target, *, viewports=None):
    pending = {}
    sizes = {}
    actions = Counter()
    issues = set()
    with ZipFile(path) as trace, trace.open("trace.trace") as stream:
        for line in stream:
            event = json.loads(line)
            if viewports is not None and event["type"] == "context-options":
                viewport = event.get("options", {}).get("viewport") or {}
                viewports.add((viewport.get("width"), viewport.get("height")))
            if event["type"] in ("frame-snapshot", "screencast-frame"):
                actions[event["type"]] += 1
            if event["type"] == "before":
                method = event["method"]
                params = event.get("params", {})
                if method == "setViewportSize":
                    viewport = params["viewportSize"]
                    sizes[event["callId"]] = (viewport["width"], viewport["height"])
                if method in UNSUPPORTED or params.get("force"):
                    issues.add("manual inspection required for " + method)
                if method == "goto" and params.get("url") != target:
                    issues.add("unexpected navigation")
                pending[event["callId"]] = method
            elif event["type"] == "after":
                method = pending.pop(event["callId"], None)
                if event.get("error"):
                    actions["failed"] += 1
                elif method:
                    actions[method] += 1
                    if viewports is not None and method == "setViewportSize":
                        viewports.add(sizes.pop(event["callId"]))
    if pending:
        issues.add("unfinished calls")
    for method in ("goto", "frame-snapshot", "screencast-frame"):
        if not actions[method]:
            issues.add("missing " + method)
    pointer = sum(actions[m] for m in POINTER)
    keyboard = sum(actions[m] for m in KEYBOARD)
    if not pointer or not keyboard:
        issues.add("missing pointer or keyboard actions")
    print(f"{path.name}  pointer/control {pointer}  keyboard {keyboard}  "
          f"resize {actions['setViewportSize']}  reload {actions['reload']}  "
          f"browser frames {actions['screencast-frame']}  failed calls {actions['failed']}")
    for issue in sorted(issues):
        print("  " + issue)
    return not issues


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native",action="store_true",help="Check the isolated Studio display")
    parser.add_argument("--element", help="Check a walkthrough screen")
    parser.add_argument("--workspace", action="store_true", help="Check the tinted launcher draft")
    parser.add_argument("files", nargs="+", type=Path)
    args = parser.parse_args()
    target = DISPLAY if args.native else EDITOR
    if args.element:
        source = "workspace.html" if args.workspace else "stage.html"
        target = EDITOR.removesuffix("hud.html") + source + "#" + args.element
    results = [summarize(path, target) for path in args.files]
    raise SystemExit(0 if all(results) else 1)
