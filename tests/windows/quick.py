import pyautogui
from common import *
setup, crt, key = map(os.path.abspath, sys.argv[1:4])
point_sites_here(); serve_sites(crt, key)
subprocess.Popen([setup]); time.sleep(8); pyautogui.press("enter")
until(lambda: os.path.exists(EXE), 60); time.sleep(4); pyautogui.press("escape")
os.makedirs(os.path.join(DATA, "links"), exist_ok=True)
open(os.path.join(DATA, "links", "0.txt"), "w").write(f"{FF}/s/5550001/1/\n{AO3}/works/900003")
subprocess.Popen([EXE, "--hidden", "--links"])
print("ready", until(lambda: in_library("5550001") and in_library("900003"), 90)); time.sleep(3); stop()
