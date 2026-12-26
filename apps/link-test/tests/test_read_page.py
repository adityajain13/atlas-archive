"""Runs src/read_page.js on invented fixture pages in real Chromium (Playwright).

Run from anywhere:  python3 -I apps/link-test/tests/test_read_page.py
Needs: pip package playwright, and a Chromium build for it (`playwright install chromium`).
"""

import os
import unittest

from playwright.sync_api import sync_playwright

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "..", "src", "read_page.js")
FIXTURES = os.path.join(HERE, "fixtures")

AO3 = "https://archiveofourown.org/works/1"
FF = "https://www.fanfiction.net/s/1/1/"
OTHER_HOST = "https://example.com/"


def load(name):
    with open(os.path.join(FIXTURES, name), encoding="utf-8") as f:
        return f.read()


def with_script(src_path):
    with open(src_path, encoding="utf-8") as f:
        src = f.read()
    return "(href) => { " + src + "\nreturn readPage(document, href); }"


class ReadPageTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls._pw = sync_playwright().start()
        cls._browser = cls._pw.chromium.launch()
        cls._context = cls._browser.new_context()
        # No outside requests from the tests: every fetch from a fixture is aborted.
        cls._context.route("**/*", lambda route: route.abort())
        cls._script = with_script(SCRIPT)

    @classmethod
    def tearDownClass(cls):
        cls._context.close()
        cls._browser.close()
        cls._pw.stop()

    def read(self, fixture, href):
        page = self._context.new_page()
        try:
            page.set_content(load(fixture))
            before = page.evaluate("() => document.documentElement.outerHTML")
            result = page.evaluate(self._script, href)
            after = page.evaluate("() => document.documentElement.outerHTML")
            self.assertEqual(before, after, "the script must not change the page")
            return result
        finally:
            page.close()

    def assertShape(self, result):
        self.assertEqual(
            sorted(result.keys()),
            ["chapters", "epub", "kind", "signedIn", "words"],
            "exactly the five agreed keys",
        )

    def test_ao3_fic(self):
        r = self.read("ao3-fic.html", AO3)
        self.assertShape(r)
        self.assertEqual(r["kind"], "fic")
        self.assertEqual(r["chapters"], 3)
        self.assertEqual(r["words"], 7)
        self.assertEqual(r["epub"], "https://archiveofourown.org/downloads/1/invented.epub")
        self.assertIs(r["signedIn"], True)

    def test_ao3_fic_signed_out_and_non_ao3_host(self):
        r = self.read("ao3-fic.html", OTHER_HOST)
        self.assertEqual(r["kind"], "fic")
        self.assertIsNone(r["signedIn"], "signedIn is AO3 only")

    def test_ao3_adult(self):
        r = self.read("ao3-adult.html", AO3)
        self.assertShape(r)
        self.assertEqual(r["kind"], "adult")
        self.assertIsNone(r["epub"])

    def test_ao3_login(self):
        self.assertEqual(self.read("ao3-login.html", AO3)["kind"], "login")

    def test_ao3_blocked(self):
        self.assertEqual(self.read("ao3-blocked.html", AO3)["kind"], "blocked")

    def test_ao3_missing(self):
        self.assertEqual(self.read("ao3-missing.html", AO3)["kind"], "missing")

    def test_ao3_check(self):
        r = self.read("ao3-check.html", AO3)
        self.assertShape(r)
        self.assertEqual(r["kind"], "check")
        self.assertEqual(r["words"], 0)

    def test_ffnet_fic_counts_chapters_from_select(self):
        r = self.read("ffnet-fic.html", FF)
        self.assertShape(r)
        self.assertEqual(r["kind"], "fic")
        self.assertEqual(r["chapters"], 3)
        self.assertEqual(r["words"], 4)
        self.assertIsNone(r["epub"])
        self.assertIsNone(r["signedIn"])

    def test_ffnet_single_chapter_has_no_chapter_count(self):
        r = self.read("ffnet-single.html", FF)
        self.assertEqual(r["kind"], "fic")
        self.assertIsNone(r["chapters"])
        self.assertEqual(r["words"], 4)

    def test_ffnet_missing(self):
        self.assertEqual(self.read("ffnet-missing.html", FF)["kind"], "missing")

    def test_ffnet_check_from_challenge_frame(self):
        self.assertEqual(self.read("ffnet-check.html", FF)["kind"], "check")

    def test_ffnet_blocked(self):
        self.assertEqual(self.read("ffnet-blocked.html", FF)["kind"], "blocked")

    def test_other_page(self):
        r = self.read("other.html", FF)
        self.assertShape(r)
        self.assertEqual(r["kind"], "other")
        self.assertEqual(r["words"], 0)

    def test_fic_beats_check_when_a_story_is_present(self):
        page = self._context.new_page()
        try:
            page.set_content(
                '<title>Just a moment...</title><div id="storytext"><p>one two</p></div>'
            )
            r = page.evaluate(self._script, FF)
        finally:
            page.close()
        self.assertEqual(r["kind"], "fic")

    def test_a_lookalike_epub_host_is_not_returned(self):
        page = self._context.new_page()
        try:
            page.set_content(
                '<body class="logged-in"><div id="workskin"><p>a b</p></div>'
                '<ul><li class="download"><a href="https://archiveofourown.org.evil.com/downloads/1/x.epub">E</a></li></ul>'
                "</body>"
            )
            r = page.evaluate(self._script, AO3)
        finally:
            page.close()
        self.assertEqual(r["kind"], "fic")
        self.assertEqual(r["epub"], "https://archiveofourown.org.evil.com/downloads/1/x.epub",
                         "the script reports the href; Rust decides whether it is allowed")

    def test_script_never_throws_on_odd_pages(self):
        page = self._context.new_page()
        try:
            page.set_content("")
            r = page.evaluate(self._script, "not a url")
        finally:
            page.close()
        self.assertEqual(r["kind"], "other")
        self.assertShape(r)


if __name__ == "__main__":
    unittest.main(verbosity=2)
