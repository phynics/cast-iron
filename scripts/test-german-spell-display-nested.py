"""Original fixtures for source-only spell statistics."""
from pathlib import Path
import runpy
import unittest

display = runpy.run_path(str(Path(__file__).with_name("german-spell-display-nested.py")))["additions"]


class Statistics(unittest.TestCase):
    def test_statistics_survive_prose_failure_but_not_identity_failure(self):
        fixtures = runpy.run_path(str(Path(__file__).with_name("test-german-prd-nested.py")))
        case = fixtures["SpellSnapshots"]()
        case.setUp()
        case.contexts[case.target]["entry"]["fields"].update(components="V, S", range="touch")
        source = case.source.replace("MAG 2", "MAG 2<br><strong>Komponenten:</strong> V, G"
                                     "<br><strong>Reichweite:</strong> Berührung").replace("2 Glocken", "3 Glocken")
        row, meta, content = case.run_import(source, display={"range": "existing"})
        self.assertIn("body_fallback", row)
        self.assertEqual(row["added_display"], ["components"])
        self.assertEqual(content["display"], {"range": "existing", "components": "V, G"})
        self.assertEqual(meta["notice"], "mixed")
        self.assertIn("(display/components)", meta["source_locator"])
        self.assertNotIn("display", case.run_import(source.replace("MAG 2", "MAG 3"))[2])
        self.assertEqual(case.run_import(source, body=["existing"])[2]["body"], ["existing"])


    def test_qualifiers_and_matching_units(self):
        source = ("<strong>Reichweite:</strong> Nah&nbsp;(7,50 m + 1,50 m/2 Stufen)<br>"
                  "<strong>Wirkungsdauer:</strong> 1 Runde/Stufe (A)<br>"
                  "<strong>Rettungswurf:</strong> Test; <strong>Zauberresistenz:</strong> Ja (harmlos)")
        fields = dict(range="close (25 ft. + 5 ft./2 levels)", duration="1 round/level", spell_resistance="yes")
        self.assertEqual(display(source, fields, {}), {"range": "Nah (7,50 m + 1,50 m/2 Stufen)"})
        fields.update(duration="1 round/level (D)", spell_resistance="yes (harmless)")
        self.assertEqual(display(source, fields, {"range": "old"}),
                         dict(duration="1 Runde/Stufe (A)", spell_resistance="Ja (harmlos)"))

    def test_no_invention_or_truncation(self):
        fields = dict(casting_time="1 standard action", components="V, S")
        source = "<strong>Komponenten:</strong> V, G"
        self.assertEqual(display(source, fields, {}), dict(components="V, G"))
        for extra in [", M", " (Sonderfall)", "<br>" + source, "<em>mehr</em>", "<br>und Material"]:
            self.assertEqual(display(source + extra, fields, {}), {})


if __name__ == "__main__":
    unittest.main()
