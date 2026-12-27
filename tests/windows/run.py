"""Installs the app on Windows, starts it, and drives the Firefox extension on made-up pages.

Usage: python run.py <setup.exe> <extension.zip> <certificate> <its key>
The two sites are never reached: Firefox goes through a small proxy here, and the hosts file
points the app's own window at a small copy of made-up pages on this machine.
"""
import base64, ctypes, http.server, io, os, sqlite3, ssl, subprocess, sys, threading, time, traceback
from ctypes import wintypes

import psutil
from PIL import ImageGrab
from selenium import webdriver
from selenium.webdriver.common.by import By

setup, xpi, crt, key = map(os.path.abspath, sys.argv[1:5])
DATA = os.path.join(os.environ["APPDATA"], "ca.adityajain.atlasarchive")
EXE = os.path.join(os.environ["LOCALAPPDATA"], "Fanfiction Archive", "atlas-archive.exe")
ID = "fanfiction-archive@adityajain.ca"
AO3, FF = "http://archiveofourown.org", "http://www.fanfiction.net"
user32 = ctypes.windll.user32
failed = []


def blurb(n, title):
    return f'<li class="work blurb group"><div class="header"><h4 class="heading"><a href="/works/{n}">{title}</a> by <a href="/users/x">Ila Brandt</a></h4></div><p>Made up.</p></li>'


PAGES = {
    "archiveofourown.org/works/900001/chapters/5": '<ul class="work navigation actions"><li><a href="#">Entire Work</a></li></ul><h2 class="title heading">Quay Ledger</h2><p>Made up.</p>',
    "archiveofourown.org/tags/x/works": f'<ol class="work index group">{blurb(900001, "Quay Ledger")}{blurb(900002, "Lamp Count")}{blurb(900003, "Tide Tables")}</ol>',
    "www.fanfiction.net/s/5550001/2/Salt": '<div id="profile_top"><b class="xcontrast_txt">What the Salt Kept</b></div>',
}


FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "crates", "archive-fetch", "tests", "fixtures")


def fixture(name):
    with open(os.path.join(FIXTURES, name), encoding="utf-8") as f:
        return f.read()


# What the app's own window sees. The phone page has no summary, so the author's page is opened for it.
SITES = {
    "/works/900003": lambda: fixture("ao3_multi_facts.html") + fixture("ao3_multi_work.html"),
    "/s/5550001/1/": lambda: fixture("ffnet_ch1.html"),
    "/s/5550001/2/": lambda: fixture("ffnet_ch2.html"),
    "/s/5550077/1/": lambda: '<div id="content"><div align="center"><b>Harbour Count</b> by <a href="/u/77/ila">ila</a></div><a href="/book/">Books</a> » <a href="/book/Quay/">Quay</a> Rated: T, English, Words: 1k+, Published: <span>1/2/2026</span><hr>Chapter 1: One<br></div><div id="storycontent">' + "".join(f"<p>Mara counted boat {i} and wrote it down in the long book.</p>" for i in range(30)) + "</div>",
    "/u/77/": lambda: '<div class="bs"><a href="/s/5550077/1/Harbour-Count">Harbour Count</a> Mara counts boats and nobody asks why.<div class="gray">Quay, T, English</div></div>',
}


class Sites(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        page = SITES.get(self.path.split("?")[0])
        self.send_response(200 if page else 404)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        self.wfile.write(("<!DOCTYPE html><title>Made up</title><body>" + (page() if page else "Page not found")).encode())
        print("        page", self.headers.get("Host"), self.path, flush=True)

    def log_message(self, *a):
        pass


def serve_sites(crt, key):
    subprocess.run(["certutil", "-addstore", "root", crt], check=True, capture_output=True)
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(crt, key)
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 443), Sites)
    srv.socket = ctx.wrap_socket(srv.socket, server_side=True)
    threading.Thread(target=srv.serve_forever, daemon=True).start()


def in_library(number):
    con = sqlite3.connect(os.path.join(DATA, "library", "library.db"))
    row = con.execute("SELECT title, summary, chapters FROM fics WHERE site_number = ?", (number,)).fetchone()
    con.close()
    return row


class Proxy(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = PAGES.get(self.path.split("://", 1)[-1].rstrip("/"))
        self.send_response(200 if body else 404)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        self.wfile.write(f"<!DOCTYPE html><title>Made up</title><body>{body or ''}".encode())

    def log_message(self, *a):
        pass


def check(what, ok, seen=""):
    print(("ok      " if ok else "FAILED  ") + what, seen if not ok else "", flush=True)
    if not ok:
        failed.append(what)


def until(fn, seconds=20):
    end = time.time() + seconds
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(0.5)
    return None


def shot(name):
    img = ImageGrab.grab()
    img.thumbnail((1000, 800))
    buf = io.BytesIO()
    img.convert("RGB").save(buf, "JPEG", quality=60)
    print(f"SHOT {name} {base64.b64encode(buf.getvalue()).decode()}", flush=True)


def running():
    return [p.pid for p in psutil.process_iter(["name"]) if p.info["name"] == "atlas-archive.exe" and ID not in p.cmdline()]


def on_screen():
    """Titles of the app's windows a person can see. It also has helper windows with other titles."""
    pids, titles = running(), []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def look(h, _):
        pid, text = wintypes.DWORD(), ctypes.create_unicode_buffer(200)
        user32.GetWindowThreadProcessId(h, ctypes.byref(pid))
        user32.GetWindowTextW(h, text, 200)
        if pid.value in pids and user32.IsWindowVisible(h) and text.value == "Fanfiction Archive":
            titles.append(text.value)
        return True

    user32.EnumWindows(look, 0)
    return titles


def stop():
    subprocess.run(["taskkill", "/F", "/IM", "atlas-archive.exe"], capture_output=True)
    time.sleep(2)


def waiting():
    d = os.path.join(DATA, "links")
    return os.listdir(d) if os.path.isdir(d) else None


def main():
    with open(r"C:\Windows\System32\drivers\etc\hosts", "a") as f:
        for h in ("archiveofourown.org", "www.archiveofourown.org", "fanfiction.net", "www.fanfiction.net", "m.fanfiction.net"):
            f.write(f"\n127.0.0.1 {h}")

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
    buttons = lambda: [b.text for b in ff.find_elements(By.CLASS_NAME, "fanfiction-archive-button")]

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

    got = until(lambda: in_library("5550001"), 90)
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


try:
    main()
except Exception:
    traceback.print_exc()
    shot("error")
    failed.append("the test stopped")
print("FAILED" if failed else "ALL OK", failed)
sys.exit(1 if failed else 0)
