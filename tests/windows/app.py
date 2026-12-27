"""Uses the installed app on Windows as a person would: reading, new chapters, old PDFs, a Kobo.

Runs after run.py, on the library it left behind. Usage: python app.py <certificate> <its key>
"""
import json, os, sqlite3, subprocess, sys, time, urllib.request, winreg, zipfile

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
        page.get_by_role("button", name="Read", exact=True).or_(page.get_by_role("link", name="Read", exact=True)).first.click()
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
        check("the fic page offers to go on", bool(until(lambda: "%" in text() and ("Continue" in text() or "Read" in text()))), text()[:300])
        shot("ficpage")

        # New chapters
        old = SITES["/works/900003"]
        third = '<div id="chapter-3" class="chapter" role="article"><h3 class="title">Chapter 3: The Third Lamp</h3><div class="userstuff module" role="article">' + "".join(f"<p>Oren lit lamp {i} and Mara wrote the number under the last one.</p>" for i in range(20)) + "</div></div>"
        SITES["/works/900003"] = lambda: old().replace("2/3", "3/3").replace('</div>\n</div>\n</div>\n<div class="end notes module" id="work_endnotes"', "</div>\n</div>\n" + third + '</div>\n<div class="end notes module" id="work_endnotes"')
        ao3 = sql("SELECT id FROM fics WHERE site_number = '900003'")[0][0]
        page.evaluate(f"location.hash = '#/fic/{ao3}'")
        page.get_by_role("button", name="Check for new chapters").click()
        check("a new chapter is added", bool(until(lambda: sql("SELECT chapters, fic_status FROM fics WHERE id = ?", ao3)[0] == (3, "finished"), 60)), (sql("SELECT chapters, fic_status FROM fics WHERE id = ?", ao3), text()[:400]))
        time.sleep(2)
        shot("newchapter")

        # Old PDFs: one the site has, one already here, one gone from the site, one with no link
        one = "\n".join(l for l in fixture("ffnet_ch1.html").splitlines() if not l.startswith("<select"))
        SITES["/s/5550088/1/"] = lambda: one.replace("5550001", "5550088")
        pdf("a.pdf", "Fresh One", "https://www.fanfiction.net/s/5550088/1/Fresh-One")
        pdf("b.pdf", "Blue Quay Nights", "https://www.fanfiction.net/s/5550001/1/")
        pdf("c.pdf", "The Lost Ledger", "https://www.fanfiction.net/s/5559999/1/The-Lost-Ledger")
        pdf("d.pdf", "No Address", None)
        ask("import_paths", {"paths": [HERE]})
        check("a PDF brings a fresh copy", bool(until(lambda: in_library("5550088"), 90)), sql("SELECT * FROM wanted"))
        got = until(lambda: in_library("5559999"), 150)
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
        check("other files on it are left alone", os.path.exists(os.path.join(KOBO, "someone-elses.epub")))
        page.evaluate("location.hash = '#/sync'")
        time.sleep(2)
        shot("kobo")
        print("        kobo", json.dumps(ask("kobo_state")))
        subprocess.run(["subst", "K:", "/D"])

        page.evaluate("location.hash = '#/all'")
        time.sleep(1.5)
        shot("allfics")
        check("no errors on the page", not errors, errors[:5])
        web.close()
    stop()


finish(main)
