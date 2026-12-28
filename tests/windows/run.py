"""Installs the app on Windows, starts it, and drives the Firefox extension on made-up pages.

Usage: python run.py <setup.exe> <extension.zip> <certificate> <its key>
The two sites are never reached: Firefox goes through a small proxy here, and the hosts file
points the app's own window at a small copy of made-up pages on this machine.
"""
import http.server, os, sqlite3, subprocess, sys, threading, time

from selenium import webdriver
from selenium.webdriver.common.by import By

from common import *

setup, xpi, crt, key = map(os.path.abspath, sys.argv[1:5])


def main():
    point_sites_here()
    serve_sites(crt, key)
    subprocess.run([setup, "/S"], check=True, timeout=300)
    check("the setup installs the app", bool(until(lambda: os.path.exists(EXE), 60)), EXE)
    subprocess.Popen([EXE])
    check("the app opens a window", bool(until(on_screen, 40)), running())
    db = os.path.join(DATA, "library", "library.db")
    check("the library is made", bool(until(lambda: os.path.exists(db))))
    check("Firefox is told about the app", bool(until(lambda: os.path.exists(os.path.join(DATA, "firefox.json")))))
    time.sleep(6)
    shot("app")
    con = sqlite3.connect(db)
    con.execute("INSERT INTO fics (site, site_number, seed, title, author, added_at, reading_status, uid) VALUES ('ao3', '900002', 's', 'Lamp Count', 'Ila Brandt', '2026-01-01T00:00:00Z', 'to_read', 'u1')")
    con.commit()
    con.close()
    stop()

    # The same start the extension makes, without Firefox
    os.makedirs(os.path.join(DATA, "links"), exist_ok=True)
    with open(os.path.join(DATA, "links", "0.txt"), "w") as f:
        f.write(f"{FF}/s/5550077/1/")
    subprocess.Popen([EXE, "--hidden", "--links"])
    check("a hidden start takes a waiting link", bool(until(lambda: waiting() == [], 40)), waiting())
    got = until(lambda: in_library("5550077"), 60)
    check("a fic from FF.net's phone page is added", bool(got) and got[0] == "Harbour Count", got)
    got = until(lambda: (in_library("5550077") or (0, None))[1], 60)
    check("its summary comes from the author's page", got == "Mara counts boats and nobody asks why.", got)
    check("a hidden start keeps running, unseen", len(running()) == 1 and not on_screen(), (running(), on_screen()))
    stop()

    proxy = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Proxy)
    threading.Thread(target=proxy.serve_forever, daemon=True).start()
    o = webdriver.FirefoxOptions()
    # This machine runs everything as administrator, and Firefox steps down from that by itself. The app's
    # own browser part cannot run at two levels, so Firefox stays where the app is, as on a normal PC.
    o.add_argument("--no-deelevate")
    for k, v in {
        "network.proxy.type": 1, "network.proxy.http": "127.0.0.1", "network.proxy.http_port": proxy.server_port,
        "network.stricttransportsecurity.preloadlist": False, "dom.security.https_first": False,
        "dom.security.https_first_schemeless": False, "dom.security.https_only_mode": False,
    }.items():
        o.set_preference(k, v)
    ff = webdriver.Firefox(options=o, service=webdriver.FirefoxService(service_args=["--allow-system-access"]))
    print("Firefox", ff.capabilities["browserVersion"])
    ff.install_addon(xpi, temporary=True)
    time.sleep(3)
    buttons = lambda: [b.text.replace("\u2713 ", "") for b in ff.find_elements(By.CLASS_NAME, "fanfiction-archive-button")]

    ff.get(f"{AO3}/tags/x/works")
    want = ["Archive", "In library", "Archive"]
    check("a list has a button per fic, and marks the one in the library while the app is closed", bool(until(lambda: buttons() == want)), buttons())
    check("looking does not start the app", running() == [], running())
    shot("list")

    ff.find_elements(By.CLASS_NAME, "fanfiction-archive-button")[2].click()
    check("the button says sent", bool(until(lambda: buttons()[2] == "Sent")), buttons())
    check("the app starts by itself", bool(until(running)), running())
    check("the app takes the link", bool(until(lambda: waiting() == [], 40)), waiting())
    time.sleep(3)
    got = until(lambda: in_library("900003"), 60)
    check("the AO3 fic is added", bool(got) and got[2] == 2, got)
    check("the app stays out of sight", len(running()) == 1 and not on_screen(), (running(), on_screen()))

    ff.get(f"{AO3}/works/900001/chapters/5")
    check("a fic page has a button", bool(until(lambda: buttons() == ["Archive"])), buttons())
    shot("fic")
    with ff.context("chrome"):
        ff.execute_script(f"const e = WebExtensionPolicy.getByID('{ID}').extension; e.apiManager.global.browserActionFor(e).triggerAction(window);")
    check("the toolbar button sends the open fic", bool(until(lambda: buttons() == ["Sent"])), buttons())

    # A page that is no fic: a line on the page that goes away, and never a Windows notification
    ff.get(f"{AO3}/tags/x/works")
    with ff.context("chrome"):
        ff.execute_script(f"const e = WebExtensionPolicy.getByID('{ID}').extension; e.apiManager.global.browserActionFor(e).triggerAction(window);")
    line = lambda: [x.text for x in ff.find_elements(By.CLASS_NAME, "fanfiction-archive-line")]
    check("a page that is no fic says so on the page", bool(until(lambda: any("not a fic" in t for t in line()), 10)), line())
    shot("notafic")
    check("and the line goes away", bool(until(lambda: line() == [], 15)), line())
    check("the extension cannot make Windows notifications", "notifications" not in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "apps", "firefox", "manifest.json")).read())

    ff.get(f"{AO3}/works/900001/chapters/5")
    until(lambda: buttons() == ["Archive"])
    ff.switch_to.new_window("tab")
    ff.get(f"{FF}/s/5550001/2/Salt")
    check("an FF.net page has a button", bool(until(lambda: buttons() == ["Archive"])), buttons())
    with ff.context("chrome"):
        ff.execute_script(f"const e = WebExtensionPolicy.getByID('{ID}').extension; e.emit('webext-menu-menuitem-click', {{menuItemId: 'tabs', modifiers: [], editable: false}}, null);")
    check("send every open fic: this tab", bool(until(lambda: buttons() == ["Sent"])), buttons())
    ff.switch_to.window(ff.window_handles[0])
    check("send every open fic: the other tab", bool(until(lambda: buttons() == ["Sent"])), buttons())
    check("the app took them all", bool(until(lambda: waiting() == [], 40)), waiting())

    got = until(lambda: (lambda r: r if r and r[2] else None)(in_library("5550001")), 90)
    check("the FF.net fic is added with every chapter", bool(got) and got[2] == 2, got)
    check("coming back marks it", bool(until(lambda: (ff.switch_to.window(ff.window_handles[1]), ff.refresh(), time.sleep(2), buttons() == ["In library"])[3], 30)), buttons())
    ff.quit()
    time.sleep(4)
    check("the app goes on after Firefox closes", len(running()) == 1, running())
    subprocess.Popen([EXE])
    check("opening it again shows its window", bool(until(on_screen)), running())
    time.sleep(3)
    shot("after")
    stop()


finish(main)
