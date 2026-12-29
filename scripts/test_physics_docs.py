"""Exercise documentation failures without modifying the checkout."""

import importlib.util
from pathlib import Path
import re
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
        path = "data/physics-outcomes.csv"
        extra = docs.read(path).rstrip() + "\nnew limit,1,0,2,owner choice, with context, and source\n"
        self.assertTrue(any(docs.REGISTER in error for error in self.errors_with(path, extra)))

    def test_stale_graph_is_caught_even_if_the_result_stays_in_range(self):
        path = "data/physics-outcomes.csv"
        changed = re.sub(r"(rally-tarmac-dry on Tarmac dry:[^,]+,)[\d.]+", r"\g<1>1.2345", docs.read(path))
        self.assertTrue(any(docs.CHART in error for error in self.errors_with(path, changed)))

    def test_missing_boundary_cannot_replace_handwritten_decisions(self):
        partial = docs.read(docs.REGISTER).replace(docs.END, "")
        with self.assertRaises(ValueError):
            self.errors_with(docs.REGISTER, partial)


if __name__ == "__main__":
    unittest.main()
