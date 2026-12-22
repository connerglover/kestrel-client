"""Portable smoke harness tests. No package executable or GPU is used."""
from contextlib import redirect_stderr, redirect_stdout
from hashlib import sha256
from io import StringIO
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from tools import smoke_cli, test_verify_dev


LEGACY_HELP = (
    b"  kestrel export-style ROOT       Export both styles\n"
    b"  kestrel preview-style           Inspect a document\n"
    b"  kestrel import-style ROOT NAME  Import both styles\n"
)
SELECTIVE_HELP = (
    b"  kestrel export-style ROOT [fps|keys]       Export HUD styles as JSON\n"
    b"  kestrel preview-style [fps|keys]           Inspect a style document on stdin\n"
    b"  kestrel import-style ROOT NAME [fps|keys]  Create an unselected profile from stdin\n"
)
DISPLAY_HELP = b"  kestrel displays ROOT [both|fps|keys|off]  Choose HUD displays\n"
REPARENT_HELP = b"  kestrel reparent ROOT ID PARENT|none  Change or remove a profile parent\n"
REPARENT_ROOT = "reparent profiles"
HOST_HELP = b"  kestrel check-host hud|world        Check up to 64 KiB of declarations from stdin\n"
UNVERIFIED = b"Declarations match. Host unverified. Gameplay and sign-in unavailable.\n"
POLICY_HELP = b"  kestrel server-policy ROOT CONTEXT  Compare profile displays with offline restrictions\n"
PROBE_HELP = b"  kestrel probe ROOT OUTPUT.bmp [--server CONTEXT]  Run a headless diagnostic\n"
WARNINGS = {
    "unknown": "Unknown destination. Server rules are unverified.",
    "proxy": "Proxy destination. The final server is unverified.",
    "changed": "Changed destination. Previous permissions no longer apply.",
    "hypixel": "Hypixel rules apply in lobbies too. Kestrel is awaiting feature review.",
    "minemen": "Minemen Club prohibits unfair advantages. Display permissions are unverified.",
    "bedwars-practice": "Bedwars Practice modification rules are unverified.",
    "unsupported": "Unsupported destination. No applicable policy is available.",
    "expired": "Expired server policy. Review the current rules before use.",
}


