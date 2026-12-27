"""Drives the installer window on Windows with the keyboard and checks what it leaves on the PC."""
import base64, ctypes, io, os, subprocess, sys, time, winreg

import psutil, pyautogui
from PIL import ImageGrab

setup = os.path.abspath(sys.argv[1])
NAME = "Fanfiction Archive"
LOCAL, ROAM = os.environ["LOCALAPPDATA"], os.environ["APPDATA"]
EXE = os.path.join(LOCAL, NAME, "atlas-archive.exe")
MENU = os.path.join(ROAM, r"Microsoft\Windows\Start Menu\Programs")
DESK = os.path.join(os.environ["USERPROFILE"], "Desktop", NAME + ".lnk")
failed = []


def check(what, ok, seen=""):
    print(("ok      " if ok else "FAILED  ") + what, seen if not ok else "", flush=True)
    if not ok:
        failed.append(what)


def until(fn, seconds=30):
    end = time.time() + seconds
    while time.time() < end:
        if fn():
            return True
        time.sleep(0.5)
    return False


def shot(name):
    img = ImageGrab.grab()
    img.thumbnail((1000, 800))
    buf = io.BytesIO()
    img.convert("RGB").save(buf, "JPEG", quality=60)
    print(f"SHOT {name} {base64.b64encode(buf.getvalue()).decode()}", flush=True)


def running(name):
    return [p.pid for p in psutil.process_iter(["name"]) if p.info["name"] == name]


def at_start():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Run") as k:
            return winreg.QueryValueEx(k, NAME)[0]
    except OSError:
        return None


def target(link):
    out = subprocess.run(["powershell", "-NoProfile", "-Command", f"(New-Object -ComObject WScript.Shell).CreateShortcut('{link}').TargetPath"], capture_output=True, text=True)
    return out.stdout.strip()


def drawn():
    """The window's button is on the screen, so its page is there to take a key."""
    img = ImageGrab.grab().convert("RGB")
    img.thumbnail((500, 400))
    return sum(abs(r - 169) < 14 and abs(g - 189) < 14 and abs(b - 95) < 14 for r, g, b in img.getdata()) > 60


def opened():
    check("the installer window is drawn", until(drawn, 60))
    time.sleep(5)


def to_front():
    """Clicks beside the installer's picture, as a person would. A program started by a script opens behind."""
    user32 = ctypes.windll.user32
    user32.ShowWindow(user32.FindWindowW(None, NAME), 6)
    time.sleep(1)
    box = (ctypes.c_long * 4)()
    user32.GetWindowRect(user32.FindWindowW(None, "Install " + NAME), box)
    pyautogui.click(box[0] + 30, box[3] - 30)
    time.sleep(0.5)


def close_app():
    subprocess.run(["taskkill", "/F", "/IM", "atlas-archive.exe"], capture_output=True)
    time.sleep(2)


scan = subprocess.run([r"C:\Program Files\Windows Defender\MpCmdRun.exe", "-Scan", "-ScanType", "3", "-File", setup, "-DisableRemediation"], capture_output=True, text=True)
print("Defender:", scan.returncode, scan.stdout.strip()[-300:].replace("\r\n", " | "))

menu_before = set(os.listdir(MENU))
p = subprocess.Popen([setup])
opened()
shot("setup1")
pyautogui.press("enter")  # Install has the focus
check("it installs", until(lambda: os.path.exists(EXE), 60))
check("a Start menu shortcut, not in a folder", until(lambda: set(os.listdir(MENU)) - menu_before == {NAME + ".lnk"}), set(os.listdir(MENU)) - menu_before)
check("the shortcut opens the app", target(os.path.join(MENU, NAME + ".lnk")).lower() == EXE.lower(), target(os.path.join(MENU, NAME + ".lnk")))
check("no desktop shortcut unless asked", not os.path.exists(DESK))
check("not started with Windows unless asked", at_start() is None, at_start())
time.sleep(2)
shot("setup2")
check("the app is not opened unasked", not running("atlas-archive.exe"))
pyautogui.press("enter")  # Open has the focus
check("Open starts the app", until(lambda: running("atlas-archive.exe")))
check("the installer closes", until(lambda: p.poll() is not None))
time.sleep(5)

# Again, with the app open: an update that also turns on the other two options
p = subprocess.Popen([setup])
opened()
to_front()
pyautogui.press("tab", presses=5, interval=0.2)  # past the two window buttons and the first option, which is on
pyautogui.press("space")
pyautogui.press("tab")
pyautogui.press("space")
time.sleep(1)
shot("setup3")
pyautogui.press("tab")
pyautogui.press("enter")
check("an update adds the desktop shortcut", until(lambda: os.path.exists(DESK), 60))
check("and starts with Windows", until(lambda: at_start() == EXE + " --hidden"), at_start())
time.sleep(3)
shot("setup4")
pyautogui.press("escape")
check("Escape closes it", until(lambda: p.poll() is not None))
check("the Start menu shortcut is still there", os.path.exists(os.path.join(MENU, NAME + ".lnk")))
left = [f for f in os.listdir(os.environ["TEMP"]) if f.startswith(NAME)]
check("no unpacked files stay behind", not left, left)

close_app()
subprocess.run([os.path.join(LOCAL, NAME, "uninstall.exe"), "/S"])
check("uninstalling removes the app", until(lambda: not os.path.exists(EXE), 60))
check("and its shortcuts", until(lambda: not os.path.exists(DESK) and not os.path.exists(os.path.join(MENU, NAME + ".lnk"))))
print("FAILED" if failed else "ALL OK", failed)
sys.exit(1 if failed else 0)
