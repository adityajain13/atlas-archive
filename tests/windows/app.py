"""Uses the installed app on Windows as a person would: reading, new chapters, old PDFs, a Kobo.

Runs after run.py, on the library it left behind. Usage: python app.py <certificate> <its key>
"""
import json, os, re, sqlite3, subprocess, sys, time, urllib.request, winreg, zipfile

from playwright.sync_api import sync_playwright
from reportlab.pdfgen import canvas

from common import *

crt, crt_key = map(os.path.abspath, sys.argv[1:3])
HERE = os.path.abspath("made-up")
KOBO = os.path.join(HERE, "kobo")


def pdf(name, title, link, chapters=2):
    c = canvas.Canvas(os.path.join(HERE, name))
    c.setTitle(title)
    c.drawString(72, 760, title)
    c.drawString(72, 740, "by Ila Brandt")
    if link:
        c.drawString(72, 720, link)
    c.showPage()
    for n in range(1, chapters + 1):
        c.setFont("Helvetica-Bold", 18)
        c.drawString(72, 760, f"Chapter {n}")
        c.setFont("Helvetica", 12)
        for i in range(24):
            c.drawString(72, 720 - i * 26, f"Mara counted boat {n * 100 + i} from the harbour wall and wrote it down.")
        c.showPage()
    c.save()


def sql(q, *a):
    con = sqlite3.connect(os.path.join(DATA, "library", "library.db"))
    rows = con.execute(q, a).fetchall()
    con.close()
    return rows


