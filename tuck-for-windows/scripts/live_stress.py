"""Hours of real use against the running app: `python scripts/live_stress.py <hours> <folder>`.
Starts target/release/tuck.exe itself, on a COPY of the user's data, and reaches it only by messages: the mouse is never moved.
Never touches Wi-Fi, Bluetooth, airplane mode, VPN, dark mode, sign-out, sleep, shut-down or the clipboard. Puts back the volume.
What needs the keyboard waits until nobody has touched the PC for a while; everything waits while a microphone is in use.
Writes results.jsonl (every check), samples.csv (every 15 s) and summary.json."""
import ctypes as C, json, os, random, re, shutil, subprocess, sys, time, traceback, threading, winreg
from ctypes import wintypes as W
HOURS, OUT = float(sys.argv[1]), os.path.abspath(sys.argv[2])
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(ROOT, 'target', 'release', 'tuck.exe')
os.makedirs(OUT, exist_ok=True)
DATA, STATE = os.path.join(OUT, 'data'), os.path.join(OUT, 'state.json')
u, k = C.WinDLL('user32'), C.WinDLL('kernel32'); ps = C.WinDLL('psapi')
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
for f in (u.FindWindowW, u.GetForegroundWindow, k.OpenProcess): f.restype = C.c_void_p
u.PostMessageW.argtypes = [C.c_void_p, C.c_uint, C.c_size_t, C.c_ssize_t]
u.GetWindowRect.argtypes = [C.c_void_p, C.c_void_p]; u.GetWindowThreadProcessId.argtypes = [C.c_void_p, C.c_void_p]; u.IsWindow.argtypes = [C.c_void_p]
k.CloseHandle.argtypes = [C.c_void_p]
k.TerminateProcess.argtypes = [C.c_void_p, C.c_uint]; k.GetProcessHandleCount.argtypes = [C.c_void_p, C.c_void_p]; u.GetGuiResources.argtypes = [C.c_void_p, C.c_uint]
k.GetProcessTimes.argtypes = [C.c_void_p] * 5; ps.GetProcessMemoryInfo.argtypes = [C.c_void_p, C.c_void_p, C.c_uint]
MASK = (1 << 64) - 1
def id_(name, n=0):
    h = 0xcbf29ce484222325 ^ (n * 0x9E3779B97F4A7C15 & MASK)
    for b in name.encode(): h = (h ^ b) * 0x100000001b3 & MASK
    return '%x' % h

# ---- the app
ENV = {**os.environ, 'TUCK_TEST': STATE, 'TUCK_DATA': DATA, 'TUCK_GUARD_DIR': os.path.join(OUT, 'guard')}
def hwnd(): return u.FindWindowW('TuckIsland', None)
def pid():
    p = W.DWORD(); h = hwnd()
    if not h: return 0
    u.GetWindowThreadProcessId(h, C.byref(p)); return p.value
def start():
    subprocess.Popen([EXE], env=ENV, creationflags=0x8 | 0x200, close_fds=True)
    end = time.time() + 15
    while time.time() < end:
        if hwnd() and state(quiet=True): return True
        time.sleep(.2)
    return False
def post(a, l=0, m=0x8009): u.PostMessageW(hwnd(), m, a, l)
slow = []
def state(quiet=False):
    t0 = time.time(); s = state_(quiet)
    if s:
        took = (time.time() - t0) * 1000; away, where, part = s['away_ms']
        if away > 120 or took > 700: slow.append(away); log.write(json.dumps({'at': time.strftime('%H:%M:%S'), 'slow': {'answer_ms': round(took), 'away_ms': away, 'longest': f'{where} {part} ms', 'pc_paused_ms': PAUSE[0], 'doing': doing[0]}}) + '\n'); log.flush()
        if away > AWAY[0]: AWAY[:] = [away, where, part, PAUSE[0]]
        PAUSE[0] = 0
    return s
AWAY = [0, '', 0, 0]; PAUSE = [0]
def pauses():
    # a thread that only sleeps: when it wakes far too late, the whole PC stood still and not Tuck
    while True:
        t = time.perf_counter(); time.sleep(.02); PAUSE[0] = max(PAUSE[0], round((time.perf_counter() - t) * 1000))
threading.Thread(target=pauses, daemon=True).start()
def state_(quiet=False):
    for _ in range(4):
        try: os.remove(STATE)
        except OSError: pass
        post(7)
        for _ in range(60):
            time.sleep(.02)
            try: return json.load(open(STATE, encoding='utf-8'))
            except Exception: pass
    if quiet: return None
    raise RuntimeError('the island does not answer')
