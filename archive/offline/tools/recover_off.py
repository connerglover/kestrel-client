"""Interrupt a real two-worker Windows probe and recover with displays off.

Run python -B tools/recover_off.py out/packages/BUILD.zip --sha256 TRUSTED_ZIP_DIGEST.
Only use a trusted local CLI. This runs native code with your user privileges.
All profiles, logs and reports stay in a new isolated directory under out/.
"""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import time
from zipfile import BadZipFile

if __package__:
    from . import smoke_cli, verify_dev
else:
    import smoke_cli
    import verify_dev

if os.name == "nt":
    if __package__:
        from . import worker_counts as jobs
    else:
        import worker_counts as jobs


PROJECT = Path(__file__).resolve().parents[1]
ROOT = "profiles"
require = verify_dev.require


def interrupt(exe, stdin, safety, dirty, *, parent_only=False):
    """Interrupt only the private probe job after two workers are concurrently visible."""
    work = exe.parent
    args = ["probe", ROOT, "interrupted.bmp"]
    with jobs.launch_job(exe, args, work, stdin, work / "interrupted.txt") as (job, proc, pid):
        deadline = time.monotonic() + 45
        while time.monotonic() < deadline:
            require(jobs.w.WaitForSingleObject(proc, 2) != jobs.w.WAIT_OBJECT_0,
                    "probe exited before the interruption point")
            members = jobs.query(job, 3, jobs.JobPids)
            if members.count < 3:
                continue
            children = [p for p in members.pids[:members.count]
                        if p != pid and jobs.identify(job, p) == exe]
            if len(children) == 2 and safety.read_bytes() == dirty:
                break
        else:
            raise TimeoutError("no two-worker probe with durable interruption marker")
        started = time.monotonic()
        if parent_only:
            # Use only the original process handle for this private test.
            # Retain the job for independent cleanup if the workers hang.
            jobs.w.TerminateProcess(proc, jobs.JOB_STOP_CODE)
        else:
            jobs.terminate_job(job, timeout=5)
        require(jobs.w.WaitForSingleObject(proc, 5000) == jobs.w.WAIT_OBJECT_0,
                "probe did not exit after interruption")
        code = jobs.w.GetExitCodeProcess(proc)
        require(code == jobs.JOB_STOP_CODE, "interruption missed live probe")
        while jobs.query(job, 1, jobs.Accounting).active:
            require(time.monotonic() - started < 5, "job did not drain before cleanup")
            time.sleep(.005)
        return {"private_probe_pid": pid, "observed_worker_pids": children,
                "probe_exit": code, "remaining_members": 0, "parent_only": parent_only,
                "drain_seconds": time.monotonic() - started}


