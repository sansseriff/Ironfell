"""Negative controls for qualification gates, no GPU required."""

import unittest

from compare import compare
from fixtures import fixtures
from references import skia_frame
from run import checks, metrics


class Qualification(unittest.TestCase):
    def test_independent_workloads(self):
        cases = fixtures()
        for k, field in [("distinct", "path"), ("independent", "matrix")]:
            a, b = cases[k][:2]
            self.assertEqual(len(set(str(x[field]) for x in a)), len(a))
            self.assertTrue(all(x[field] != y[field] for x, y in zip(a, b)))
            self.assertEqual(a, cases[k][-1])

    def test_small_missing_mark_is_not_hidden_by_image_average(self):
        ref = skia_frame(fixtures()["basic"][0], 4)
        damaged = ref.copy()
        damaged[28:31, 28:31] = 0
        m = metrics(damaged, ref)
        self.assertLess(m["mae"], 0.01)
        self.assertEqual(m["bad_interior"], 9)
        self.assertTrue(checks("basic", damaged, m))

    def test_analytic_samples_detect_shared_alpha_bug(self):
        wrong = skia_frame(fixtures()["basic"][0], 1)
        wrong[140, 180] = [240, 48, 16, 128]
        self.assertIn("analytic sample 180,140", checks("basic", wrong, metrics(wrong, wrong)))

    def test_stale_sparse_edit_is_visible(self):
        a, b = fixtures()["edit"][:2]
        old, new = skia_frame(a, 1), skia_frame(b, 1)
        self.assertGreater(metrics(old, new)["bad_interior"], 0)
        self.assertEqual(metrics(new, new)["max"], 0)

    def test_single_tail_regression_and_incompatible_inputs(self):
        def sample(tail):
            metrics = {"submit_ms": {"p50": 1, "p95": 2}, "drained_ms": {"p50": 2, "p95": tail}}
            return {
                "adapter": "gpu",
                "platform": "test",
                "scene_sha256": "same",
                "launches": 5,
                "samples": 120,
                "skia": "a",
                "thorvg": "b",
                "failures": [],
                "timing": {"iron": {"pan": metrics}},
            }

        self.assertEqual(sum(row[-1] for row in compare(sample(3), sample(4), 10)), 1)
        with self.assertRaises(ValueError):
            compare(sample(3), {**sample(3), "adapter": "different"}, 10)

    def test_seed_changes_only_generated_crossings(self):
        a, b = fixtures(1), fixtures(2)
        self.assertNotEqual(a.pop("crossings"), b.pop("crossings"))
        self.assertEqual(a, b)


if __name__ == "__main__":
    unittest.main()
