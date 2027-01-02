"""Plays the user against the running app (started with TUCK_TEST=<file>) and checks what really happened in Windows.
Usage: python scripts/live_test.py <state file> <folder for pictures> [names...]
Puts back everything it changes. Never touches Wi-Fi, airplane mode, sleep, sign-out or shut-down."""
import ctypes as C, json, os, subprocess, sys, time
from ctypes import wintypes as W
u = C.windll.user32
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
u.FindWindowW.restype = u.WindowFromPoint.restype = u.GetForegroundWindow.restype = u.GetAncestor.restype = C.c_void_p
u.PostMessageW.argtypes = [C.c_void_p, C.c_uint, C.c_size_t, C.c_ssize_t]
STATE, PICS = sys.argv[1], sys.argv[2]
only = sys.argv[3:]
os.makedirs(PICS, exist_ok=True)
H = u.FindWindowW('TuckIsland', None)
assert H, 'Tuck is not running'
PAGES = 'calendar apps home media notices control timers todo notes clipboard shelf weather claude'.split()
def post(k, l=0): u.PostMessageW(H, 0x8000 + 9, k, l)
def page(n, wait=.9): post(1, {'settings': 100, 'command': 101}.get(n, PAGES.index(n) if n in PAGES else 0)); time.sleep(wait)
def fold(): post(6); time.sleep(1.3)
def state():
    if os.path.exists(STATE): os.remove(STATE)
    post(7)
    for _ in range(60):
        time.sleep(.03)
        try: return json.load(open(STATE, encoding='utf-8'))
        except Exception: pass
    raise RuntimeError('no answer from the island')
def click(x, y, wait=.45): post(2, int(x) | int(y) << 16); time.sleep(wait)
def at(dx, dy, wait=.45):
    """A point inside the open page, from its top left corner."""
    s = state()['shape']; click(s[0] + 16 + dx, s[1] + 16 + dy, wait)
def typed(t):
    for c in t: post(4, ord(c))
    time.sleep(.3)
def until(f, secs=4):
    end = time.time() + secs
    while time.time() < end:
        s = state()
        if f(s): return True
        time.sleep(.12)
    return False
def rect():
    r = W.RECT(); u.GetWindowRect(C.c_void_p(H), C.byref(r)); return r
def photo(name):
    from PIL import ImageGrab
    s = state()['shape']; r = rect(); k = (r.right - r.left) / 760
    b = [int(r.left + (s[0] - 8) * k), int(r.top + max(0, s[1] - 8) * k), int(r.left + (s[0] + s[2] + 8) * k), int(r.top + (s[1] + s[3] + 8) * k)]
    ImageGrab.grab(b, all_screens=True).save(os.path.join(PICS, name + '.png'))
def toast(text):
    ps = ("[Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]|Out-Null;[Windows.Data.Xml.Dom.XmlDocument,Windows.Data.Xml.Dom,ContentType=WindowsRuntime]|Out-Null;"
          "$x=New-Object Windows.Data.Xml.Dom.XmlDocument;$x.LoadXml(\"<toast><visual><binding template='ToastGeneric'><text>" + text + "</text><text>Tuck test, ignore</text></binding></visual><audio silent='true'/></toast>\");"
          "$n=New-Object Windows.UI.Notifications.ToastNotification $x;$n.Tag='tucktest';$n.Group='tuck';[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe').Show($n)")
    subprocess.run(['powershell', '-NoProfile', '-Command', ps], capture_output=True)

class LI(C.Structure): _fields_ = [('n', C.c_uint), ('t', C.c_uint)]
def idle(): l = LI(8, 0); u.GetLastInputInfo(C.byref(l)); return ((C.windll.kernel32.GetTickCount() - l.t) & 0xffffffff) / 1000
def mouse_near():
    p = W.POINT(); u.GetCursorPos(C.byref(p)); r = rect(); return r.left - 20 < p.x < r.right + 20 and p.y < r.top + 480
def quiet(most=25):
    """Waits until nobody touches the PC and the mouse is away from the island."""
    end = time.time() + most
    while time.time() < end:
        if idle() > 2.5 and not mouse_near(): return True
        time.sleep(.2)
    return False