PAGES = 'calendar apps home media notices control timers todo notes clipboard shelf weather claude'.split()
def page(n, wait=.55): post(1, {'settings': 100, 'command': 101}.get(n, PAGES.index(n) if n in PAGES else 0)); time.sleep(wait)
def fold(wait=.9): post(5, 27); post(6); time.sleep(wait)
def xy(x, y): return (int(x) & 0xffff) | (int(y) & 0xffff) << 16
def spot(name, n=0, s=None):
    want = id_(name, n)
    for i, r in (s or state())['spots']:
        if i == want: return r
def press(name, n=0, wait=.4, part=.5):
    r = spot(name, n)
    if not r: return False
    p = xy(r[0] + r[2] * part, r[1] + r[3] / 2)
    post(9, p); time.sleep(.03); post(2, p); time.sleep(wait); return True
def typed(t):
    for c in t: post(4, ord(c))
    time.sleep(.25)
def until(f, secs=5):
    end = time.time() + secs
    while time.time() < end:
        s = state()
        if f(s): return True
        time.sleep(.1)
    return False

# ---- is it all right to act now?
class LI(C.Structure): _fields_ = [('n', C.c_uint), ('t', C.c_uint)]
def idle(): l = LI(8, 0); u.GetLastInputInfo(C.byref(l)); return ((k.GetTickCount() - l.t) & 0xffffffff) / 1000
def in_call():
    base = r'Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone'
    def live(key):
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as h:
                n = winreg.QueryInfoKey(h)[0]
                try:
                    if winreg.QueryValueEx(h, 'LastUsedTimeStop')[0] == 0 and winreg.QueryValueEx(h, 'LastUsedTimeStart')[0] > 0 and time.time() - (winreg.QueryValueEx(h, 'LastUsedTimeStart')[0] / 1e7 - 11644473600) < 6 * 3600: return True
                except OSError: pass
                return any(live(key + '\\' + winreg.EnumKey(h, i)) for i in range(n))
        except OSError: return False
    return live(base)
def near():
    p, r = W.POINT(), W.RECT(); u.GetCursorPos(C.byref(p)); u.GetWindowRect(hwnd(), C.byref(r))
    return r.left + 150 < p.x < r.right - 150 and r.top - 5 <= p.y < r.top + 460
def wait_for(need, most):
    """need 0: no call, mouse elsewhere. need 1: and nobody typing or clicking for 20 s (this takes the keyboard)."""
    end = time.time() + most
    while time.time() < end:
        if not near() and not in_call() and (need == 0 or idle() > 20): return True
        time.sleep(1)
    return False

# ---- measuring
class PMC(C.Structure): _fields_ = [('cb', W.DWORD), ('pf', W.DWORD)] + [(n, C.c_size_t) for n in ('pw', 'ws', 'a', 'b', 'c', 'd', 'pagefile', 'peak', 'private')]
def measure(h):
    m = PMC(); m.cb = C.sizeof(m); ps.GetProcessMemoryInfo(h, C.byref(m), m.cb)
    n = W.DWORD(); k.GetProcessHandleCount(h, C.byref(n))
    t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(h, *[C.byref(x) for x in t])
    f = lambda x: (x.dwHighDateTime << 32 | x.dwLowDateTime) / 1e7
    return m.private / 1048576, m.ws / 1048576, n.value, u.GetGuiResources(h, 0), u.GetGuiResources(h, 1), f(t[2]) + f(t[3])
samples, lives = [], [0]; stop = threading.Event(); doing = ['']
def sampler():
    last = (0, 0, 0)
    with open(os.path.join(OUT, 'samples.csv'), 'w') as f:
        f.write('time,life,private_mb,ws_mb,handles,gdi,user,cpu_of_one_core_pct,doing\n')
        while not stop.wait(15):
            p = pid()
            if not p: continue
            h = k.OpenProcess(0x1000 | 0x10 | 0x400, False, p)
            if not h: continue
            m = measure(h); k.CloseHandle(h); now = time.time()
            cpu = (m[5] - last[1]) / (now - last[2]) * 100 if last[0] == p else 0
            last = (p, m[5], now); samples.append((now, lives[0], *m[:5], cpu))
            f.write(f"{time.strftime('%H:%M:%S')},{lives[0]},{m[0]:.1f},{m[1]:.1f},{m[2]},{m[3]},{m[4]},{cpu:.2f},{doing[0]}\n"); f.flush()

