"""Exercise documentation failures without modifying the checkout."""

from contextlib import redirect_stdout
import importlib.util
from io import StringIO
from pathlib import Path
import re
from types import SimpleNamespace
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("physics_docs", Path(__file__).with_name("physics-docs.py"))
docs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(docs)


class PhysicsDocs(unittest.TestCase):
    def errors_with(self, path, replacement):
        read = docs.read
        with patch.object(docs, "read", lambda p: replacement if p == path else read(p)):
            return list(docs.check())

    def test_version_in_history_cannot_stand_in_for_current_release_notes(self):
        old = docs.read(docs.GUIDE)
        stale = old.replace("## Recent changes", "## Recent changes\n\n### Physical 0.0.0")
        self.assertTrue(any("PHYSICAL_VERSION" in error for error in self.errors_with(docs.GUIDE, stale)))

    def test_broken_fragment_is_caught_even_when_the_file_exists(self):
        broken = docs.read(docs.GUIDE) + "\n[braking](tyre-model.md#missing-braking-section)\n"
        self.assertTrue(any("missing-braking-section" in error for error in self.errors_with(docs.GUIDE, broken)))

    def test_new_limit_with_commas_in_its_reason_requires_a_register_update(self):
        extra = docs.read(docs.OUTCOMES).rstrip() + '\nnew limit,1,0,2,"owner choice, with context",,,,,\n'
        self.assertTrue(any(docs.REGISTER in error for error in self.errors_with(docs.OUTCOMES, extra)))

    def test_new_range_requires_an_update_of_the_comparison(self):
        extra = docs.read(docs.OUTCOMES).rstrip() + '\nnew outcome,1; 5,,,,0; 0,2; 2,proxy,tested against,"a rig, 1990"\n'
        self.assertTrue(any(docs.REALITY in error for error in self.errors_with(docs.OUTCOMES, extra)))

    def told(self, before, now, versions=("1", "2")):
        """The report and the errors of `--since` over two short lists."""
        head = "outcome,value,low,high,decided,real low,real high,evidence,role,source\n"
        source = 'const PHYSICAL_VERSION: &str = "{}";'
        then = {docs.OUTCOMES: head + before, docs.VERSION: source.format(versions[0])}
        today = {docs.OUTCOMES: head + now, docs.VERSION: source.format(versions[1])}
        shown = lambda args, **_: SimpleNamespace(stdout=then[args[2].partition(":")[2]])
        with patch.object(docs, "read", today.get), patch.object(docs.subprocess, "run", shown), \
                redirect_stdout(StringIO()) as out:
            errors = list(docs.since("main"))
        return out.getvalue(), errors

    def test_a_widened_range_does_not_pass_for_better_physics(self):
        report, errors = self.told("grip,1.5,,,,0.8,1.2,proxy,set from,a rig\n", "grip,1.5,,,,0.8,1.6,proxy,set from,a rig\n", ("1", "1"))
        self.assertIn("1 -> 1 of 1", report)
        self.assertIn("range changed, grip", report)
        self.assertEqual(errors, [])

    def test_a_moved_or_dropped_outcome_needs_a_new_version(self):
        for now in ("grip,1.1,,,,,,,,\n", ""):
            self.assertEqual(len(self.told("grip,1.5,,,,,,,,\n", now, ("1", "1"))[1]), 1)
            self.assertEqual(self.told("grip,1.5,,,,,,,,\n", now)[1], [])

    def test_stale_graph_is_caught_even_if_the_result_stays_in_range(self):
        changed = re.sub(r"(rally-tarmac-dry on Tarmac dry:[^,]+,)[\d.]+", r"\g<1>1.2345", docs.read(docs.OUTCOMES))
        self.assertTrue(any(docs.CHART in error for error in self.errors_with(docs.OUTCOMES, changed)))

    def test_missing_boundary_cannot_replace_handwritten_decisions(self):
        partial = docs.read(docs.REGISTER).replace(docs.END, "")
        with self.assertRaises(ValueError):
            self.errors_with(docs.REGISTER, partial)


if __name__ == "__main__":
    unittest.main()