class SmokeTests(unittest.TestCase):
    def setUp(self):
        # Keep all writes under an isolated output root, including the ZIP.
        out = smoke_cli.package_dev.ROOT / "out"
        out.mkdir(exist_ok=True)
        case = self.enterContext(tempfile.TemporaryDirectory(dir=out))
        self.home = Path(case)
        self.zip = self.home / "fixture.zip"
        self.fixture = test_verify_dev.VerifyTests().fixture
        self.zip.write_bytes(self.fixture())
        self.digest = sha256(self.zip.read_bytes()).hexdigest()
        self.enterContext(patch.object(smoke_cli.package_dev, "ROOT", self.home))
        # Simulate only smoke_cli's OS check so pathlib and the verifier use
        # the actual platform's filesystem and path validation.
        self.platform = SimpleNamespace(name="nt", environ={"PRIVATE_MARKER": "not inherited"})
        self.enterContext(patch.object(smoke_cli, "os", self.platform))
        self.enterContext(patch.object(subprocess, "CREATE_NO_WINDOW", 0x08000000, create=True))
        self.launch = self.enterContext(patch.object(subprocess, "run", autospec=True))
        self.output = self.enterContext(redirect_stdout(StringIO()))
        self.errors = self.enterContext(redirect_stderr(StringIO()))

    def invoke(self, *args):
        with patch.object(sys, "argv", ["smoke_cli.py", str(self.zip), *args]):
            smoke_cli.main()

    def rejected(self, reason, *args, code=1):
        with self.assertRaises(SystemExit) as failed:
            self.invoke(*args)
        self.assertEqual(failed.exception.code, code)
        self.assertIn(reason, self.errors.getvalue())
        self.launch.assert_not_called()
        self.assertFalse((self.home / "out").exists())

    def test_digest_is_mandatory(self):
        self.rejected("--sha256", code=2)

    def test_wrong_digest_blocks_extraction(self):
        self.rejected("Expected ZIP SHA-256 differs", "--sha256", "0" * 64)

    def test_matching_digest_does_not_bypass_payload_verification(self):
        def tamper(doc):
            doc["files"]["kestrel.exe"]["sha256"] = "0" * 64

        raw = self.fixture(edit=tamper)
        self.zip.write_bytes(raw)
        self.rejected("SHA-256 mismatch for kestrel.exe", "--sha256", sha256(raw).hexdigest())

    def test_input_replaced_after_verification(self):
        verify = smoke_cli.verify_dev.verify

        def swap(path, expected):
            result = verify(path, expected)
            path.write_bytes(self.fixture(notices=True))
            return result

        with patch.object(smoke_cli.verify_dev, "verify", side_effect=swap):
            self.rejected("Archive changed after verification", "--sha256", self.digest)

    def test_non_windows_host_refuses_before_launch(self):
        self.platform.name = "posix"
        self.rejected("requires Windows", "--sha256", self.digest)

    def host_reply(self, command, data):
        """Model only the declared smoke cases. Check the supplied offers independently."""
        self.assertIn(command[2:], (["hud"], ["world"]))
        mode = command[2]
        try:
            offer = json.loads(data)
        except json.JSONDecodeError:
            self.assertIn(b"PRIVATE_MARKER", data)
            return subprocess.CompletedProcess(command, 1, b"", b"Kestrel: invalid host offer\n")

        rev = {"major": 1, "minor": 0}
        hooks = {"OfflineRights", "NativeSession", "WorldPersistence", "ResourcePacks",
                 "TrustedActions", "FrameSnapshots", "SharedHud", "Disconnect"}
        capabilities = offer.pop("capabilities")
        names = [entry["name"] for entry in capabilities]
        has_graph = "WorldGraph" in names
        self.assertCountEqual(names, hooks | ({"WorldGraph"} if has_graph else set()))
        for entry in capabilities:
            self.assertEqual(entry, {"name": entry["name"], "version": rev})
        version = offer.pop("game_version")
        self.assertIn(version, ("1.8.8", "1.8.9"))
        self.assertEqual(offer, {"schema": 1, "edition": "Java", "runtime": "NativeRust", "abi": rev})
        if version != "1.8.9":
            reason = b"Game"
        elif mode == "world" and not has_graph:
            reason = b"Missing(WorldGraph)"
        else:
            return subprocess.CompletedProcess(command, 0, UNVERIFIED, b"")
        message = b"Kestrel: Incompatible host declarations: " + reason + b"\n"
        return subprocess.CompletedProcess(command, 1, b"", message)

    def reparent_steps(self):
        style = smoke_cli.STYLE
        alternate = style.replace(b"#f1aa44", b"#2468ac")
        edited = style.replace(b"#f1aa44", b"#abcdef")
        rows = b"  1  Default\n  2  Alternate\n* 3  Child"
        # Expected command, stdin and stdout for the isolated profile tree.
        return [
            (["init"], b"", b""),
            (["apply"], style, b""),
            (["create", "Alternate"], b"", b""),
            (["select", "2"], b"", b""),
            (["apply"], alternate, b""),
            (["create", "Child", "1"], b"", b""),
            (["select", "3"], b"", b""),
            (["show"], b"", style),
            (["reparent", "3", "2"], b"", b""),
            (["list"], b"", rows + b" (parent 2)\n"),
            (["show"], b"", alternate),
            (["reparent", "2", "3"], b"", b""),
            (["select", "2"], b"", b""),
            (["apply"], edited, b""),
            (["select", "3"], b"", b""),
            (["show"], b"", edited),
            (["reparent", "3", "none"], b"", b""),
            (["list"], b"", rows + b"\n"),
            (["select", "2"], b"", b""),
            (["apply"], style, b""),
            (["select", "3"], b"", b""),
            (["show"], b"", edited),
        ]

    def stub(self, gpu_label=b"readbacks", help_text=LEGACY_HELP):
        # Scripted stdout and exit statuses model the CLI contract only.
        style = smoke_cli.STYLE
        fps = b"#fps { color: #f1aa44; }\n"
        preview = fps + b"#keys { y: 72px; }\n"
        export = json.dumps({"format": "kestrel.style.v1", "kss": preview.decode()}).encode()
        single = {
            key: json.dumps({"format": "kestrel.style.v2", "selection": key, "kss": kss}).encode()
            for key, kss in (("fps", fps.decode()), ("keys", "#keys { x: 8px; }\n"))
        }
        override = style.replace(b"#f1aa44", b"#123456")
        # First read and three post-rejection reads of each saved selection.
        shows = iter([style] + [override] * 4 + [style] * 4 +
                     [style] * (2 if SELECTIVE_HELP in help_text else 1) +
                     [b"#345678", b"#345678", preview, preview])
        calls = []
        selected = "1"
        displays = {}
        reparent = iter(self.reparent_steps())

        def respond(command, *, cwd, env, input, capture_output, timeout, creationflags):
            nonlocal selected
            exe, action, *args = command
            calls.append(action)
            self.assertEqual(cwd.parent, self.home / "out")
            self.assertEqual(exe, cwd / "kestrel.exe")
            self.assertEqual(exe.read_bytes(), b"fixture-kestrel.exe")
            self.assertNotIn("PRIVATE_MARKER", env)
            self.assertEqual(env["TEMP"], str(cwd))
            self.assertTrue(capture_output and timeout > 0)
            self.assertEqual(creationflags, 0x08000000)
            if action == "check-host":
                self.assertIn(HOST_HELP, help_text)
                self.assertFalse((cwd / smoke_cli.ROOT).exists())
                return self.host_reply(command, input)
            if args[:1] == [REPARENT_ROOT]:
                self.assertIn(REPARENT_HELP, help_text)
                self.assertFalse((cwd / smoke_cli.ROOT).exists())
                expected, source, stdout = next(reparent)
                self.assertEqual([action, *args[1:]], expected)
                self.assertEqual(input, source)
                profile = cwd / REPARENT_ROOT
                if action == "init":
                    profile.mkdir()
                    (profile / "manifest.json").write_bytes(b"reparent fixture")
                if expected == ["reparent", "2", "3"]:
                    return subprocess.CompletedProcess(command, 1, b"", b"Kestrel: invalid profile parent\n")
                return subprocess.CompletedProcess(command, 0, stdout, b"")
            if action not in ("preview-style", "--help"):
                self.assertEqual(args[0], smoke_cli.ROOT)
            profile = cwd / smoke_cli.ROOT
            response = b""
            reject = False
            if action == "--help":
                self.assertEqual(args, [])
                response = help_text
            elif action == "init":
                reject = profile.exists()
                if not reject:
                    profile.mkdir()
                    (profile / "manifest.json").write_bytes(b"fixture state")
                    (profile / "safety").write_bytes(b"CLOSED")
            elif action == "apply":
                reject = input != style
            elif action == "show":
                response = next(shows)
            elif action == "rename":
                reject = args[1:] == ["3", "child"]
                if not reject:
                    self.assertEqual(args[1:], ["1", "Practice EU"])
            elif action == "list":
                response = b"  1  Practice EU\n* 2  Child (parent 1)\n"
            elif action == "select":
                selected = args[1]
            elif action == "displays":
                self.assertIn(DISPLAY_HELP, help_text)
                if len(args) > 1:
                    self.assertIn(args[1], ("both", "fps", "keys", "off"))
                    displays[selected] = args[1]
                    (profile / "manifest.json").write_bytes(json.dumps(displays).encode())
                response = f"Displays: {displays.get(selected, 'both')}\n".encode()
            elif action == "export-style":
                response = single[args[1]] if len(args) > 1 else export
            elif action == "preview-style":
                if args:
                    self.assertEqual(args, ["fps"])
                    self.assertIn(input, (single["fps"], export))
                    response = fps
                else:
                    self.assertEqual(input, export)
                    response = preview
            elif action == "import-style":
                if len(args) > 2:
                    self.assertEqual(args[1:], ["FPS only", "fps"])
                    self.assertEqual(input, single["fps"])
                else:
                    self.assertEqual(input, export)
                reject = args[1] == "SNAPSHOT"
            elif action == "server-policy" or (action == "probe" and "--server" in args):
                self.assertIn(b"--server", help_text)
                self.assertEqual(input, b"")
                context = args[-1]
                self.assertIn(context, WARNINGS)
                warning = WARNINGS[context] + " Optional displays are disabled."
                if action == "probe":
                    self.assertEqual(args[1:], [f"denied-{context}.bmp", "--server", context])
                    self.assertFalse((cwd / args[1]).exists())
                    return subprocess.CompletedProcess(command, 1, b"", f"Kestrel: {warning}\n".encode())
                self.assertEqual(args[1:], [context])
                mode = displays.get(selected, "both")
                response = (f"Profile displays: {mode}\nEligible displays: off\n{warning}\n"
                            "Offline review only. Rules can change and server penalties remain possible.\n").encode()
            elif action == "probe":
                image = cwd / args[1]
                mode = displays.get(selected, "both")
                reject = mode == "off" or image.exists()
                if not reject:
                    bmp = bytearray(54 + 640 * 180 * 3)
                    bmp[:2] = b"BM"
                    struct.pack_into("<iiHH", bmp, 18, 640, 180, 1, 24)
                    bmp[-1] = 1
                    image.write_bytes(bmp)
                    response = b"Offscreen diagnostic\n55 completed GPU " + gpu_label + b" \xc2\xb7 110 per second\n"
                    if mode == "fps":
                        response += b"FPS guest only\n"
                    elif mode == "keys":
                        response += b"Keys guest only\n"
            else:
                self.assertIn(action, {"create", "set", "inherit-style"})
            return subprocess.CompletedProcess(command, int(reject), response,
                                               b"denied" if reject else b"")

        self.launch.side_effect = respond
        return calls

    def test_verified_package_with_stubbed_profile_workflow(self):
        calls = self.stub()
        self.invoke("--sha256", self.digest)
        self.assertEqual(calls[0], "--help")
        self.assertNotIn("check-host", calls)
        self.assertNotIn("reparent", calls)
        self.assertIn("Reparent checks skipped", self.output.getvalue())
        self.assertIn("Host declaration checks skipped", self.output.getvalue())
        self.assertIn("Selective style checks skipped", self.output.getvalue())
        self.assertIn("Display selection checks skipped", self.output.getvalue())
        self.assertNotIn("displays", calls)
        for call in self.launch.call_args_list:
            self.assertTrue({"fps", "keys"}.isdisjoint(call.args[0][2:]) or call.args[0][1] == "set")
        self.assertIn("inherit-style", calls)
        self.assertEqual(calls.count("rename"), 2)
        self.assertEqual(calls.count("import-style"), 2)
        inputs = [call.kwargs["input"] for call in self.launch.call_args_list
                  if call.args[0][1] == "apply"]
        self.assertEqual(inputs[1:-1], [b"", b" \t\r\n", "\u2003".encode()] * 2)
        self.assertNotIn("probe", calls)
        self.assertIn("GPU probe skipped", self.output.getvalue())

    def test_reparent_cycle_and_detach_use_an_isolated_profile_tree(self):
        for help_text in (LEGACY_HELP, SELECTIVE_HELP + DISPLAY_HELP + HOST_HELP):
            with self.subTest(help_text=help_text):
                self.launch.reset_mock()
                self.stub(help_text=help_text + REPARENT_HELP)
                self.invoke("--sha256", self.digest)
                commands = [call.args[0][1:] for call in self.launch.call_args_list]
                first = commands.index(["init", REPARENT_ROOT])
                main = commands.index(["init", smoke_cli.ROOT])
                expected = [[cmd[0], REPARENT_ROOT, *cmd[1:]] for cmd, _, _ in self.reparent_steps()]
                self.assertEqual(commands[first:main], expected)
                self.assertTrue(all(REPARENT_ROOT not in cmd for cmd in commands[main:]))
        self.assertEqual(self.output.getvalue().count("Passed profile reparenting"), 2)

    def test_incomplete_or_duplicate_reparent_help_stops_before_init(self):
        for hint in (REPARENT_HELP.replace(b"|none", b""), REPARENT_HELP * 2):
            with self.subTest(hint=hint):
                calls = self.stub(help_text=LEGACY_HELP + hint)
                with self.assertRaises(SystemExit) as failed:
                    self.invoke("--sha256", self.digest)
                self.assertEqual(failed.exception.code, 1)
                self.assertEqual(calls, ["--help"])
                self.assertIn("Incomplete reparent help", self.errors.getvalue())

    def test_reparent_and_detach_smoke_detect_bad_state(self):
        for fault, expected in (
            ("show1", "Initial parent style mismatch"),
            ("list1", "Reparent changed profile links or selection"),
            ("show2", "Reparented child lost inherited style"),
            ("cycle", "reparent exited unexpectedly"),
            ("write", "Rejected cycle changed profiles"),
            ("show3", "Reparented child stopped inheriting"),
            ("list2", "Detach changed profile links or selection"),
            ("show4", "Detached style did not persist"),
        ):
            with self.subTest(fault=fault):
                calls = self.stub(help_text=LEGACY_HELP + REPARENT_HELP)
                respond = self.launch.side_effect

                def faulty(command, **kwargs):
                    result = respond(command, **kwargs)
                    action = command[1]
                    if command[2:3] != [REPARENT_ROOT]:
                        return result
                    if command[1:] == ["reparent", REPARENT_ROOT, "2", "3"]:
                        if fault == "cycle":
                            return subprocess.CompletedProcess(command, 0, b"", b"")
                        if fault == "write":
                            (kwargs["cwd"] / REPARENT_ROOT / "manifest.json").write_bytes(b"changed")
                    elif fault == f"{action}{calls.count(action)}":
                        if action == "show":
                            result.stdout += b"/* unexpected */"
                        elif fault == "list2":
                            result.stdout = result.stdout.replace(b"Child", b"Child (parent 2)")
                        else:
                            result.stdout = result.stdout.replace(b"* 3", b"  3")
                    return result

                self.launch.side_effect = faulty
                previous = self.errors.tell()
                with self.assertRaises(SystemExit) as failed:
                    self.invoke("--sha256", self.digest)
                self.assertEqual(failed.exception.code, 1)
                self.assertIn(expected, self.errors.getvalue()[previous:])
                self.assertEqual(calls.count("init"), 1)

    def test_host_capabilities_checked_before_profile_init(self):
        calls = self.stub(help_text=LEGACY_HELP + HOST_HELP)
        self.invoke("--sha256", self.digest)
        self.assertEqual(calls[:7], ["--help"] + ["check-host"] * 5 + ["init"])
        self.assertIn("Passed offline HUD and world declaration checks. Host remains unverified.",
                      self.output.getvalue())
        cases = []
        for call in self.launch.call_args_list:
            command = call.args[0]
            if command[1] != "check-host":
                continue
            data = call.kwargs["input"]
            if b"PRIVATE_MARKER" in data:
                cases.append((command[2], "malformed", False))
                continue
            offer = json.loads(data)
            graph = any(item["name"] == "WorldGraph" for item in offer["capabilities"])
            cases.append((command[2], offer["game_version"], graph))
        self.assertCountEqual(cases, [
            ("hud", "1.8.9", False), ("world", "1.8.9", True),
            ("hud", "1.8.8", False), ("world", "1.8.9", False),
            ("hud", "malformed", False),
        ])

    def test_incomplete_or_duplicate_host_help_stops_before_init(self):
        for help_line in (HOST_HELP.replace(b"hud|world", b"hud"), HOST_HELP * 2):
            with self.subTest(help_line=help_line):
                calls = self.stub(help_text=LEGACY_HELP + help_line)
                with self.assertRaises(SystemExit) as failed:
                    self.invoke("--sha256", self.digest)
                self.assertEqual(failed.exception.code, 1)
                self.assertEqual(calls, ["--help"])
                self.assertIn("Incomplete host check help", self.errors.getvalue())

    def test_host_checks_reject_false_acceptance_and_misleading_diagnostics(self):
        for fault in ("claim", "extra", "warning", "incompatible", "version", "missing",
                      "malformed", "reason", "leak", "partial"):
            with self.subTest(fault=fault):
                calls = self.stub(help_text=SELECTIVE_HELP + HOST_HELP)
                respond = self.launch.side_effect

                def faulty(command, **kwargs):
                    result = respond(command, **kwargs)
                    if command[1] != "check-host":
                        return result
                    if result.returncode == 0:
                        if fault == "claim":
                            result.stdout = b"Host verified. Gameplay enabled.\n"
                        elif fault == "extra":
                            result.stdout += b"Sign-in available.\n"
                        elif fault == "warning":
                            result.stderr = b"unexpected warning\n"
                        elif fault == "incompatible":
                            result.returncode = 1
                    elif ((fault == "version" and b": Game" in result.stderr)
                          or (fault == "missing" and b"Missing(WorldGraph)" in result.stderr)
                          or (fault == "malformed" and b"PRIVATE_MARKER" in kwargs["input"])):
                        return subprocess.CompletedProcess(command, 0, UNVERIFIED, b"")
                    elif fault == "reason":
                        result.stderr = b"Kestrel: unrelated error\n"
                    elif fault == "leak" and b"PRIVATE_MARKER" in kwargs["input"]:
                        result.stderr += kwargs["input"]
                    elif fault == "partial":
                        result.stdout = UNVERIFIED
                    return result

                self.launch.side_effect = faulty
                previous = self.errors.tell()
                with self.assertRaises(SystemExit) as failed:
                    self.invoke("--sha256", self.digest)
                self.assertEqual(failed.exception.code, 1)
                self.assertIn("check-host", calls)
                self.assertNotIn("init", calls)
                diagnostics = self.errors.getvalue()[previous:]
                if fault in ("claim", "extra", "warning"):
                    self.assertIn("Invalid host check response", diagnostics)
                elif fault in ("incompatible", "version", "missing", "malformed"):
                    self.assertIn("check-host exited unexpectedly", diagnostics)
                else:
                    self.assertIn("Unexpected rejection output from check-host", diagnostics)
                self.assertNotIn("PRIVATE_MARKER", diagnostics + self.output.getvalue())

    def test_server_probe_help_enables_all_denials_even_without_gpu(self):
        for gpu in (False, True):
            with self.subTest(gpu=gpu):
                self.launch.reset_mock()
                bare = PROBE_HELP.replace(b"[--server CONTEXT]", b"--server CONTEXT")
                help_text = bare if not gpu else PROBE_HELP + POLICY_HELP + DISPLAY_HELP + HOST_HELP
                self.stub(help_text=LEGACY_HELP + help_text)
                self.invoke("--sha256", self.digest, *(["--gpu"] if gpu else []))
                commands = [call.args[0][1:] for call in self.launch.call_args_list]
                probes = [cmd for cmd in commands if "--server" in cmd]
                self.assertCountEqual([cmd[-1] for cmd in probes], WARNINGS)
                reports = [cmd for cmd in commands if cmd[0] == "server-policy"]
                self.assertEqual(len(reports), len(probes))
                for cmd in probes:
                    self.assertEqual(commands[commands.index(cmd) + 1], ["server-policy", smoke_cli.ROOT, cmd[-1]])
                if not gpu:
                    self.assertEqual(probes, [cmd for cmd in commands if cmd[0] == "probe"])
        self.assertEqual(self.output.getvalue().count("Passed offline probe refusal"), 2)

    def test_legacy_server_policy_does_not_imply_probe_support(self):
        old_probe = PROBE_HELP.replace(b" [--server CONTEXT]", b"")
        calls = self.stub(help_text=LEGACY_HELP + POLICY_HELP + old_probe)
        self.invoke("--sha256", self.digest)
        self.assertNotIn("probe", calls)
        self.assertNotIn("server-policy", calls)
        self.assertIn("init", calls)
        self.assertIn("Server probe checks skipped", self.output.getvalue())

    def test_incomplete_server_probe_help_stops_before_init(self):
        for hint in (PROBE_HELP.replace(b" CONTEXT", b""), PROBE_HELP * 2):
            with self.subTest(hint=hint):
                calls = self.stub(help_text=LEGACY_HELP + POLICY_HELP + hint)
                with self.assertRaises(SystemExit) as failed:
                    self.invoke("--sha256", self.digest)
                self.assertEqual(failed.exception.code, 1)
                self.assertEqual(calls, ["--help"])
                self.assertIn("Incomplete server probe help", self.errors.getvalue())

    def test_server_probe_refusal_and_restart_must_be_clean(self):
        for fault, expected in (
            ("allowed", "probe exited unexpectedly"),
            ("stdout", "Unexpected rejection output from probe"),
            ("wrong-reason", "Unexpected rejection output from probe"),
            ("file", "Restricted probe created output or changed profiles"),
            ("manifest", "Restricted probe created output or changed profiles"),
            ("safety", "Restricted probe created output or changed profiles"),
            ("touched", "Restricted probe created output or changed profiles"),
            ("saved", "Invalid offline server policy response"),
            ("eligible", "Invalid offline server policy response"),
            ("warning", "Invalid offline server policy response"),
            ("stderr", "Invalid offline server policy response"),
            ("review-write", "Invalid offline server policy response"),
        ):
            with self.subTest(fault=fault):
                calls = self.stub(help_text=LEGACY_HELP + PROBE_HELP + POLICY_HELP + DISPLAY_HELP)
                respond = self.launch.side_effect

                def faulty(command, **kwargs):
                    result = respond(command, **kwargs)
                    if command[-1] != "proxy":
                        return result
                    if command[1] == "probe":
                        if fault == "allowed":
                            return subprocess.CompletedProcess(command, 0, b"", b"")
                        if fault == "stdout":
                            result.stdout = b"Started workers.\n"
                        elif fault == "wrong-reason":
                            result.stderr = result.stderr.replace(b"Proxy", b"Unknown")
                        elif fault == "file":
                            (kwargs["cwd"] / command[3]).write_bytes(b"unexpected")
                        elif fault in ("safety", "manifest"):
                            name = "safety" if fault == "safety" else "manifest.json"
                            (kwargs["cwd"] / smoke_cli.ROOT / name).write_bytes(b"changed")
                        elif fault == "touched":
                            # Simulate a display lease that closed before the smoke checker reopens it.
                            os.utime(kwargs["cwd"] / smoke_cli.ROOT / "safety", (946684800, 946684800))
                    elif command[1] == "server-policy":
                        if fault == "saved":
                            result.stdout = result.stdout.replace(b"both", b"off")
                        elif fault == "eligible":
                            result.stdout = result.stdout.replace(b"displays: off", b"displays: fps")
                        elif fault == "warning":
                            result.stdout = result.stdout.replace(b"penalties remain possible", b"play is safe")
                        elif fault == "stderr":
                            result.stderr = b"PRIVATE_MARKER"
                        elif fault == "review-write":
                            (kwargs["cwd"] / smoke_cli.ROOT / "manifest.json").write_bytes(b"changed")
                    return result

                self.launch.side_effect = faulty
                previous = self.errors.tell()
                with self.assertRaises(SystemExit) as failed:
                    self.invoke("--sha256", self.digest, "--gpu")
                self.assertEqual(failed.exception.code, 1)
                self.assertIn(expected, self.errors.getvalue()[previous:])
                self.assertNotIn("PRIVATE_MARKER", self.errors.getvalue() + self.output.getvalue())
                self.assertNotIn("displays", calls)

    def test_selective_exchange_and_default_keys_before_probe(self):
        calls = self.stub(help_text=SELECTIVE_HELP)
        self.invoke("--sha256", self.digest, "--gpu")
        commands = [call.args[0][1:] for call in self.launch.call_args_list]
        root = smoke_cli.ROOT
        self.assertEqual(commands[:3], [["--help"], ["init", root], ["export-style", root, "keys"]])
        filtered = [json.loads(call.kwargs["input"])["format"] for call in self.launch.call_args_list
                    if call.args[0][1:] == ["preview-style", "fps"]]
        self.assertCountEqual(filtered, ["kestrel.style.v1", "kestrel.style.v2"])
        self.assertIn(["import-style", root, "FPS only", "fps"], commands)
        fourth = commands.index(["select", root, "4"])
        self.assertEqual(commands[fourth + 1:fourth + 4], [
            ["export-style", root, "fps"], ["export-style", root, "keys"], ["select", root, "3"],
        ])
        self.assertEqual(calls[-3:], ["probe", "probe", "show"])
        self.assertIn("Passed selective FPS export, preview and independent import", self.output.getvalue())
        self.assertNotIn("displays", calls)

    def test_display_modes_are_independent_of_style_selectors_and_gpu(self):
        for style_help, gpu in ((LEGACY_HELP, False), (SELECTIVE_HELP, True)):
            with self.subTest(selective=style_help == SELECTIVE_HELP, gpu=gpu):
                self.launch.reset_mock()
                self.stub(help_text=style_help + DISPLAY_HELP)
                self.invoke("--sha256", self.digest, *(["--gpu"] if gpu else []))
                commands = [call.args[0][1:] for call in self.launch.call_args_list]
                root = smoke_cli.ROOT
                start = commands.index(["displays", root])
                flow = [(action, *args) for action, _, *args in commands[start:]]
                expected = [
                    ("displays",), ("displays", "off"), ("displays",), ("probe", "off.bmp"),
                    ("select", "2"), ("displays",), ("select", "3"), ("displays",),
                    ("displays", "fps"), ("displays",),
                ]
                if gpu:
                    expected.append(("probe", "fps.bmp"))
                expected.extend([("displays", "keys"), ("displays",)])
                if gpu:
                    expected.append(("probe", "keys.bmp"))
                expected.extend([("select", "3"), ("displays", "both"), ("displays",)])
                if gpu:
                    expected.extend([("probe", "probe.bmp"), ("probe", "probe.bmp"), ("show",)])
                self.assertEqual(flow, expected)
        self.assertEqual(self.output.getvalue().count("Passed display selection"), 2)

    def test_partial_or_duplicate_display_choices_stop_before_init(self):
        for help_line in (DISPLAY_HELP.replace(b"|off", b""), DISPLAY_HELP * 2):
            calls = self.stub(help_text=LEGACY_HELP + help_line)
            with self.subTest(help_line=help_line), self.assertRaises(SystemExit) as failed:
                self.invoke("--sha256", self.digest)
            self.assertEqual(failed.exception.code, 1)
            self.assertEqual(calls, ["--help"])
            self.assertIn("Incomplete display selection help", self.errors.getvalue())

    def test_faulty_display_checks_fail_and_restore_both(self):
        for fault, message in (
            ("save", "Invalid display selection response"),
            ("restart", "Invalid display selection response"),
            ("profile", "Invalid display selection response"),
            ("file", "Disabled probe created output or changed profiles"),
            ("changed", "Disabled probe created output or changed profiles"),
            ("mixed", "Unexpected guest selection"),
            ("missing", "Unexpected guest selection"),
            ("blank", "Invalid offscreen probe"),
            ("enabled-change", "Probe changed profiles"),
        ):
            self.launch.reset_mock()
            self.stub(help_text=SELECTIVE_HELP + DISPLAY_HELP)
            respond = self.launch.side_effect
            other_profile = False

            def faulty(command, **kwargs):
                nonlocal other_profile
                result = respond(command, **kwargs)
                action, args = command[1], command[3:]
                if action == "select":
                    other_profile = args == ["2"]
                if action == "displays":
                    if fault == "save" and args == ["off"]:
                        result.stdout += b"Displays: both\n"
                    elif fault == "restart" and not args and result.stdout == b"Displays: off\n":
                        result.stdout = b"Displays: both\n"
                    elif fault == "profile" and other_profile:
                        result.stdout = b"Displays: off\n"
                if action == "probe":
                    image = kwargs["cwd"] / args[0]
                    if image.name == "off.bmp":
                        if fault == "file":
                            image.write_bytes(b"unexpected")
                        elif fault == "changed":
                            (kwargs["cwd"] / smoke_cli.ROOT / "manifest.json").write_bytes(b"changed")
                    elif image.name == "fps.bmp" and fault == "mixed":
                        result.stdout += b"Keys guest only\n"
                    elif image.name == "keys.bmp":
                        if fault == "missing":
                            result.stdout = result.stdout.replace(b"Keys guest only", b"")
                        elif fault == "blank":
                            image.write_bytes(b"")
                        elif fault == "enabled-change":
                            (kwargs["cwd"] / smoke_cli.ROOT / "manifest.json").write_bytes(b"changed")
                return result

            self.launch.side_effect = faulty
            previous = self.errors.tell()
            with self.subTest(fault=fault):
                with self.assertRaises(SystemExit) as failed:
                    self.invoke("--sha256", self.digest, "--gpu")
                self.assertEqual(failed.exception.code, 1)
                self.assertIn(message, self.errors.getvalue()[previous:])
                commands = [call.args[0][1:] for call in self.launch.call_args_list]
                self.assertEqual(commands[-3:], [
                    ["select", smoke_cli.ROOT, "3"], ["displays", smoke_cli.ROOT, "both"],
                    ["displays", smoke_cli.ROOT],
                ])
                self.assertNotIn(["probe", smoke_cli.ROOT, "probe.bmp"], commands)

    def test_partial_selector_help_fails_before_profile_changes(self):
        calls = self.stub(help_text=SELECTIVE_HELP.replace(b"ROOT NAME [fps|keys]", b"ROOT NAME"))
        with self.assertRaises(SystemExit) as failed:
            self.invoke("--sha256", self.digest)
        self.assertEqual(failed.exception.code, 1)
        self.assertEqual(calls, ["--help"])
        self.assertIn("Incomplete selective style help", self.errors.getvalue())

    def test_invalid_selected_document_is_refused(self):
        valid = {"format": "kestrel.style.v2", "selection": "fps", "kss": "#fps { x: 8px; }\n"}
        for change in (
            {"format": "kestrel.style.v1"}, {"selection": "keys"}, {"kss": 1},
            {"kss": "#fps { x: 8px; } #keys { y: 7px; }"}, {"extra": "PRIVATE_MARKER"},
            {"kss": "#fps { /* PRIVATE_MARKER */ x: 8px; }"},
        ):
            with self.subTest(change=change), self.assertRaisesRegex(ValueError, "Invalid selective"):
                smoke_cli.selected_kss(json.dumps(valid | change).encode(), "fps")
        duplicate = json.dumps(valid).replace("{", '{"selection":"fps",', 1)
        with self.assertRaisesRegex(ValueError, "Duplicate JSON"):
            smoke_cli.selected_kss(duplicate.encode(), "fps")

    def test_bad_selective_response_stops_smoke_before_probe(self):
        for fault, reason in (
            ("preview", "Invalid selective style exchange"),
            ("mutated", "Selective export or preview modified profiles"),
            ("switched", "Selective import changed selection"),
            ("keys", "Selective import did not retain independent FPS and default keys"),
            ("fps", "Selective import did not retain independent FPS and default keys"),
        ):
            calls = self.stub(help_text=SELECTIVE_HELP)
            respond = self.launch.side_effect
            imported = False

            def faulty(command, **kwargs):
                nonlocal imported
                result = respond(command, **kwargs)
                action, *args = command[1:]
                if action == "preview-style" and args == ["fps"]:
                    if fault == "preview":
                        result.stdout += b"#keys { x: 44px; }"
                    elif fault == "mutated":
                        manifest = kwargs["cwd"] / smoke_cli.ROOT / "manifest.json"
                        manifest.write_bytes(b"preview changed profile")
                if action == "import-style" and args[-1] == "fps":
                    imported = True
                if imported and action == "show" and fault == "switched":
                    result.stdout = b"#fps { color: #f1aa44; }\n"
                if imported and action == "export-style" and args[1:] == [fault]:
                    result.stdout = result.stdout.replace(b"8px", b"44px").replace(b"f1aa44", b"345678")
                return result

            self.launch.side_effect = faulty
            previous = self.errors.tell()
            with self.subTest(fault=fault):
                with self.assertRaises(SystemExit) as failed:
                    self.invoke("--sha256", self.digest, "--gpu")
                self.assertEqual(failed.exception.code, 1)
                self.assertIn(reason, self.errors.getvalue()[previous:])
                self.assertNotIn("probe", calls)

    def test_failed_apply_must_keep_exact_saved_bytes(self):
        self.stub()
        respond = self.launch.side_effect
        after_eof = False

        def trim_after_eof(command, **kwargs):
            nonlocal after_eof
            result = respond(command, **kwargs)
            if command[1] == "apply" and kwargs["input"] == b"":
                after_eof = True
            elif command[1] == "show" and after_eof:
                result.stdout = result.stdout.rstrip()
            return result

        self.launch.side_effect = trim_after_eof
        with self.assertRaises(SystemExit) as failed:
            self.invoke("--sha256", self.digest)
        self.assertEqual(failed.exception.code, 1)
        self.assertIn("Empty input changed the saved stylesheet", self.errors.getvalue())

    def test_optional_gpu_probe_and_overwrite_guard_with_stub(self):
        for label in (b"readbacks", b"draws"):
            with self.subTest(label=label):
                calls = self.stub(label)
                self.invoke("--sha256", self.digest, "--gpu")
                self.assertEqual(calls[-3:], ["probe", "probe", "show"])
        self.assertEqual(self.output.getvalue().count("BMP SHA-256"), 2)

    def test_probe_rejects_unknown_completion_label(self):
        self.stub(b"drawstrings")
        with self.assertRaises(SystemExit) as failed:
            self.invoke("--sha256", self.digest, "--gpu")
        self.assertEqual(failed.exception.code, 1)
        self.assertIn("Invalid offscreen probe", self.errors.getvalue())


if __name__ == "__main__":
    unittest.main()