tally = {}; log = open(os.path.join(OUT, 'results.jsonl'), 'a', encoding='utf-8')
def check(name, ok, seen=''):
    t = tally.setdefault(name, [0, 0]); t[0 if ok else 1] += 1
    log.write(json.dumps({'at': time.strftime('%H:%M:%S'), 'check': name, 'ok': bool(ok), 'seen': str(seen)[:400]}) + '\n'); log.flush()
    if not ok: print(f"{time.strftime('%H:%M:%S')} FAIL {name}: {str(seen)[:300]}", flush=True)

# ---- what is done, again and again
AUMID = "'{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe'"
WINRT = "[Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]|Out-Null;[Windows.Data.Xml.Dom.XmlDocument,Windows.Data.Xml.Dom,ContentType=WindowsRuntime]|Out-Null;"
def shell(c): return subprocess.run(['powershell', '-NoProfile', '-Command', c], capture_output=True, creationflags=0x08000000, timeout=40)
def toasts(n, text='Stress'):
    shell(WINRT + f"1..{n}|%{{$x=New-Object Windows.Data.Xml.Dom.XmlDocument;$x.LoadXml(\"<toast><visual><binding template='ToastGeneric'><text>{text} $_</text><text>Tuck test, ignore</text></binding></visual><audio silent='true'/></toast>\");$t=New-Object Windows.UI.Notifications.ToastNotification $x;$t.Tag=\"tt$_\";$t.Group='tuck';[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier({AUMID}).Show($t)}}")
def untoast(): shell(WINRT + f"[Windows.UI.Notifications.ToastNotificationManager]::History.RemoveGroup('tuck',{AUMID})")

def pages():
    for n in PAGES + ['settings', 'command'] if idle() > 20 else PAGES + ['settings']:
        page(n, .35); s = state(); check('page ' + n, s['mode'].lower().startswith('open(') and (n in s['mode'].lower()) and s['shape'][3] > 150 and len(s['spots']) > 0, s['mode'])
    fold(); s = state(); check('folds', s['mode'] == 'Folded' or s['pop'], s['mode'])
def wheel():
    page('home', .3)
    for i in range(60): post(3, 0xffffffff if i % 7 else 1); time.sleep(random.choice([0, .005, .05]))
    time.sleep(.6); s = state(); check('60 wheel turns', s['mode'].startswith('Open'), s['mode']); fold()
def flicker():
    for i in range(80): post(1, random.randrange(13)); time.sleep(random.choice([0, .01, .03])); post(6); post(5, 27)
    time.sleep(1.2); s = state(); check('opened and folded 80 times at once', s['mode'] == 'Folded' or s['pop'], s['mode'])
def settles():
    # a real notice or a volume key may come in between: twice in a row is no accident
    for _ in range(3):
        fold(1.5); a = state(); time.sleep(5); b = state(); n = b['frames'] - a['frames']
        if n <= 165: break
    check('rests', n <= 165, f"{n} pictures in 5 s, {b['mood']}")
def notice():
    fold(); n = state()['test_notices']; toasts(1); seen = until(lambda s: s['pop'] == 'Notice', 7); s = state()
    check('a notice pops out', seen, s['pop']); check("Windows' own popup unseen", s['popups'][0] > 0 and s['popups'][0] == s['popups'][1], s['popups'])
    check('it is listed', until(lambda s: s['test_notices'] > n), state()['test_notices'])
    untoast(); check('gone in Windows, gone here', until(lambda s: s['test_notices'] == 0, 18), state()['test_notices'])
def burst():
    fold(); toasts(20, 'Burst'); check('20 notices at once are all listed', until(lambda s: s['test_notices'] >= 20, 12), state()['test_notices'])
    page('notices'); [post(3, 0xffffffff) or time.sleep(.02) for _ in range(5)]; fold(.3); untoast(); check('20 gone again', until(lambda s: s['test_notices'] == 0, 20), state()['test_notices'])
