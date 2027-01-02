"""The dock tried on a desktop of its own that nobody sees, also while the PC is locked: python scripts/dock_unseen.py <tuck.exe> <folder>
Messages stand for the mouse. Opened and closed: Character Map, on that desktop. There is no taskbar and no Explorer there, so
Start, the front window and the taskbar are not tried here."""
import ctypes as C, json, os, sys, time
from ctypes import wintypes as W
import measure_unseen as m
from PIL import Image
u, k, g = m.u, m.k, C.WinDLL('gdi32')
for f in (u.FindWindowExW, u.GetDC, g.CreateCompatibleDC, g.CreateCompatibleBitmap, g.SelectObject): f.restype = C.c_void_p
u.GetWindowRect.argtypes = [C.c_void_p, C.c_void_p]; u.IsIconic.argtypes = u.IsWindowVisible.argtypes = [C.c_void_p]; u.ShowWindow.argtypes = [C.c_void_p, C.c_int]
u.PrintWindow.argtypes = [C.c_void_p, C.c_void_p, C.c_uint]; g.CreateCompatibleDC.argtypes = [C.c_void_p]; g.CreateCompatibleBitmap.argtypes = [C.c_void_p, C.c_int, C.c_int]
g.SelectObject.argtypes = [C.c_void_p, C.c_void_p]; g.GetDIBits.argtypes = [C.c_void_p, C.c_void_p, C.c_uint, C.c_uint, C.c_void_p, C.c_void_p, C.c_uint]
PAGES = 13   # of `settings::Page`
CHARMAP = r'C:\Windows\System32\charmap.exe'
STATE = m.STATE; TELL = STATE[:-5] + '.dock.json'; SET = os.path.join(m.DATA, 'settings.json')
out = []
def check(n, ok, why=''): out.append(bool(ok)); print(('PASS ' if ok else 'FAIL ') + n + ': ' + str(why), flush=True); return ok
def until(f, t=6):
    e = time.time() + t
    while time.time() < e:
        r = f()
        if r: return r
        time.sleep(.05)
    return None
def find(c): return u.FindWindowW(c, None)
def dock(): return find('TuckDock')
def tell(alone=0):
    if os.path.exists(TELL): os.remove(TELL)
    u.PostMessageW(dock(), 0x8000 + 25, alone, 0)
    def read():
        try: return json.load(open(TELL, encoding='utf-8'))
        except Exception: return None
    return until(read, 3) or {}
def say(msg, x, y, to=None): u.PostMessageW(to or dock(), msg, 0, (int(x) & 0xffff) | (int(y) & 0xffff) << 16)
def at(name):
    s = tell(); n = next((i for i, p in enumerate(s['pins']) if p[0] == name), None)
    return None if n is None else ((s['bar'][0] + 108 + 72 * n + 28) * s['scale'], (s['bar'][1] + 39) * s['scale'])
def pin(name): return next((p for p in tell()['pins'] if p[0] == name), None)
def click(x, y): say(0x200, x, y); time.sleep(.05); say(0x201, x, y); time.sleep(.05); say(0x202, x, y); time.sleep(.2)
def menu(name, row):
    x, y = at(name); say(0x205, x, y); s = until(lambda: (lambda s: s if s.get('rows') else None)(tell()), 3)
    if not s: return False
    r = next((r for r in s['rows'] if r[0] == row), None)
    if r: click(r[1] * s['scale'], r[2] * s['scale'])
    return bool(r)
def charmap(): return find('MyCharMap') or find('CharMap') or next((h for h in tops() if title(h) == 'Character Map'), None)
def tops():
    r = []; u.EnumWindows(C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)(lambda h, _: r.append(h) or True), None); return r
def title(h): b = C.create_unicode_buffer(200); u.GetWindowTextW(C.c_void_p(h), b, 200); return b.value
def photo(h, name):
    r = W.RECT(); u.GetWindowRect(h, C.byref(r)); w, hh = r.right - r.left, r.bottom - r.top
    s = u.GetDC(None); d = g.CreateCompatibleDC(s); b = g.CreateCompatibleBitmap(s, w, hh); old = g.SelectObject(d, b); u.PrintWindow(h, d, 2); g.SelectObject(d, old)
    head = (C.c_uint32 * 10)(40, w, (-hh) & 0xffffffff, 1 | 32 << 16, 0, 0, 0, 0, 0, 0); px = C.create_string_buffer(w * hh * 4); g.GetDIBits(d, b, 0, hh, px, head, 0)
    Image.frombuffer('RGB', (w, hh), px, 'raw', 'BGRX', 0, 1).save(os.path.join(PICS, name + '.png'))

