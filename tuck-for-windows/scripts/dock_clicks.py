"""Uses the dock as a hand would, on an unused PC: python scripts/dock_clicks.py <tuck.exe> <folder for pictures> [seconds unused, 180]
Runs a copy beside the installed Tuck. A wallpaper of our own lies over everything, so no private window is in a picture.
Opened and closed: Character Map and a browser with a profile of its own. His own windows are only brought forward, put away
and put back. No key is ever sent, except Windows' own Start key by the launcher. Stops when somebody comes back."""
import ctypes as C, json, os, shutil, subprocess, sys, time, tkinter as tk
from ctypes import wintypes as W
from try_dock import *
import try_dock, keeper
from PIL import Image, ImageGrab, ImageTk
k, dwm = C.WinDLL('kernel32'), C.WinDLL('dwmapi')
k.OpenProcess.restype = C.c_void_p; k.CloseHandle.argtypes = [C.c_void_p]; k.TerminateProcess.argtypes = [C.c_void_p, C.c_uint]
k.QueryFullProcessImageNameW.argtypes = [C.c_void_p, W.DWORD, C.c_wchar_p, C.POINTER(W.DWORD)]
for f in ('IsIconic', 'IsWindow', 'GetWindowTextLengthW', 'SetForegroundWindow'): getattr(u, f).argtypes = [C.c_void_p]
u.GetWindowLongW.argtypes = [C.c_void_p, C.c_int]; u.ShowWindowAsync.argtypes = [C.c_void_p, C.c_int]; u.GetClassNameW.argtypes = [C.c_void_p, C.c_wchar_p, C.c_int]
u.GetWindow.restype = u.GetAncestor.restype = C.c_void_p; u.GetWindow.argtypes = u.GetAncestor.argtypes = [C.c_void_p, C.c_uint]
CHARMAP = r'C:\Windows\System32\charmap.exe'
out = []
def check(n, ok, why=''): out.append((n, bool(ok))); print(('PASS ' if ok else 'FAIL ') + n + ': ' + str(why), flush=True); return ok
def exe_of(h):
    p = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(p)); q = k.OpenProcess(0x1000, False, p.value)
    if not q: return ''
    b, n = C.create_unicode_buffer(1024), W.DWORD(1024); k.QueryFullProcessImageNameW(q, 0, b, C.byref(n)); k.CloseHandle(q); return os.path.basename(b.value).lower()
def cls(h): b = C.create_unicode_buffer(64); u.GetClassNameW(h, b, 64); return b.value
def windows(exe):
    r = []
    def each(h, _):
        c = C.c_int(); dwm.DwmGetWindowAttribute(C.c_void_p(h), 14, C.byref(c), 4)
        if u.IsWindowVisible(h) and not u.GetWindow(h, 4) and not u.GetWindowLongW(h, -20) & 0x08000080 and u.GetWindowTextLengthW(h) and not c.value and exe_of(h) == exe: r.append(h)
        return True
    u.EnumWindows(C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)(each), None); return r
def front(): return u.GetAncestor(u.GetForegroundWindow(), 3)

class Hand:
    """The mouse. `mine`: when this script last used it; anything later is somebody else's."""
    def __init__(s, root): s.root, s.mine = root, time.time()
    def look(s):
        if locked(): raise KeyboardInterrupt('the screen was locked')
        if idle() < time.time() - s.mine - .5 and idle() < 1: raise KeyboardInterrupt('somebody is back')
    def rest(s, t):
        e = time.time() + t
        while time.time() < e: s.root.update(); s.look(); time.sleep(.02)
    def wait(s, f, t=6):
        e = time.time() + t
        while time.time() < e:
            if f(): return True
            s.rest(.1)
        return False
    def to(s, x, y): s.look(); u.SetCursorPos(int(x), int(y)); u.mouse_event(1, 0, 0, 0, 0); s.mine = time.time()
    def press(s, code): s.look(); u.mouse_event(code, 0, 0, 0, 0); s.mine = time.time()
    def click(s, x, y, right=False): s.to(x, y); s.rest(.12); s.press(8 if right else 2); s.rest(.06); s.press(16 if right else 4); s.rest(.15)

START = ('startmenuexperiencehost.exe', 'searchhost.exe')
def close_start():
    """Windows' own key, only while Start itself is in front, so that no other program hears it."""
    if exe_of(u.GetForegroundWindow()) in START: u.keybd_event(0x5B, 0, 0, 0); u.keybd_event(0x5B, 0, 2, 0); time.sleep(.6)
