"""Synthetic examples for private bilingual identity retrieval."""
from collections import Counter
from pathlib import Path
import runpy
import unittest

M = runpy.run_path(str(Path(__file__).with_name("german-lexical-nested.py")))
Doc = M["Document"]


def doc(title, body="", kind="feat", book="core"):
    return Doc(kind, {book}, title, body, "hash")


class Lexical(unittest.TestCase):
    def test_measures_compounds_and_markup(self):
        en = M["features"]({1: doc("Shield", "1d4 damage within 5 feet")})[0][1]
        de = M["features"]({1: doc("Feuerschild", "1W4 Schaden in 1,5 m"),
                            2: doc("Feuer Schild")}, True)[0][1]
        self.assertTrue({"feuer", "schild"} <= set(de))
        self.assertEqual(len([t for t in en.keys() & de.keys() if t.startswith("#")]), 2)
        self.assertEqual(list(M["prose"]([dict(t="link", target="ignored",
                                                c=[dict(t="text", v="Only")])])), ["Only"])

    def test_split_keeps_shared_titles_together(self):
        en = {1: doc("Fire"), 2: doc("Fire"), 3: doc("Ember")}
        de = {1: doc("Glut"), 2: doc("Flamme"), 3: doc("Flamme")}
        train, test = M["split"]([(i, i) for i in en], en, de)
        self.assertEqual(sorted(map(len, [train, test])), [0, 3])

    def test_no_singletons_or_unverified_dictionary_pairs(self):
        left = {i: Counter(["shield" if i < 2 else str(i)]) for i in range(12)}
        right = {i: Counter(["schild" if i < 2 else str(i)]) for i in range(12)}
        lex = M["learn"]([(i, i) for i in range(10)], left, right)
        self.assertEqual(lex["schild"], [("shield", 1)])
        self.assertEqual(lex["2"], [])
        self.assertNotIn("11", lex)

    def test_reference_cannot_also_count_as_a_word(self):
        docs = {str(i): doc("placeholder") for i in range(20)}
        docs["seed"] = doc("Moonstone", kind="spell")
        docs["other"] = doc("placeholder", "Moonstone")
        results = M["rank"](docs, docs, M["features"](docs), M["features"](docs, True),
                            [("seed", "seed")])
        self.assertEqual(results["other"]["evidence"], [["@seed", "@seed"]])
        self.assertFalse(results["other"]["selected"])

    def test_competition(self):
        en = {i: doc("placeholder") for i in range(20)}
        de = en.copy()
        en[0] = doc("amber silver")
        de[0] = doc("amber silver")

        def rank():
            return M["rank"](en, de, M["features"](en), M["features"](de, True), [])

        self.assertTrue(rank()[0]["selected"])
        en[2] = de[2] = doc("Blumen")
        self.assertFalse(rank()[2]["selected"])
        en[1] = en[0]
        self.assertFalse(rank()[0]["selected"])
        en[1] = doc("amber silver", book="other")
        self.assertTrue(rank()[0]["selected"])
        de[1] = de[0]
        self.assertFalse(rank()[0]["selected"])
        de[1] = doc("amber silver", kind="spell")
        self.assertTrue(rank()[0]["selected"])
        self.assertNotIn(1, rank())

    def test_missing_and_ties_are_misses(self):
        a, b = ("item", 1), ("item", 2)
        counts = M["benchmark"]([("x", a), ("y", b)], {
            a: dict(target="x", score=.6, next_english=.6, selected=False)})
        self.assertEqual(counts["all"], dict(total=2, first=0, selected=0, correct=0))


if __name__ == "__main__":
    unittest.main()