def wallpaper():
    """The picture Windows names, what is in it, and how it is laid: nothing may change them."""
    import hashlib, winreg
    b = C.create_unicode_buffer(1024); u.SystemParametersInfoW(0x73, 1024, b, 0)
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r'Control Panel\Desktop') as key: laid = [winreg.QueryValueEx(key, n)[0] for n in ('WallPaper', 'WallpaperStyle', 'TileWallpaper')]
    return b.value, hashlib.sha256(open(b.value, 'rb').read()).hexdigest() if os.path.isfile(b.value) else None, laid
def island(): return find('TuckIslandBeside')
def state():
    if os.path.exists(STATE): os.remove(STATE)
    u.PostMessageW(island(), 0x8009, 7, 0)
    def read():
        try: return json.load(open(STATE, encoding='utf-8'))
        except Exception: return None
    return until(read, 4) or {}
def top():
    """The notch and its pages, by the test messages of `ui::window`."""
    s = state(); check('notch rests', s.get('mode') == 'Folded' and s['shape'][1] == 0, s.get('shape')); photo(island(), 'notch')
    bad = []
    for n in list(range(PAGES)) + [102, 101, 103, 100]:   # search takes the keyboard, so it is not the last
        u.PostMessageW(island(), 0x8009, 1, n); time.sleep(.7); s = state()
        if not str(s.get('mode')).startswith('Open') or s['shape'][3] < 100: bad.append(n)
        if n in (2, 6, 102): photo(island(), f'page{n}')   # the clock, timers, quick actions: the others may show his things
    check('every page opens', not bad, bad or 'also quick actions, settings and search'); u.PostMessageW(island(), 0x8009, 6, 0); check('and folds', until(lambda: state().get('mode') == 'Folded', 4))
def widgets():
    r = []
    for h in tops():
        b = C.create_unicode_buffer(40); u.GetClassNameW(C.c_void_p(h), b, 40)
        if b.value == 'TuckWidget' and u.IsWindowVisible(h): r.append(h)
    return r

def start(exe):
    pi = m.launch(exe)
    until(dock, 15); return pi
def end(pi):
    h = find('TuckIslandBeside')
    if h: u.PostMessageW(h, 0x10, 0, 0)
    ok = k.WaitForSingleObject(pi.p, 8000) == 0
    if not ok: k.TerminateProcess(pi.p, 1)
    return ok