def main():
    os.makedirs(HERE, exist_ok=True)
    serve_sites(crt, crt_key)
    stop()
    # Lets this test look inside the app's page. An app run as administrator takes it only from the machine's settings.
    key = r"SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
    with winreg.CreateKey(winreg.HKEY_LOCAL_MACHINE, key) as k:
        winreg.SetValueEx(k, "atlas-archive.exe", 0, winreg.REG_SZ, "--remote-debugging-port=9222")
    subprocess.Popen([EXE])
    check("the app opens", bool(until(on_screen, 40)))
    with sync_playwright() as p:
        until(lambda: urllib.request.urlopen("http://127.0.0.1:9222/json", timeout=3).read(), 40)
        web = until(lambda: p.chromium.connect_over_cdp("http://127.0.0.1:9222"), 40)
        page = until(lambda: next(q for c in web.contexts for q in c.pages if "localhost" in q.url or "tauri" in q.url), 20)
        check("the test can see the app's page", bool(page), [q.url for c in web.contexts for q in c.pages] if web else "not attached")
        page.set_default_timeout(15000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
        text = lambda: page.inner_text("body")
        ask = lambda name, args={}: page.evaluate("([n, a]) => window.__TAURI_INTERNALS__.invoke(n, a)", [name, args])

        page.get_by_role("link", name="Library").first.click()
        time.sleep(1)
        shot("library")

        # Our own title bar
        box = page.get_by_role("button", name="Maximise").bounding_box()
        check("the window has its own buttons, in the corner", bool(box) and box["y"] <= 1, box)
        page.get_by_role("button", name="Maximise").click()
        check("Maximise works", bool(until(lambda: page.get_by_role("button", name="Restore").count(), 10)))
        page.get_by_role("button", name="Restore").click()

        # Reading
        fic = sql("SELECT id FROM fics WHERE site_number = '5550001'")[0][0]
        page.evaluate(f"location.hash = '#/fic/{fic}'")
        page.get_by_role("link", name="Start reading").click()
        check("the reader shows the story", bool(until(lambda: page.locator("[data-b]").count() > 3)), text()[:200])
        time.sleep(4)
        shot("reader")
        for _ in range(3):
            page.keyboard.press("Space")
            time.sleep(0.7)
        time.sleep(3)
        spot = sql("SELECT chapter, block, progress FROM spots WHERE fic_id = ?", fic)
        check("the spot is saved", bool(spot) and spot[0][2] > 0, spot)
        check("the fic is marked Reading", sql("SELECT reading_status FROM fics WHERE id = ?", fic)[0][0] in ("reading", "read"))
        page.keyboard.press("Control+f")
        page.get_by_role("searchbox").or_(page.get_by_role("textbox")).first.fill("lamp")
        check("search finds words", bool(until(lambda: "lamp" in text().lower() and page.locator("strong, mark, b").count() > 0, 10)), text()[:200])
        shot("search")
        page.evaluate("history.back()")
        time.sleep(1)
        page.evaluate(f"location.hash = '#/fic/{fic}'")
        check("the fic page offers to go on", bool(until(lambda: "%" in text() and "Continue" in text())), text()[:300])
        shot("ficpage")

        # New chapters
        old = SITES["/works/900003"]
        third = '<div id="chapter-3" class="chapter" role="article"><h3 class="title">Chapter 3: The Third Lamp</h3><div class="userstuff module" role="article">' + "".join(f"<p>Oren lit lamp {i} and Mara wrote the number under the last one.</p>" for i in range(20)) + "<p>It was a warning that the the lamps were a threatto the boats, and Mara had had enough.</p><p>She walked pastt the pier.</p></div></div>"
        SITES["/works/900003"] = lambda: old().replace("2/3", "3/3").replace('</div>\n</div>\n</div>\n<div class="end notes module" id="work_endnotes"', "</div>\n</div>\n" + third + '</div>\n<div class="end notes module" id="work_endnotes"')
        ao3 = sql("SELECT id FROM fics WHERE site_number = '900003'")[0][0]
        page.evaluate(f"location.hash = '#/fic/{ao3}'")
        page.get_by_role("button", name="Check for new chapters").click()
        check("a new chapter is added", bool(until(lambda: sql("SELECT chapters, fic_status FROM fics WHERE id = ?", ao3)[0] == (3, "finished"), 60)), (sql("SELECT chapters, fic_status FROM fics WHERE id = ?", ao3), text()[:400]))
        time.sleep(2)
        shot("newchapter")

        # Typos: the sure ones are fixed and listed, and Undo puts the author's text back
        clean = os.path.join(DATA, "library", "clean", f"{ao3}.epub")
        def story():
            with zipfile.ZipFile(clean) as z:
                return "\n".join(z.read(n).decode("utf8", "replace") for n in z.namelist() if n.endswith("html"))
        check("sure typos are fixed in the clean copy", bool(until(lambda: "that the lamps were a threat to the boats" in story(), 20)), story()[-900:])
        check("good English is left alone", "had had enough" in story())
        fixes = ask("fixes_list", {"ficId": ao3})
        check("the fixes are listed", {"the the", "threatto"} <= {f["old"] for f in fixes}, fixes)
        page.evaluate(f"location.hash = '#/review?tab=typos&fic={ao3}'")
        page.get_by_text("Fixed by itself").click()
        time.sleep(1)
        shot("typos")
        row = page.get_by_role("listitem").filter(has=page.locator("del", has_text="threatto"))
        row.get_by_role("button", name="Undo").click()
        check("Undo puts the author's text back", bool(until(lambda: "a threatto the boats" in story(), 20)), story()[-900:])
        row = page.get_by_role("listitem").filter(has=page.locator("del", has_text="the the"))
        row.get_by_role("button", name="Edit").click()
        own = page.get_by_role("textbox", name="The line in your words")
        own.fill(own.input_value().replace("a warning", "a sign"))
        shot("ownwords")
        page.get_by_role("button", name="Save", exact=True).click()
        check("a typo can be put in own words", bool(until(lambda: "a sign that the lamps were" in story(), 20)), story()[-900:])
        original = sql("SELECT sha256 FROM originals WHERE fic_id = ? AND current = 1", ao3)[0][0]
        with zipfile.ZipFile(os.path.join(DATA, "library", "originals", f"{original}.epub")) as z:
            kept = "".join(z.read(n).decode("utf8", "replace") for n in z.namelist() if n.endswith("html"))
        check("the original keeps every typo", "the the lamps were a threatto the boats" in kept)

        # A small edit: right click a word, fix the line
        page.evaluate(f"location.hash = '#/fic/{ao3}'")
        page.get_by_role("link", name="Start reading").or_(page.get_by_role("link", name="Continue")).first.click()
        until(lambda: page.locator("[data-b]").count() > 3)
        ask("reader_save_spot", {"id": ao3, "spot": {"chapter": 2, "block": 3, "char": 0, "text": ""}, "atEnd": False})
        page.evaluate("history.back()")
        page.get_by_role("link", name="Continue").first.click()
        line = page.locator("[data-b]", has_text="Oren lit lamp 4 and").first
        line.wait_for()
        line.scroll_into_view_if_needed()
        line.click(button="right", position={"x": 12, "y": 12})
        area = page.get_by_role("dialog").get_by_role("textbox")
        area.fill(area.input_value().replace("Oren", "Wren"))
        shot("edit")
        page.get_by_role("button", name="Save", exact=True).click()
        check("a small edit is saved", bool(until(lambda: "Wren lit lamp 4" in story(), 20)), story()[-900:])
        offer = page.get_by_role("button", name="Change them all")
        check("it offers to change the word everywhere", bool(until(lambda: offer.count(), 10)), text()[-400:])
        offer.click()
        check("and does so", bool(until(lambda: "Oren lit" not in story() and "Wren lit lamp 19" in story(), 20)))
        check("the reader shows it", bool(until(lambda: "Wren lit lamp 4" in text(), 10)))
        shot("edited")

        # Old PDFs: one the site has, one already here, one gone from the site, one with no link
        one = "\n".join(l for l in fixture("ffnet_ch1.html").splitlines() if not l.startswith("<select"))
        SITES["/s/5550088/1/"] = lambda: one.replace("5550001", "5550088")
        pdf("a.pdf", "Fresh One", "https://www.fanfiction.net/s/5550088/1/Fresh-One")
        pdf("b.pdf", "Blue Quay Nights", "https://www.fanfiction.net/s/5550001/1/")
        pdf("c.pdf", "The Lost Ledger", "https://www.fanfiction.net/s/5559999/1/The-Lost-Ledger")
        pdf("d.pdf", "No Address", None)
        ask("import_paths", {"paths": [HERE]})
        check("a PDF brings a fresh copy", bool(until(lambda: in_library("5550088"), 90)), sql("SELECT * FROM wanted"))
        got = until(lambda: (in_library("5559999") or (0, 0, 0))[2] and in_library("5559999"), 150)
        time.sleep(3)
        check("a PDF whose fic is gone becomes the fic", bool(got) and got[2] == 2, (got, sql("SELECT * FROM wanted")))
        check("the one with no link waits for the person", [r[0] for r in sql("SELECT state FROM wanted WHERE from_kind = 'pdf'")] == ["no_link"], sql("SELECT * FROM wanted"))
        check("the picked PDFs are untouched", len([f for f in os.listdir(HERE) if f.endswith(".pdf")]) == 4)
        shot("pdfs")

        # A pretend Kobo: a drive with a .kobo folder
        os.makedirs(os.path.join(KOBO, ".kobo"), exist_ok=True)
        with open(os.path.join(KOBO, "someone-elses.epub"), "w") as f:
            f.write("not ours")
        subprocess.run(["subst", "K:", KOBO], check=True)
        folder = os.path.join(KOBO, "Fanfiction Archive")
        live = sql("SELECT COUNT(*) FROM fics WHERE removed = 0")[0][0]
        books = lambda: sorted(f for f in os.listdir(folder) if f.endswith(".kepub.epub")) if os.path.isdir(folder) else []
        # The fic run.py put straight into the database has no file, so it cannot be copied.
        check("everything goes on the Kobo by itself", bool(until(lambda: len(books()) >= live - 1, 60)), (live, books(), ask("kobo_state")))
        time.sleep(3)
        check("each file is a whole book", bool(books()) and all(zipfile.ZipFile(os.path.join(folder, b)).testzip() is None for b in books()))
        on_kobo = lambda: "".join(z.read(n).decode("utf8", "replace") for b in books() for z in [zipfile.ZipFile(os.path.join(folder, b))] for n in z.namelist() if n.endswith("html"))
        plain = lambda: re.sub("<[^>]+>", "", on_kobo())
        check("the Kobo has the edited text", "Wren lit lamp 4" in plain() and "Oren lit" not in plain())
        ask("fixes_answer", {"items": [{"fic_id": ao3, "key": f["key"]} for f in fixes if f["old"] == "threatto"], "apply": True})
        ask("kobo_sync")
        check("a later fix reaches the Kobo too", bool(until(lambda: "a threat to the boats" in plain(), 40)), ask("kobo_state"))
        check("other files on it are left alone", os.path.exists(os.path.join(KOBO, "someone-elses.epub")))
        page.evaluate("location.hash = '#/sync'")
        time.sleep(2)
        shot("kobo")
        print("        kobo", json.dumps(ask("kobo_state")))

        out = os.path.join(HERE, "answers.zip")
        ask("export_answers", {"destPath": out})
        told = json.loads(zipfile.ZipFile(out).read("answers.json"))
        check("the answers can be saved to a file", any(t["answered"] for t in told["typos"]) and len(told["fics"]) > 0)
        subprocess.run(["subst", "K:", "/D"])

        # A series, and the bookmarks of someone who has to sign in first
        def sign_in(host):
            """Presses the log in link of a made-up sign in page. Such a page never finishes loading, and then the test
            may not get hold of it, so the link is reached with the keyboard, as a person would."""
            web2 = p.chromium.connect_over_cdp("http://127.0.0.1:9222")
            site = until(lambda: next((q for c in web2.contexts for q in c.pages if host in q.url), None), 10)
            print("        signs in by", "the page" if site else "the keyboard")
            if site:
                site.evaluate("document.querySelector('#go').click()")
                return
            site_window(front=True)
            time.sleep(1)
            for key in (0x09, 0x09, 0x0D):
                user32.keybd_event(key, 0, 0, 0)
                user32.keybd_event(key, 0, 2, 0)
                time.sleep(0.2)

        page.evaluate("location.hash = '#/mine/series-77'")
        check("a series is read", bool(until(lambda: "Harbour Lights" in text() and "Second Tide" in text(), 40)), text()[:400])
        check("the library knows the series", bool(until(lambda: "Harbour Lights" in sql("SELECT series FROM fics WHERE site_number = '900003'")[0][0], 5)))
        shot("series")
        page.evaluate("location.hash = '#/mine/ao3'")
        page.get_by_role("button", name="Get my bookmarks").click()
        check("it asks for the sign in, in a window", bool(until(lambda: "Sign in to AO3" in text() and site_window(), 40)), (text()[:400], site_window()))
        shot("signin")
        sign_in("archiveofourown")
        check("the bookmarks are read", bool(until(lambda: "Bell Weather" in text(), 60)), text()[:400])
        check("the window is put away", bool(until(lambda: not site_window(), 10)))
        shot("bookmarks")
        page.get_by_label("I have read these").check()
        page.get_by_role("button", name=re.compile("^Add all")).click()
        check("all of them are added as read", bool(until(lambda: sql("SELECT as_read FROM wanted WHERE key = 'ao3-900044'") == [(1,)], 15)), sql("SELECT key, as_read FROM wanted"))
        page.evaluate("location.hash = '#/mine/ffnet'")
        page.get_by_role("button", name="Get my favourites").click()
        check("FF.net asks for the sign in too", bool(until(lambda: "Sign in to FF.net" in text() and site_window(), 40)), (text()[:400], site_window()))
        page.get_by_role("button", name="Stop").click()
        check("Stop stops a list", bool(until(lambda: page.get_by_role("button", name="Get the list again").count(), 10)), text()[:400])
        page.get_by_role("button", name="Get the list again").click()
        until(lambda: "Sign in to FF.net" in text(), 40)
        until(site_window, 20)
        sign_in("fanfiction.net")
        check("the favourites are read", bool(until(lambda: "Gull Song" in text(), 60)), text()[:400])

        # Ctrl+W closes the site window, as in a browser
        ask("site_open", {"url": "https://archiveofourown.org/works/900003"})
        ask("site_show", {"show": True})
        check("the site window shows", bool(until(site_window, 10)))
        time.sleep(3)
        site_window(front=True)
        time.sleep(1)
        shot("sitewindow")
        ctrl_w()
        check("Ctrl+W closes it", bool(until(lambda: not site_window(), 10)))
        check("and only it", bool(on_screen()), on_screen())

        # Canadian spelling, with its switch
        page.evaluate("location.hash = '#/settings'")
        switch = page.get_by_role("switch", name="Canadian spelling")
        page.evaluate("""() => {
            window.sawRecheck = false;
            new MutationObserver(() => {
                if (document.querySelector('[role=progressbar][aria-label="Rechecking your fics"]')) window.sawRecheck = true;
            }).observe(document.body, { childList: true, subtree: true });
        }""")
        switch.click()
        check("Canadian spelling turns off", bool(until(lambda: ask("spelling") is False, 10)))
        switch.click()
        check("and on again", bool(until(lambda: ask("spelling") is True, 10)))
        if sql("SELECT COUNT(*) FROM fics WHERE removed = 0")[0][0] > 1:
            check("a recheck is shown while it runs", bool(until(lambda: page.evaluate("window.sawRecheck"), 30)))
        time.sleep(1)
        shot("spelling")

        # Deleting a fic for good
        page.evaluate(f"location.hash = '#/fic/{ao3}'")
        page.get_by_role("button", name="Remove", exact=True).click()
        page.get_by_role("alertdialog").get_by_role("button", name="Remove").click()
        check("a fic is removed", bool(until(lambda: sql("SELECT removed FROM fics WHERE id = ?", ao3) == [(1,)], 15)), sql("SELECT removed FROM fics WHERE id = ?", ao3))
        page.evaluate(f"location.hash = '#/fic/{ao3}'")
        page.get_by_role("button", name="Delete for good").click()
        page.get_by_role("alertdialog").get_by_role("button", name="Delete for good").click()
        check("and deleted for good, with its files", bool(until(lambda: not sql("SELECT id FROM fics WHERE id = ?", ao3) and not os.path.exists(clean), 15)), text()[:400])

        page.evaluate("location.hash = '#/all'")
        time.sleep(1.5)
        shot("allfics")
        check("no errors on the page", not errors, errors[:5])
        web.close()
    stop()


finish(main)