def untoast():
    ps = "[Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]|Out-Null;[Windows.UI.Notifications.ToastNotificationManager]::History.Remove('tucktest','tuck','{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe')"
    subprocess.run(['powershell', '-NoProfile', '-Command', ps], capture_output=True)
out = {}
def check(name, ok, evidence): out[name] = bool(ok); print(('PASS ' if ok else 'FAIL ') + name + ': ' + str(evidence), flush=True)

def t_open():
    fold(); a = state(); page('media'); b = state(); fold(); c = state()
    check('open', a['mode'] == 'Folded' and b['mode'].startswith('Open') and b['shape'][3] > 100 and c['mode'] == 'Folded', f"{a['shape'][2:]} -> {b['shape'][2:]} -> {c['shape'][2:]}")
def t_clicks():
    page('media'); s = state()['shape']; r = rect(); k = (r.right - r.left) / 760
    p = W.POINT(int(r.left + (s[0] - 12) * k), int(r.top + (s[1] + s[3] / 2) * k))
    w = u.WindowFromPoint(p); check('clicks', w != H, 'just outside the outline is another window'); fold()
def t_pages():
    for n in PAGES + ['settings', 'command']: page(n); photo('page-' + n)
    s = state(); check('pages', s['mode'].startswith('Open'), 'every page opened and was photographed'); fold()
def t_volume():
    v = state()['volume']; page('control'); at(120, 53)
    ok = until(lambda s: abs(s['volume'] - v) > .01); n = state()['volume']
    page('control', .3); w = 376; at(44 + v * w, 53); time.sleep(.3)
    check('levels', ok, f'volume {v:.2f} -> {n:.2f} -> {state()["volume"]:.2f}'); fold()
def t_notice():
    n = state()['test_notices']; fold(); toast('Hello from the test')
    popped = until(lambda s: s['pop'] == 'Notice', 6); photo('notice'); s = state()
    check('notice', popped and s['test_notices'] > n, f"popped out, {s['test_notices'] - n} listed")
    check('popups', s['popups'][0] > 0 and s['popups'][0] == s['popups'][1], f"Windows popup windows found {s['popups'][0]}, unseen {s['popups'][1]}")
    untoast(); check('notice-gone', until(lambda s: s['test_notices'] == n, 6), 'removed in Windows, removed on the island')
def t_timer():
    page('timers'); at(39, 73); time.sleep(.4); s = state()
    if not s['countdown']: check('timer', False, 'no countdown started; see page-timers'); return
    fold(); a = state(); time.sleep(1.2); b = state(); photo('timer-pill')
    check('timer', b['countdown'][0] < a['countdown'][0], f"{a['countdown'][0]} -> {b['countdown'][0]} ms"); page('timers'); photo('timer-page'); at(311, 169); fold()
def t_todo():
    n = state()['todo']; page('todo'); at(100, 16); k = state()['keyboard']; typed('Tuck test task\r'); s = state(); photo('todo')
    check('todo', s['todo'] == n + 1 and k, f"{n} -> {s['todo']} tasks, keyboard taken {k}")
    if s['todo'] == n + 1: page('todo', .4); at(389, 55); check('todo-remove', state()['todo'] == n, 'my test task is gone again')
    fold()
    check('focus', u.GetForegroundWindow() != H, 'keyboard handed back')
def t_command():
    page('command'); typed('timer 3'); time.sleep(.5); photo('command'); typed('\r'); time.sleep(.6); s = state()
    check('command', bool(s['countdown']), f"typed 'timer 3': countdown {s['countdown']}"); page('timers'); at(311, 169); fold()
def t_rest():
    fold(); time.sleep(1); a = state()['frames']; time.sleep(6); s = state()
    check('rest', s['frames'] - a <= 14, f"{s['frames'] - a} frames in 6 s, mood {s['mood']}")
def t_state(): print(json.dumps(state(), ensure_ascii=True))

todo = only or ['state', 'open', 'clicks', 'pages', 'notice', 'timer', 'todo', 'command', 'rest']
for n in todo:
    if n != 'state' and not quiet(): print(f'WAIT {n}: the PC is in use'); continue
    try: globals()['t_' + n]()
    except Exception as e: check(n, False, repr(e))
print(f"{sum(out.values())} of {len(out)} passed")