def main(exe):
    def pins(extra):
        c = json.load(open(SET, encoding='utf-8')) if os.path.exists(SET) else {}; d = c.setdefault('dock', {}); d['on'] = True; c['hide_popups'] = False
        if extra and d.get('pins'): d['pins'] = [p for p in d['pins'] if 'charmap' not in p['id'].lower() + p['exe'].lower()] + [{'id': CHARMAP, 'name': 'Character Map', 'exe': CHARMAP}]
        json.dump(c, open(SET, 'w', encoding='utf-8'))
    pins(False); pi = start(exe); time.sleep(5); end(pi); pins(True); pi = start(exe)
    try:
        time.sleep(4); s = tell(1); time.sleep(1); s = tell()
        check('stands', s.get('stand') == 'Rest' and s.get('settled'), s.get('stand')); check('icons', all(p[2] or p[0] == 'Zoho Mail' for p in s['pins']), [p[0] for p in s['pins']]); photo(dock(), 'dock')
        if NEW: top()
        ws = [] if not NEW else until(lambda: widgets() if len(widgets()) == 2 else None, 5) or []
        if NEW: check('widgets', len(ws) == 2, 'clock and now playing')
        [photo(h, f'widget{n}') for n, h in enumerate(ws)]
        f0 = tell()['frames']; time.sleep(4); check('still at rest', tell()['frames'] - f0 <= 1, 'no picture drawn')
        x, y = at('Character Map'); click(x, y); time.sleep(.1); photo(dock(), 'hop'); h = until(charmap, 10)
        check('opens', h, 'its window'); say(0x2A3, 0, 0)
        # without Explorer nobody tells of new windows: a turn of the switch-over message makes it look
        look = lambda: u.PostMessageW(find('TuckDockWatch'), 0x8000 + 21, 0, 0)
        check('dot', until(lambda: (look(), time.sleep(.3), pin('Character Map')[1])[2], 8)); time.sleep(1); photo(dock(), 'dot')
        u.PostMessageW(dock(), 0x200, 0x8000, int(x) | int(y) << 16); p = until(lambda: find('TuckPreviews'), 3)
        if check('panel', p, 'over the icon'):
            time.sleep(.5); photo(p, 'panel'); u.PostMessageW(dock(), 0x2A3, 0, 0); check('panel goes', until(lambda: not find('TuckPreviews'), 3))
        say(0x205, x, y); time.sleep(.4); s = tell(); photo(dock(), 'menu'); check('menu', s.get('rows') and [r[0] for r in s['rows']] == ['Open', 'Unpin', 'Close'], [r[0] for r in s.get('rows') or []])
        say(0x201, 5, 5); say(0x202, 5, 5); time.sleep(.2); check('menu closes', not tell().get('menu'))
        # carried to the first place
        x, y = at('Character Map'); tx = at(tell()['pins'][0][0])[0]; say(0x200, x, y); say(0x201, x, y)
        for i in range(1, 15): say(0x200, x + (tx - 10 - x) * i / 14, y); time.sleep(.02)
        photo(dock(), 'drag'); say(0x202, tx - 10, y); time.sleep(.6)
        check('drag', tell()['pins'][0][0] == 'Character Map' and until(lambda: json.load(open(SET, encoding='utf-8'))['dock']['pins'][0]['id'] == CHARMAP, 4), 'first, also in the settings')
        check('unpin', menu('Character Map', 'Unpin') and until(lambda: not any(p['id'] == CHARMAP for p in json.load(open(SET, encoding='utf-8'))['dock']['pins']), 3))
        look(); time.sleep(1.2); s = tell(); n = [p[0] for p in s['pins']]; photo(dock(), 'running'); check('runs unpinned', 'Character Map' in n and n.index('Character Map') >= 5, n)
        check('keep', menu('Character Map', 'Keep') and until(lambda: any(p['id'].lower().endswith('charmap.exe') or 'charmap' in p['exe'].lower() for p in json.load(open(SET, encoding='utf-8'))['dock']['pins']), 3))
        time.sleep(.6); name = next((p[0] for p in tell()['pins'] if p[0] == 'Character Map'), None)
        check('close', name and menu(name, 'Close') and until(lambda: not charmap(), 5), 'its window'); check('dot goes', until(lambda: (look(), time.sleep(.3), not pin('Character Map')[1])[2], 6))
        # on and off, thirty times
        mem = lambda: (lambda c: (m.ps.GetProcessMemoryInfo(pi.p, C.byref(c), C.sizeof(c)), c.private / 2**20)[1])(m.PMC(cb=C.sizeof(m.PMC)))
        a = mem(); x, y = at('Google Chrome')
        for i in range(30): say(0x200, x + i * 9, y); time.sleep(.12)
        say(0x2A3, 0, 0); time.sleep(3); b = mem(); check('memory', b < 30, f'{a:.1f} MB, after use {b:.1f} MB')
        check('quits', end(pi), 'by itself'); pi = None
        check('log', not os.path.exists(os.path.join(m.DATA, 'tuck.log')) or 'broke' not in open(os.path.join(m.DATA, 'tuck.log'), encoding='utf-8').read(), 'nothing broke')
    finally:
        if pi: end(pi)
        h = charmap()
        if h: u.PostMessageW(h, 0x10, 0, 0)
    print(sum(out), 'of', len(out), 'passed'); return all(out)

if __name__ == '__main__':
    # 0.3.0 has no notch and no widgets
    NEW = '--old' not in sys.argv
    PICS = sys.argv[2]; os.makedirs(PICS, exist_ok=True)
    paper = wallpaper()
    with m.Unseen(): ok = main(sys.argv[1])
    same = wallpaper() == paper; print('PASS' if same else 'FAIL', 'wallpaper: the same picture as before')
    sys.exit(0 if ok and same else 1)