def timer():
    page('timers'); s = state()
    if s['countdown']: press('countdown', 2)
    ok = press('quick', 0); c = state()['countdown']; check('timer starts', ok and c, c)
    fold(); a = state()['countdown']; t = time.time(); time.sleep(1.1); b = state()['countdown']; t = (time.time() - t) * 1000; check('timer runs with the clock', a and b and abs(a[0] - b[0] - t) < 700 + (t > 1800) * 1500, (a, b, round(t)))
    page('timers'); press('countdown', 0); check('timer pauses', state()['countdown'][1], state()['countdown']); press('countdown', 0); check('timer goes on', not state()['countdown'][1])
    n = state()['countdown'][0]; press('countdown', 1); m = state()['countdown'][0]; check('five minutes more', 290_000 < m - n < 301_000, m - n)
    press('countdown', 2); check('timer stops', not state()['countdown'], state()['countdown']); fold()
def todo():
    page('todo'); n = state()['todo']; ok = press('new', part=.3)
    texts = ['Stress task', 'مهمة تجربة', 'emoji 🙂 end', 'x' * 180]
    for t in texts: typed(t); post(5, 13); post(4, 13); time.sleep(.25)
    s = state(); check('tasks added', ok and s['todo'] == n + len(texts), f"{n} -> {s['todo']}")
    d = json.load(open(os.path.join(DATA, 'todo.json'), encoding='utf-8')) if until(lambda s: os.path.exists(os.path.join(DATA, 'todo.json')), 3) else None
    time.sleep(1.2); raw = open(os.path.join(DATA, 'todo.json'), encoding='utf-8').read(); check('tasks on disk, letters whole', all(t in raw for t in texts), len(raw))
    post(5, 27); fold()
def notes():
    page('notes'); n = state()['notes']; ok = press('new', part=.3); typed('ملاحظة 123 note'); post(5, 13); post(4, 13); time.sleep(.4); s = state(); check('note added', ok and s['notes'] == n + 1, f"{n} -> {s['notes']}"); post(5, 27); fold()
def bar():
    page('command'); typed('timer 3'); time.sleep(.4); post(5, 13); post(4, 13); time.sleep(.6); s = state(); check("command bar: 'timer 3'", s['countdown'], s['countdown'])
    fold(); check('keyboard given back', u.GetForegroundWindow() != hwnd())
    page('timers'); press('countdown', 2); check('and stopped', not state()['countdown']); fold()
def volume():
    v = state()['volume']; page('control')
    r = spot('volume')
    if not r: check('volume slider', False, 'not there'); return
    t = min(max(v + (.06 if v < .5 else -.06), .02), .98); post(2, xy(r[0] + r[2] * t, r[1] + r[3] / 2)); moved = until(lambda s: abs(s['volume'] - v) > .02, 3); n = state()['volume']
    for _ in range(3):
        if abs(state()['volume'] - v) < .012: break
        post(2, xy(r[0] + r[2] * v, r[1] + r[3] / 2)); time.sleep(.4)
    check('volume moves and goes back', moved and abs(state()['volume'] - v) < .015, f"{v:.2f} {n:.2f} {state()['volume']:.2f}"); fold()
def scroll_settings():
    page('settings')
    for _ in range(40): post(3, 0xffffffff); time.sleep(.01)
    time.sleep(.3); a = state(); check('settings scroll to the end', spot('quit', 0, a) is not None, len(a['spots']))
    for _ in range(60): post(3, 1)
    time.sleep(.3); fold()
def dots():
    page('settings')
    for _ in range(30):
        base = int(id_('dots'), 16); s = state(); hit = [r for i, r in s['spots'] if int(i, 16) in (base + 1, base + 2)]
        if hit: break
        post(3, 0xffffffff); time.sleep(.08)
    base = int(id_('dots'), 16)
    for which in (2, 1):
        hit = [r for i, r in state()['spots'] if int(i, 16) == (base + which & MASK)]
        if not hit: check('page dots choice', False, 'not found'); break
        r = hit[0]; post(2, xy(r[0] + r[2] / 2, r[1] + r[3] / 2)); time.sleep(.4)
    else: check('page dots choice', True)
    fold()
def windows_news():
    h = hwnd(); bar_ = u.RegisterWindowMessageW('TaskbarCreated')
    for m, a in ((0x7E, 32), (0x1A, 0), (bar_, 0), (0x7E, 32), (0x1A, 0)): post(a, 0, m); time.sleep(.05)
    time.sleep(1); s = state(); check('screen, settings and taskbar news', s['mode'] == 'Folded' or s['pop'], s['mode']); check('still in its place', near_middle(), rect_())
