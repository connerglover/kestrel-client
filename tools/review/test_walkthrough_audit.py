"""Offline cases for incomplete evidence, score boundaries and stale exports."""
import contextlib
from hashlib import sha256
import io
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import audit_walkthrough as gate


def reviews():
    return [dict(element="welcome", surface="html", role=role, state="final",
                 revision=1, rubric=4, design="clear", comparison={"client": "Lunar"}, score=9)
            for role in gate.ROLES]


class Audit(unittest.TestCase):
    def test_three_distinct_clear_reviews(self):
        rows = reviews()
        self.assertTrue(gate.verdict(rows)[0])
        self.assertFalse(gate.verdict(rows[:2])[0])
        self.assertFalse(gate.verdict(rows[:2] + rows[:1])[0])
        for delta in (dict(design="revise"), dict(rubric=3), dict(comparison={"client": "Feather"})):
            self.assertFalse(gate.verdict([rows[0] | delta, *rows[1:]])[0])

    def test_boundaries(self):
        rows = reviews()
        rows[0]["score"] = 8.5
        rows[1]["score"] = 9.5
        self.assertTrue(gate.verdict(rows)[0])
        rows[2]["score"] = 8.999
        self.assertFalse(gate.verdict(rows)[0])
        rows[1]["score"] = 9.501
        self.assertFalse(gate.verdict(rows)[0])

    def test_unfinished_round_cannot_inherit_pass(self):
        plan = {"tasks": [["welcome"], ["audit"]], "reviewChanges": {}}
        with TemporaryDirectory(dir=gate.OUT) as root, patch.object(gate, "OUT", Path(root).resolve()), \
                contextlib.redirect_stdout(io.StringIO()):
            self.assertFalse(gate.audit(plan, reviews()))
            for role in gate.ROLES:
                (gate.OUT / f"gui1-{role}-welcome.zip").touch()

            def trace(path, url, *, viewports):
                viewports.update(gate.SIZES)
                return True

            with patch.object(gate, "summarize", trace):
                self.assertTrue(gate.audit(plan, reviews()))
                plan["reviewChanges"]["html/welcome/2"] = {"from": 1}
                self.assertFalse(gate.audit(plan, reviews()))

    def test_changed_draft_cannot_replace_previous_export(self):
        with TemporaryDirectory(dir=gate.OUT) as root, patch.object(gate, "OUT", Path(root).resolve()), \
                patch.object(gate.bundle_workspace, "OUTPUT", gate.OUT / "preview.html"), \
                patch.object(gate.bundle_workspace, "check"), \
                patch.object(gate.bundle_workspace, "bundle", side_effect=["first", "other"]):
            gate.bundle_workspace.OUTPUT.write_bytes(b"first")
            target = gate.OUT / "GUI.html"
            target.write_bytes(b"prior")
            with self.assertRaises(SystemExit):
                gate.assemble(sha256(b"first").hexdigest())
            self.assertEqual(target.read_bytes(), b"prior")


if __name__ == "__main__":
    unittest.main()
