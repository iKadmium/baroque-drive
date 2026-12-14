import unittest

import numpy as np

from analyze import aligned, fit_models
from probes import RATE


class AnalysisTests(unittest.TestCase):
    def test_alignment(self):
        samples = np.zeros((RATE, 2))
        samples[1088] = 0.01
        audio, delay = aligned(samples)
        self.assertEqual(delay, 64)
        self.assertEqual(audio[1024, 0], 0.01)
        samples[1100, 1] = 1
        with self.assertRaises(ValueError):
            aligned(samples)

    def test_known_release_and_holdout_isolation(self):
        t = np.arange(RATE) / RATE
        gain = 12 - 10 * np.exp(-t / 0.3)
        train = ("fit", gain, 12, 0.5)
        results = fit_models([train, ("validation", gain, 12, 0.1)])
        changed = fit_models([train, ("validation", gain * 2, 24, 0.1)])
        self.assertAlmostEqual(results["exponential_db"]["parameters"][0], 0.3)
        for name, model in results.items():
            self.assertEqual(model["parameters"], changed[name]["parameters"])
            self.assertEqual(model["fit_rmse_db"], changed[name]["fit_rmse_db"])


if __name__ == "__main__":
    unittest.main()
