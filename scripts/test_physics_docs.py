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
        broken = docs.read(docs.GUIDE) + "\n[braking](force-feedback.md#missing-braking-section)\n"
        self.assertTrue(any("missing-braking-section" in error for error in self.errors_with(docs.GUIDE, broken)))

    def test_new_limit_with_commas_in_its_reason_requires_a_register_update(self):
        extra = docs.read(docs.OUTCOMES).rstrip() + '\nnew limit,1,0,2,"owner choice, with context",,,,,\n'
        self.assertTrue(any(docs.REGISTER in error for error in self.errors_with(docs.OUTCOMES, extra)))

    def test_new_range_requires_an_update_of_the_comparison(self):
        extra = docs.read(docs.OUTCOMES).rstrip() + '\nnew outcome,1; 5,,,,0; 0,2; 2,proxy,tested against,"a rig, 1990"\n'
        self.assertTrue(any(docs.REALITY in error for error in self.errors_with(docs.OUTCOMES, extra)))

    def groups(self, *lines):
        return [(names, docs.basis(comment)) for names, _, comment, _ in docs.constants("\n".join(lines))]

    def test_a_number_that_rests_on_nothing_it_says_is_caught(self):
        path = "crates/rerbr-tyre-model/src/bore.rs"
        for bare in ("const NEW: f64 = 3.0;", "/// How stiff the tyre is, N/m.\npub const NEW: f64 = 3.0;"):
            errors = self.errors_with(path, f"{docs.read(path).partition('#[cfg(test)]')[0]}\n{bare}\n")
            self.assertTrue(any("NEW" in error for error in errors))

    def test_a_guess_says_what_it_may_lie_in(self):
        rows = docs.read(docs.GUESSES)
        path, name = rows.splitlines()[1].split(",")[:2]
        self.assertTrue(any(name in e and "may lie in" in e for e in self.errors_with(docs.GUESSES, rows.replace(f",{name},", ",OLD,", 1))))
        self.assertTrue(any("OLD is no guess" in e for e in self.errors_with(docs.GUESSES, rows + f"{path},OLD,1,2,,,,,\n")))

    def test_a_comment_speaks_for_the_numbers_right_under_it_only(self):
        self.assertEqual(self.groups("/// A guess.", "const A: f32 = 3.0;", "pub const B: [f32; 2] = [", "    3.0, 4.0,", "];",
                                     "const C: f32 = 5.0; // m, by definition", "", "const D: f32 = 6.0;"),
                         [(["A", "B"], "guess"), (["C"], "setting"), (["D"], None)])

    def test_a_guess_near_a_source_does_not_pass_for_sourced(self):
        self.assertEqual(docs.basis("The tread's loss (Gent & Walter, ch. 10: 0.1-0.3; a guess inside that)."), "guess")
        self.assertEqual(docs.basis("The tread's loss (Gent & Walter, ch. 10)."), "source")
        self.assertIsNone(docs.basis("The tread's loss, 0.2 at 2000 rpm (see `notes/water.md`)."))

    def test_a_number_beside_another_constant_needs_its_own_ground(self):
        self.assertTrue(docs.follows("1.0 - PFZ1"))
        self.assertFalse(docs.follows("1.1 * PFZ1"))

    def test_a_new_value_of_the_tyre_types_needs_a_source(self):
        path = "data/tyres/rally-snow.json"
        self.assertTrue(any("`stiction`" in error for error in self.errors_with(path, '{"grip": {"stiction": 1.0}}')))

    def changed(self, path, before, now, *others):
        """The errors of a file that read `before` at the base and reads `now`, changed together with `others`."""
        git = lambda command, *_: "\n".join((path, *others)) if command == "diff" else before
        with patch.object(docs, "read", lambda _: now), patch.object(docs, "git", git):
            return list(docs.unexplained("main"))

    def test_an_old_source_does_not_vouch_for_a_new_value(self):
        path, was = "crates/rerbr-tyre-model/src/brush.rs", "/// The load's power (Gent & Walter, ch. 10).\nconst N: f64 = 0.93;"
        self.assertIn("N went from 0.93 to 0.95", self.changed(path, was, was.replace("0.93", "0.95"))[0])
        self.assertEqual(self.changed(path, was, was), [])
        self.assertEqual(self.changed(path, was, "/// The load's power, a guess.\nconst N: f64 = 0.95;"), [])
        setting = "/// The solver's setting.\nconst N: f64 = 0.93;"
        self.assertEqual(self.changed(path, setting, setting.replace("0.93", "0.95")), [])

    def test_a_tyre_type_does_not_change_without_its_sources(self):
        path, was, now = "data/tyres/rally-snow.json", '{"grip": {"snow": {"side": 0.9}}}', '{"grip": {"snow": {"side": 0.8}}}'
        self.assertIn("grip snow side changed", self.changed(path, was, now)[0])
        self.assertEqual(self.changed(path, was, now, "data/tyres/SOURCES.md"), [])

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

    def test_a_step_of_the_last_digit_is_rounding_and_two_are_not(self):
        for now, errors in (("0.9000; 1.5001", 0), ("0.9000; 1.5002", 1), ("0.9000", 1)):
            self.assertEqual(len(self.told("grip,0.9000; 1.5000,,,,,,,,\n", f"grip,{now},,,,,,,,\n", ("1", "1"))[1]), errors)

    def test_stale_graph_is_caught_even_if_the_result_stays_in_range(self):
        changed = re.sub(r"(rally-tarmac-dry on Tarmac dry:[^,]+,)[\d.]+", r"\g<1>1.2345", docs.read(docs.OUTCOMES))
        self.assertTrue(any(docs.CHART in error for error in self.errors_with(docs.OUTCOMES, changed)))

    def test_missing_boundary_cannot_replace_handwritten_decisions(self):
        partial = docs.read(docs.REGISTER).replace(docs.END, "")
        with self.assertRaises(ValueError):
            self.errors_with(docs.REGISTER, partial)


if __name__ == "__main__":
    unittest.main()