def check(exe, report):
    work = exe.parent
    manifest = work / ROOT / "manifest.json"
    safety = work / ROOT / "safety"
    stdin = work / "empty.stdin"
    stdin.touch(exist_ok=False)
    commands = report["commands"]

    def run(*args, reject=False):
        log = work / f"command-{len(commands):02}.txt"
        result = jobs.observe(exe, list(args), work, stdin, log)
        commands.append(dict(args=args, exit=result["exit"], children=result["lifetime_children"]))
        require(result["exit"] == int(reject), f"unexpected result for {args}, see {log.name}")
        require(not result["lifetime_children"] and not result["active_after_exit"]
                and not result["job_terminations"], f"unexpected subprocess for {args}")
        return log.read_bytes()

    require(b"recover-display ROOT off" in run("--help"), "CLI lacks opt-out recovery")
    run("init", ROOT)
    run("set", ROOT, "fps", "color", "#931fd0")
    run("displays", ROOT, "fps")
    run("create", ROOT, "Inherited", "1")
    run("select", ROOT, "2")
    run("displays", ROOT, "keys")
    run("create", ROOT, "Independent")
    run("select", ROOT, "3")
    run("set", ROOT, "keys", "x", "41px")
    run("displays", ROOT, "both")
    modes = {"1": "fps", "2": "keys", "3": "both"}
    sheets = {}
    for key, mode in modes.items():
        run("select", ROOT, key)
        require(run("displays", ROOT).strip() == f"Displays: {mode}".encode(), "setup mode")
        sheets[key] = run("show", ROOT)
    require(sheets["1"] == sheets["2"] != sheets["3"], "unexpected profile setup")
    listing = run("list", ROOT)
    original = manifest.read_bytes()
    expected = json.loads(original)
    identities = [(p["id"], p["name"], p["parent"]) for p in expected["profiles"]]
    require(expected["selected_profile"] == 3 and identities == [
        (1, "Default", None), (2, "Inherited", 1), (3, "Independent", None)
    ], "unexpected profile identities, inheritance or selection before interruption")
    report["before_manifest_sha256"] = sha256(original).hexdigest()
    clean = safety.read_bytes()
    require(b"display=unclean" not in clean, "dirty before probe")
    dirty = clean + b"display=unclean\n"
    report["interrupted"] = interrupt(exe, stdin, safety, dirty, parent_only=report["parent_only"])
    require(safety.read_bytes() == dirty
            and not (work / "interrupted.bmp").exists(), "probe left unexpected state")
    run("list", ROOT, reject=True)
    run("probe", ROOT, "blocked.bmp", reject=True)
    require(not (work / "blocked.bmp").exists() and original == manifest.read_bytes(),
            "interrupted profile state changed")
    run("recover-display", ROOT, "off")
    require(safety.read_bytes() == clean and run("list", ROOT) == listing,
            "recovery changed identity, selection, parent links or safety")
    expected["revision"] += 1
    for profile in expected["profiles"]:
        profile["displays"] = {"fps": False, "keys": False}
    require(json.loads(manifest.read_bytes()) == expected, "unexpected recovery manifest changes")
    report["recovery_manifest_sha256"] = sha256(manifest.read_bytes()).hexdigest()
    for key in modes:
        run("select", ROOT, key)
        saved = manifest.read_bytes()
        require(run("show", ROOT) == sheets[key], "KSS changed after recovery")
        require(run("displays", ROOT).strip() == b"Displays: off", "display still enabled")
        dest = f"refused-{key}.bmp"
        error = run("probe", ROOT, dest, reject=True)
        require(b"all displays are disabled" in error.lower() and not (work / dest).exists(),
                "probe refusal not attributable to disabled displays")
        require(manifest.read_bytes() == saved and safety.read_bytes() == clean,
                "refused probe changed state")
    require(run("list", ROOT) == listing, "final selection differs")
    report["preserved_kss_sha256"] = {k: sha256(v).hexdigest() for k, v in sheets.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("zip", type=Path)
    parser.add_argument("--parent-only", action="store_true",
                        help="Stop only the private probe process and require workers to exit independently")
    parser.add_argument("--sha256", required=True, help="Separately trusted SHA-256 of the entire ZIP")
    args = parser.parse_args()
    if os.name != "nt":
        parser.error("requires Windows")
    try:
        archive = args.zip.absolute()
        require(archive.parent == PROJECT / "out/packages", "require local out/packages ZIP")
        # Keep the executable digest from the verified ZIP rather than trusting
        # a second read of the extracted directory's mutable manifest.
        manifest, digest = verify_dev.verify(archive, args.sha256)
        expected = manifest["files"]["kestrel.exe"]["sha256"]
        work = smoke_cli.extract(archive, digest)
        report = {"zip_sha256": digest, "exe_sha256": expected, "passed": False,
                  "parent_only": args.parent_only, "commands": []}
        dest = work / "recovery-off.json"
        try:
            with jobs.pinned_executable(work / "kestrel.exe", expected) as exe:
                check(exe, report)
            report["passed"] = True
        finally:
            with dest.open("x", encoding="utf-8") as out:
                json.dump(report, out, indent=2)
        print("PASS", dest)
    except (OSError, ValueError, BadZipFile, RuntimeError, EOFError, RecursionError) as error:
        parser.exit(1, f"Recovery check failed: {error}\n")


if __name__ == "__main__":
    main()