def rect_(): r = W.RECT(); u.GetWindowRect(hwnd(), C.byref(r)); return r.left, r.top, r.right, r.bottom
def near_middle(): r = rect_(); return r == HOME[0]
def mouse_flood():
    p = pid(); h = k.OpenProcess(0x1400, False, p); a = measure(h)[5]; t = time.time(); n = 0
    while time.time() - t < 6: post(0, xy(700, 590), 0x200); n += 1; time.sleep(.001)
    c = (measure(h)[5] - a) / (time.time() - t) * 100; k.CloseHandle(h); check('a flood of mouse news stays cheap', c < 12, f'{n / 6:.0f} a second cost {c:.1f}% of a core')
def download():
    d = os.path.join(os.path.expanduser('~'), 'Downloads'); a = os.path.join(d, 'tuck-stress-test.bin.crdownload'); b = a[:-11]
    try:
        with open(a, 'wb') as f:
            for _ in range(8): f.write(b'0' * 400_000); f.flush(); time.sleep(.5)
            seen = until(lambda s: s['downloads'] > 0, 4)
        os.replace(a, b); done = until(lambda s: s['pop'] == 'Downloaded', 8); check('a download shows and ends', seen and done, (seen, done))
    finally:
        for x in (a, b):
            if os.path.exists(x): os.remove(x)
def breakdown():
    lf = os.path.join(DATA, 'tuck.log'); size = lambda: open(lf, encoding='utf-8').read().count('broke at') if os.path.exists(lf) else 0
    for part, name in ((1, 'music'), (2, 'sound'), (3, 'controls'), (4, 'notifications')):
        n = size(); post(10, part); check(f'{name} broke, and it is in the log', until(lambda s: size() > n, 4), size())
    time.sleep(3); v = state(); check('sound is back', v['outputs'] > 0 and v['volume'] >= 0, v['outputs']); check('controls are back', v['control']['language'] != '', v['control']['language'])
    notice(); time.sleep(61)   # the next break waits longer: let them count as well again
def guard_dies():
    subprocess.run(['powershell', '-NoProfile', '-Command', f"Get-Process tuck-guard -ErrorAction SilentlyContinue | Where-Object Path -like '{OUT}*' | Stop-Process -Force"], creationflags=0x08000000)
    time.sleep(3); s = state(); check('the guard is replaced', guards() == 1 and s['popups'][0] == s['popups'][1], (guards(), s['popups']))
def guards():
    r = shell(f"@(Get-Process tuck-guard -ErrorAction SilentlyContinue | Where-Object Path -like '{OUT}*').Count"); return int(r.stdout.strip() or 0)
def killed():
    p = pid(); h = k.OpenProcess(1 | 0x100000, False, p); k.TerminateProcess(h, 1); k.CloseHandle(h); time.sleep(3)
    check('after a kill it stays down', not hwnd()); check('and the guard has gone', guards() == 0, guards())
    lives[0] += 1; check('starts again', start()); time.sleep(3); HOME[0] = HOME[0] or rect_()
def crashed():
    p = pid(); time.sleep(65); a = state(); post(10, 0); end = time.time() + 20; new = 0
    while time.time() < end and new in (0, p): time.sleep(.5); new = pid()
    lives[0] += 1; ok = new not in (0, p); check('after a crash it comes back by itself', ok, (p, new))
    if not ok: start()
    time.sleep(4); b = state(); check('with everything it had', (a['todo'], a['notes']) == (b['todo'], b['notes']), (a['todo'], b['todo'], a['notes'], b['notes']))
def film():
    # a borderless window over the whole main screen, as a player or a game makes it
    c = "import tkinter as t;r=t.Tk();r.geometry('+50+50');r.configure(bg='#101010');r.attributes('-fullscreen',True);r.lift();r.focus_force();r.after(5000,r.destroy);r.mainloop()"
    fold(); x = subprocess.Popen([sys.executable, '-c', c], creationflags=0x08000000)
    gone = until(lambda s: s['hidden'], 4); x.wait(15); back = until(lambda s: not s['hidden'], 3); check('hides over a film, comes back after', gone and back, (gone, back))
def private_log():
    f = os.path.join(DATA, 'tuck.log'); t = open(f, encoding='utf-8').read() if os.path.exists(f) else ''
    check('nothing private in the log', not any(w in t for w in ('Stress', 'ignore', 'مهمة', 'ملاحظة', 'Burst')), len(t))