def backdrop():
    w, h = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
    root = tk.Tk(); root.overrideredirect(True); root.geometry(f'{w}x{h}+0+0'); root.attributes('-toolwindow', True, '-topmost', True)
    paper = C.create_unicode_buffer(520); u.SystemParametersInfoW(0x73, 520, paper, 0)
    im = Image.open(paper.value).convert('RGB'); s = max(w / im.width, h / im.height); im = im.resize((round(im.width * s), round(im.height * s)))
    x, y = (im.width - w) // 2, (im.height - h) // 2; root.ph = ImageTk.PhotoImage(im.crop((x, y, x + w, y + h)))
    tk.Label(root, image=root.ph, bd=0).pack(); root.update()
    # a click on it must not bring it to the front: Windows would take it for a full-screen program
    u.GetParent.restype = C.c_void_p; u.GetParent.argtypes = [C.c_void_p]; u.SetWindowLongW.argtypes = [C.c_void_p, C.c_int, C.c_long]
    for x in {root.winfo_id(), u.GetParent(root.winfo_id()) or root.winfo_id()}: u.SetWindowLongW(x, -20, u.GetWindowLongW(x, -20) | 0x08000000)
    root.update(); return root, w, h

def unused(secs, limit=7200):
    end = time.time() + limit
    while locked() or idle() < secs:
        if time.time() > end: print('not run: the PC is', 'locked' if locked() else 'in use'); return False
        time.sleep(1)
    return True

def main(exe, pics, secs='180'):
    os.makedirs(pics, exist_ok=True)
    if not unused(float(secs)): return
    return run(exe, pics)
