"""What the Windows tests share: the made-up sites, looking at the app from outside, and screenshots."""
import base64, ctypes, http.server, io, os, sqlite3, ssl, subprocess, sys, threading, time, traceback
from ctypes import wintypes

import psutil
from PIL import ImageGrab

DATA = os.path.join(os.environ["APPDATA"], "ca.adityajain.atlasarchive")
EXE = os.path.join(os.environ["ProgramW6432"], "Fanfiction Archive", "atlas-archive.exe")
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
MENU = '<div id="greeting"><ul><li><a href="/users/quay_reader">Hi, quay_reader!</a></li></ul></div>'
NEVER = '<img src="/never.png" alt="">'


def marked(n, title, series=""):
    return f'<li class="bookmark blurb group"><h4 class="heading"><a href="/works/{n}">{title}</a> by <a rel="author" href="/users/ila">ila</a></h4><h5 class="fandoms heading"><a class="tag" href="/tags/t">Tidewatch</a></h5>{series}<dl class="stats"><dd class="words">4,200</dd></dl></li>'


SITES = {
    "/login.php": lambda: '<form><input type="password"></form><a id="go" href="/ffsigned">Log in</a>' + NEVER,
    "/account/settings.php": lambda: "<p>Settings</p>" + NEVER,
    "/favorites/story.php": lambda: '<table><tr><th>Story</th></tr><tr><td><a href="/s/5550088/1/Gull-Song">Gull Song</a></td><td><a href="/u/5/ila">ila</a></td><td>Tidewatch</td></tr></table>' if Sites.ff else "<p>Nothing here.</p>",
    "/users/login": lambda: '<form><input type="password"></form><a id="go" href="/signed">Log in</a>' + NEVER,
    "/users/quay_reader": lambda: MENU + "<p>Dashboard</p>" + NEVER,
    "/users/quay_reader/bookmarks": lambda: MENU + '<div id="main"><h2 class="heading">2 Bookmarks by quay_reader</h2><ol>' + marked(900003, "Tide Tables", '<ul class="series"><li>Part <strong>1</strong> of <a href="/series/77">Harbour Lights</a></li></ul>') + marked(900044, "Bell Weather") + "</ol></div>" + NEVER,
    "/series/77": lambda: '<div id="main"><h2 class="heading">Harbour Lights</h2><ul class="series work index group">' + marked(900003, "Tide Tables", '<ul class="series"><li>Part <strong>1</strong> of <a href="/series/77">Harbour Lights</a></li></ul>').replace("bookmark blurb", "work blurb") + marked(900045, "Second Tide").replace("bookmark blurb", "work blurb") + "</ul></div>" + NEVER,
    "/works/900003": lambda: fixture("ao3_multi_facts.html") + fixture("ao3_multi_work.html"),
    "/s/5550001/1/": lambda: fixture("ffnet_ch1.html"),
    "/s/5550001/2/": lambda: fixture("ffnet_ch2.html"),
    "/s/5550077/1/": lambda: '<div id="content"><div align="center"><b>Harbour Count</b> by <a href="/u/77/ila">ila</a></div><a href="/book/">Books</a> » <a href="/book/Quay/">Quay</a> Rated: T, English, Words: 1k+, Published: <span>1/2/2026</span><hr>Chapter 1: One<br></div><div id="storycontent">' + "".join(f"<p>Mara counted boat {i} and wrote it down in the long book.</p>" for i in range(30)) + "</div>",
    "/u/77/": lambda: '<div class="bs"><a href="/s/5550077/1/Harbour-Count">Harbour Count</a> Mara counts boats and nobody asks why.<div class="gray">Quay, T, English</div></div>',
}


class Sites(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        # A picture that never comes, as an ad can be.
        if self.path == "/never.png":
            time.sleep(120)
            return
        # Signing in on AO3: the button goes to /signed, and from then on the sign in page leads to the person's own.
        if self.path == "/signed":
            Sites.signed = True
        if self.path == "/signed" or (self.path == "/users/login" and Sites.signed):
            self.send_response(302)
            self.send_header("Location", "/users/quay_reader")
            self.end_headers()
            return
        if self.path == "/ffsigned":
            Sites.ff = True
        if self.path == "/ffsigned" or (self.path == "/login.php" and Sites.ff):
            self.send_response(302)
            self.send_header("Location", "/account/settings.php")
            self.end_headers()
            return
        page = SITES.get(self.path.split("?")[0])
        self.send_response(200 if page else 404)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        self.wfile.write(("<!DOCTYPE html><title>Made up</title><body>" + (page() if page else "Page not found")).encode())
        print("        page", self.headers.get("Host"), self.path, flush=True)

    signed = ff = False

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
    pids = []
    for p in psutil.process_iter(["name"]):
        try:
            # A process that was ended can stay listed for a while. It has no threads any more.
            if p.info["name"] == "atlas-archive.exe" and ID not in p.cmdline() and p.num_threads() > 0:
                pids.append(p.pid)
        except psutil.NoSuchProcess:
            pass
    return pids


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


def site_window(front=False):
    """Whether the site window is on the screen. With front set it is clicked first, so keys go to it."""
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def look(h, _):
        text = ctypes.create_unicode_buffer(200)
        user32.GetWindowTextW(h, text, 200)
        if user32.IsWindowVisible(h) and text.value == "Fanfiction Archive: site":
            found.append(h)
        return True

    user32.EnumWindows(look, 0)
    if found and front:
        user32.SetForegroundWindow(found[0])
        r = wintypes.RECT()
        user32.GetWindowRect(found[0], ctypes.byref(r))
        user32.SetCursorPos((r.left + r.right) // 2, (r.top + r.bottom) // 2)
        user32.mouse_event(2, 0, 0, 0, 0)
        user32.mouse_event(4, 0, 0, 0, 0)
    return bool(found)


def ctrl_w():
    for key, up in ((0x11, 0), (0x57, 0), (0x57, 2), (0x11, 2)):
        user32.keybd_event(key, 0, up, 0)
        time.sleep(0.05)


def stop():
    subprocess.run(["taskkill", "/F", "/IM", "atlas-archive.exe"], capture_output=True)
    time.sleep(2)
    end = time.time() + 20
    while running() and time.time() < end:
        time.sleep(0.5)


def waiting():
    d = os.path.join(DATA, "links")
    return os.listdir(d) if os.path.isdir(d) else None


def point_sites_here():
    with open(r"C:\Windows\System32\drivers\etc\hosts", "a") as f:
        for h in ("archiveofourown.org", "www.archiveofourown.org", "fanfiction.net", "www.fanfiction.net", "m.fanfiction.net"):
            f.write(f"\n127.0.0.1 {h}")


def finish(main):
    try:
        main()
    except Exception:
        traceback.print_exc()
        shot("error")
        failed.append("the test stopped")
    print("FAILED" if failed else "ALL OK", failed)
    sys.exit(1 if failed else 0)