HOME = [None]
#      what, every so many rounds, needs the keyboard
DO = [(pages, 1, 0), (wheel, 1, 0), (flicker, 1, 0), (settles, 1, 0), (notice, 2, 0), (timer, 1, 0), (scroll_settings, 2, 0), (dots, 3, 0), (windows_news, 2, 0), (mouse_flood, 4, 0), (volume, 4, 1), (todo, 3, 1), (notes, 3, 1), (bar, 3, 1),
      (burst, 6, 0), (download, 10, 0), (guard_dies, 8, 0), (film, 4, 1), (breakdown, 9, 0), (private_log, 5, 0)]
def main():
    f = os.path.join(DATA, 'settings.json')
    if hwnd(): print('Tuck is running already: close it first'); return 2
    if not os.path.exists(DATA): shutil.copytree(os.path.join(os.environ['APPDATA'], 'Tuck'), DATA, ignore=shutil.ignore_patterns('claude-bridge.json', 'update'))
    f = os.path.join(DATA, 'settings.json'); s = json.load(open(f, encoding='utf-8')); s['claude_code'] = False; s['clipboard_history'] = False; json.dump(s, open(f, 'w', encoding='utf-8'), ensure_ascii=False)
    check('starts', start()); time.sleep(3); HOME[0] = rect_()
    threading.Thread(target=sampler, daemon=True).start()
    began = time.time(); end = began + HOURS * 3600; rounds = 0; said = 0; skipped = 0
    # near the end of each third it is killed or crashes: the long stretches between show slow growth
    ends = [(began + HOURS * 3600 * .02, crashed), (began + HOURS * 3600 * .04, killed), (end - 240, crashed)]
    while time.time() < end:
        rounds += 1
        for do, every, keys in DO:
            if rounds % every or time.time() > end: continue
            if not wait_for(keys, 90 if keys else 240): skipped += 1; continue
            doing[0] = do.__name__
            try: do()
            except Exception as e:
                check(do.__name__ + ' ran through', False, repr(e) + ' ' + traceback.format_exc()[-250:])
                if not hwnd(): lives[0] += 1; check('found it dead', False); start()
        while ends and time.time() > ends[0][0]:
            do = ends.pop(0)[1]; doing[0] = do.__name__
            try: do()
            except Exception as e: check(do.__name__ + ' ran through', False, repr(e))
        # Windows itself, or a full processor, may hold any program: what counts against Tuck is its own work
        outside = AWAY[1].startswith('waiting messages') and int((re.search(r': (\d+) ms\)', AWAY[1]) or [0, 0])[1]) < 100 or AWAY[3] > AWAY[0] * .6
        if AWAY[0] >= 500 and outside: tally.setdefault('(held up from outside for half a second)', [0, 0])[0] += 1
        else: check('never away for half a second', AWAY[0] < 500, f'{AWAY[0]} ms, longest step: {AWAY[1]} {AWAY[2]} ms; the PC itself paused {AWAY[3]} ms')
        AWAY[:] = [0, '', 0, 0]
        doing[0] = 'at rest'; fold(.2); time.sleep(random.choice([5, 20, 45]))
        if time.time() - said > 600:
            said = time.time(); x = samples[-1] if samples else [0] * 8; print(f"{time.strftime('%H:%M:%S')} round {rounds}: {sum(t[0] for t in tally.values())} passed, {sum(t[1] for t in tally.values())} failed, {skipped} waited in vain; {x[2]:.1f} MB, {x[4]} handles", flush=True)
    stop.set(); fold(); untoast()
    for part in (1, 2, 3, 4): post(10, part)
    time.sleep(.3); post(0, 0, 0x10); time.sleep(3); check('closes at once, also while its parts are resting', not hwnd()); check('guard gone', guards() == 0)
    # with Windows' own popups left alone there is a guard too
    s = json.load(open(f, encoding='utf-8')); s['hide_popups'] = False; json.dump(s, open(f, 'w', encoding='utf-8'), ensure_ascii=False)
    if start(): check('popups left alone when asked', state()['popups'][1] == 0, state()['popups']); crashed(); post(0, 0, 0x10); time.sleep(3)
    json.dump({'hours': HOURS, 'rounds': rounds, 'skipped': skipped, 'checks': tally}, open(os.path.join(OUT, 'summary.json'), 'w'), indent=1)
    print(f"DONE {rounds} rounds, {sum(t[0] for t in tally.values())} passed, {sum(t[1] for t in tally.values())} failed", flush=True)
sys.exit(main())