@keeper.kept(420)
def run(exe, pics):
    close_start()
    was = bar(); here = W.POINT(); u.GetCursorPos(C.byref(here)); first = front(); browser = None
    # a copy with one more pin
    os.makedirs(DATA, exist_ok=True); f = os.path.join(DATA, 'settings.json')
    if not os.path.exists(f) or 'pins' not in json.load(open(f, encoding='utf-8')).get('dock', {}) : start(exe); time.sleep(4); stop(); time.sleep(1)
    c = json.load(open(f, encoding='utf-8')); pins = [p for p in c['dock']['pins'] if p['exe'].lower() != CHARMAP.lower()] + [{'id': CHARMAP, 'name': 'Character Map', 'exe': CHARMAP}]
    c['dock']['pins'] = pins; json.dump(c, open(f, 'w', encoding='utf-8'))
    was_small = {}
    root, w, h = backdrop(); hand = Hand(root)
    def shot(name, box=None): root.update(); ImageGrab.grab(box or (w // 2 - 480, h - 330, w // 2 + 480, h)).save(os.path.join(pics, name + '.png'))
    def place(n):
        s = tell(); r = W.RECT(); u.GetWindowRect(dock(), C.byref(r)); q = s['scale']; b = s['bar']
        return r.left + (b[0] + (46 if n < 0 else 108 + 72 * n + 28)) * q, r.top + (b[1] + 39) * q
    def pin(name): return next(i for i, p in enumerate(tell()['pins']) if p[0] == name)
    def state(name): return next((p for p in tell()['pins'] if p[0] == name), None)
    def up(): u.SetWindowPos(C.c_void_p(dock()), C.c_void_p(-1), 0, 0, 0, 0, 0x13); hand.rest(.2)
    def away(): hand.to(w // 2, h // 3); hand.rest(.6)
    proc = None
    try:
        proc = start(exe); hand.wait(dock); hand.rest(2.5); tell(1); hand.rest(1.2); shot('rest')
        # ---- his own windows: forward, away, back
        for name, prog in (('Slack', 'slack.exe'), ('Google Chrome', 'chrome.exe'), ('T3 Code (Beta)', 't3 code (beta).exe')):
            ws = windows(prog)
            if not ws or not state(name): print('skipped', name, '- no window'); continue
            for x in ws: was_small[x] = bool(u.IsIconic(x))
            if front() in ws: u.SetForegroundWindow(C.c_void_p(root.winfo_id())); hand.rest(.3)
            n = pin(name)
            if front() in ws: hand.click(*place(n)); hand.rest(.6)     # it was in front: away first
            hand.click(*place(n)); a = hand.wait(lambda: front() in ws, 4); b_ = front()
            hand.click(*place(n)); b = hand.wait(lambda: all(u.IsIconic(x) for x in ws), 4)
            hand.click(*place(n)); d = hand.wait(lambda: front() in ws and not u.IsIconic(front()), 4)
            check('click ' + name, a and b and d, f'forward {a}, away {b}, back {d}'); away()
        # ---- one of ours: opens, hops, dot, panel, menu, close
        n = pin('Character Map'); hand.click(*place(n)); hand.rest(.15); shot('hop')
        check('opens', hand.wait(lambda: windows('charmap.exe'), 8) and hand.wait(lambda: state('Character Map')[1], 4), 'its window and its dot')
        away(); mine = windows('charmap.exe')[0]
        hand.click(*place(n)); a = hand.wait(lambda: front() == mine or u.IsIconic(mine)); hand.rest(.4)
        if u.IsIconic(mine): hand.click(*place(n)); hand.rest(.5)
        away(); hand.to(*place(n)); hand.rest(1.2); p = u.FindWindowW('TuckPreviews', None); shot('preview')
        if check('panel', p and u.IsWindowVisible(p), 'opens over the icon'):
            r = W.RECT(); u.GetWindowRect(p, C.byref(r))
            u.ShowWindowAsync(mine, 6); hand.rest(.6)
            hand.to((r.left + r.right) // 2, r.bottom - 60); hand.rest(.7); q = u.FindWindowW('TuckPreviews', None)
            check('panel stays', q, 'with the mouse in it')
            hand.click((r.left + r.right) // 2, r.bottom - 60); check('panel brings', hand.wait(lambda: front() == mine and not u.IsIconic(mine), 4) and hand.wait(lambda: not u.FindWindowW('TuckPreviews', None), 2), 'its window forward, and the panel is gone')
        away(); check('panel goes', hand.wait(lambda: not u.FindWindowW('TuckPreviews', None), 2))
        hand.click(*place(n), right=True); hand.rest(.4); shot('menu'); m = tell().get('menu'); check('menu', m and m >= 3, f'{m} rows')
        hand.click(w // 2, h // 3); check('menu closes', hand.wait(lambda: not tell().get('menu'), 2), 'by a click elsewhere')
        up()   # the click brought our wallpaper over the dock, as any window that is always on top
        # ---- the order
        x, y = place(n); hand.to(x, y); hand.rest(.1); hand.press(2); tx, _ = place(0)
        for i in range(1, 21): hand.to(x + (tx - 20 - x) * i / 20, y); hand.rest(.015)
        shot('drag'); hand.press(4); hand.rest(.8)
        check('drag', pin('Character Map') == 0 and hand.wait(lambda: json.load(open(f, encoding='utf-8'))['dock']['pins'][0]['name'] == 'Character Map', 3), 'first now, also in the settings'); away()
        # ---- close, unpin by the menu
        r = W.RECT(); u.GetWindowRect(dock(), C.byref(r))
        def row(word):   # the rows are told by the dock with their places
            s = tell(); q = s['scale']; return next(((r.left + a * q, r.top + b * q) for t, a, b in s.get('rows') or [] if t == word), None)
        hand.click(*place(0), right=True); hand.rest(.4); at = row('Close')
        if check('close row', at): hand.click(*at)
        check('closes', hand.wait(lambda: not windows('charmap.exe'), 5) and hand.wait(lambda: not state('Character Map')[1], 4), 'window and dot gone'); away()
        hand.click(*place(0), right=True); hand.rest(.4); at = row('Unpin')
        if check('unpin row', at): hand.click(*at)
        check('unpins', hand.wait(lambda: not state('Character Map'), 3)); hand.rest(.6); away(); shot('after')
        # ---- Start. The launcher presses Windows' key, so T3 must not be in front
        u.SetForegroundWindow(C.c_void_p(root.winfo_id())); up()
        if exe_of(front()) != 't3 code (beta).exe':
            start_open = lambda: exe_of(u.GetForegroundWindow()) in START
            hand.click(*place(-1)); a = hand.wait(start_open, 4); hand.rest(.5); close_start(); hand.mine = time.time(); check('launcher', a and hand.wait(lambda: not start_open(), 4), 'Start opens')   # it lies over the launcher then, so it is closed as anybody does
        else: print('skipped launcher: T3 is in front')
        away()
        # ---- a browser's full screen, as with F11: gone, also at the edge
        chrome = next((p for p in (r'C:\Program Files\Google\Chrome\Application\chrome.exe', r'C:\Program Files (x86)\Google\Chrome\Application\chrome.exe') if os.path.exists(p)), None)
        if chrome:
            prof = os.path.join(HOME, 'browser'); browser = subprocess.Popen([chrome, '--user-data-dir=' + prof, '--no-first-run', '--no-default-browser-check', '--start-fullscreen', '--window-position=0,0', 'about:blank'])
            root.withdraw(); hand.wait(lambda: tell()['full'], 15); hand.rest(.8); a = tell(); hand.to(w // 2, h - 1); hand.rest(.8); e = tell(); browser.terminate(); browser.wait(8); browser = None; root.deiconify(); root.attributes('-topmost', True); root.update(); up(); hand.wait(lambda: not tell()['full'], 6); hand.rest(1); b = tell()
            away(); check('full screen', a['full'] and a['stand'] == e['stand'] == 'Gone' and tell()['stand'] == 'Rest', f"{a['stand']}, at the edge {e['stand']}, after {tell()['stand']}")
    except KeyboardInterrupt as e: check('not disturbed', False, e)
    finally:
        try: u.mouse_event(4, 0, 0, 0, 0)
        except Exception: pass
        if browser: browser.terminate()
        for x in windows('charmap.exe'): u.PostMessageW(x, 0x10, 0, 0)
        stop(); until(lambda: bar() == was, 5)
        if bar() != was: bar(was); print('the test had to put the taskbar back itself')
        for x, small in was_small.items(): u.ShowWindowAsync(x, 6 if small else 9) if bool(u.IsIconic(x)) != small else None
        if first and u.IsWindow(first): u.SetForegroundWindow(first)
        u.SetCursorPos(here.x, here.y); root.destroy()
        print('taskbar hides itself now:', bar(), '-', sum(o[1] for o in out), 'of', len(out), 'passed', flush=True)
if __name__ == '__main__': main(*sys.argv[1:])
