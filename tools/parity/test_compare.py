"""Synthetic data only. A passing test here says nothing about either game."""
import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

import compare


class Comparison(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tests = compare.catalog()

    def pair(self, case):
        left = dict(role="vanilla", id=case["id"], spec_sha256=case["spec_sha256"],
                    target="1.8.9", build_sha256="1"*64, run_id="run-a", complete=True,
                    input_sha256="a"*64, values={k: [[1],[2],[3]] for k in case["fields"]})
        right = copy.deepcopy(left)
        right.update(role="kestrel", build_sha256="2"*64, run_id="run-b")
        return left, right

    def test_catalog(self):
        specs = set()
        suites = set()
        for key, case in self.tests.items():
            suites.add(key.split("-")[0])
            body = case.copy()
            spec = body.pop("spec_sha256")
            self.assertEqual(compare.digest(body), spec)
            specs.add(spec)
        self.assertEqual(len(specs), len(self.tests))
        self.assertEqual(suites, set(compare.SUITES))

    def test_each_plan_match_and_divergence(self):
        for case in self.tests.values():
            a,b = self.pair(case)
            self.assertIsNone(compare.compare(case,a,b))
            key = case["fields"][-1]
            b["values"][key][1][0] += 1
            self.assertEqual(compare.compare(case,a,b),key+"[1][0]")

    def test_mismatch_or_incomplete_evidence(self):
        case = next(iter(self.tests.values()))
        a,b = self.pair(case)
        for key, value in (("target","26.3"),("spec_sha256","9"*64),("role","vanilla"),
                           ("complete",False),("run_id",a["run_id"]),("input_sha256","c"*64),
                           ("build_sha256",a["build_sha256"]),("values",{}),("id","other")):
            with self.assertRaises(ValueError):
                compare.compare(case,a,{**b,key:value})

    def test_repeated_group_requires_complete_distinct_runs_and_matching_inputs(self):
        case = self.tests["render-view/baseline"]
        tests = {case["id"]: case}
        template = self.pair(case)[1]
        with tempfile.TemporaryDirectory() as d:
            first, second = (Path(d)/name for name in ("first", "second"))
            for folder in (first, second):
                folder.mkdir()
                data = json.dumps(dict(id=case["id"], spec_sha256=case["spec_sha256"])).encode()
                (folder/"baseline.input.json").write_bytes(data)
                record = dict(template, input_sha256=hashlib.sha256(data).hexdigest(), run_id=folder.name)
                path = folder/"baseline.kestrel.json"
                path.write_text(json.dumps(record))
            receipts = Path(d).resolve() / "status"
            def check():
                return compare.repeat(tests,"render-view",first,second,receipts=receipts)
            self.assertEqual(check(),1)
            receipt = receipts / "render-view.json"
            self.assertEqual(json.loads(receipt.read_text())["observer"], template["build_sha256"])
            receipt.unlink()
            for changes in (dict(build_sha256="0"*64),dict(run_id="first"),dict(values={"marker_pixels":[0]})):
                path.write_text(json.dumps({**record,**changes}))
                with self.assertRaises(ValueError):
                    check()
            path.write_text(json.dumps(record))
            (second/"baseline.input.json").write_bytes(data+b" ")
            with self.assertRaises(ValueError):
                check()
            path.unlink()
            with self.assertRaises(ValueError):
                check()
            self.assertFalse(receipt.exists())

    def test_visibility_masks_require_exact_coverage_and_unique_attribution(self):
        from run_visibility import measure
        from visibility_oracle import expected
        isolated = [sorted(pixels) for pixels in expected("center-gap", raster=True).values()]
        frame = sorted(p for mask in isolated for p in mask)
        masks = [frame, *isolated]
        self.assertEqual(measure("center-gap", masks)["visible_ids"], [5])
        with self.assertRaises(ValueError):
            measure("center-gap", [frame[:-1], *isolated])
        with self.assertRaises(ValueError):
            measure("unobstructed", masks)
        with self.assertRaises(ValueError):
            measure("center-gap", [frame, *reversed(isolated[:5]), *isolated[5:]])

    def test_limits_and_types(self):
        case = self.tests["pvp-input/opposed-forward"]
        a,b = self.pair(case)
        for value in (None, [], True, [float("nan")]):
            b["values"]["position_trace"] = value
            with self.assertRaises(ValueError):
                compare.compare(case,a,b)
        self.assertTrue(compare.difference(True,1,"flag"))
        self.assertEqual(compare.difference([0],[0,1],"trace"),"trace[1] (length)")
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "bad.json"
            for bad in (b'{"a":1,"a":2}',b' '*8_388_609):
                path.write_bytes(bad)
                with self.assertRaises(ValueError):
                    compare.read(path)


if __name__ == "__main__":
    unittest.main()
