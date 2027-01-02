"""Whatever a test takes away from his system comes back, also when the test is killed or hangs.
`with Kept(seconds):` or `@kept(seconds)` around everything that touches the real screen. BEFORE the first change it writes down how
things are (Explorer, both taskbars, hides-itself, the installed Tuck, what is in front) and starts a small program of its own, out of
the test's job. That one waits for the word "done", for the end of the test, or for the time to be over (then it ends the test, and with
it every window of the test's), and puts back what is not as it was. While it waits it also starts Explorer again when that is gone for
longer than 20 s. Without this program running no test begins.
`explorer_anew()` is the only way to end Explorer: only inside `Kept`, and only when he was away before the test began (locked, or no
input for 30 minutes). Its own test, which touches nothing of his: python scripts/keeper_try.py"""
import ctypes as C, functools, json, os, subprocess, sys, tempfile, time
from ctypes import wintypes as W
import tuck_back as B
u, k = B.u, B.k
AWAY = 1800
PATIENCE = 20
u.GetForegroundWindow.restype = C.c_void_p; u.IsWindow.argtypes = u.SetForegroundWindow.argtypes = [C.c_void_p]
k.GetProcessTimes.argtypes = [C.c_void_p] * 5; k.CloseHandle.argtypes = [C.c_void_p]; k.GetCurrentProcess.restype = C.c_void_p

class Real:
    """His system, as far as tests change it. `keeper_try.py` has another one that is only a file."""
    def explorer(s): return B.shell_runs()
    def start_explorer(s): B.start_shell()
    def end_explorer(s): subprocess.run(['taskkill', '/f', '/im', 'explorer.exe'], capture_output=True)
    def hides(s): return B.bar()
    def set_hides(s, on): B.bar(on)
    def bars(s): return [bool(u.IsWindowVisible(h)) for h in B.bars()]
    def show_bars(s): [u.ShowWindowAsync(h, 8) for h in B.bars() if not u.IsWindowVisible(h)]
    def tuck(s): return bool(u.FindWindowW('TuckIsland', None))
    def start_tuck(s): B.start()
    def note(s):
        """How the taskbar was before the installed Tuck's dock hid it."""
        try: return int(open(os.path.join(B.GUARD, 'taskbar.before')).read().split()[0]) & 1
        except (OSError, ValueError, IndexError): return None
    def front(s): return u.GetForegroundWindow()
    def close_copies(s):
        """The tests' own Tuck, the browser and the Character Map they opened, and keys they still hold."""
        h = u.FindWindowW('TuckIslandBeside', None)
        if h:
            p = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(p)); q = k.OpenProcess(0x100001, False, p.value); u.PostMessageW(h, 0x10, 0, 0)
            if q and k.WaitForSingleObject(q, 5000): k.TerminateProcess(q, 1)
        subprocess.run(['powershell', '-NoProfile', '-Command', "Get-CimInstance Win32_Process -Filter \"Name='chrome.exe'\" | ? {$_.CommandLine -match 'tuck-dock-try.{1,2}browser'} | % {Stop-Process -Id $_.ProcessId -Force -ErrorAction Ignore}"], capture_output=True, creationflags=0x08000000)
        for vk in (0x12, 0x5B, 0x11, 0x10):
            if u.GetAsyncKeyState(vk) & 0x8000 and idle() > 2: u.keybd_event(vk, 0, 2, 0)
    def close_charmap(s):
        h = u.FindWindowW('MyCharMap', None) or u.FindWindowW(None, 'Character Map')
        if h: u.PostMessageW(h, 0x10, 0, 0)
    def charmap(s): return bool(u.FindWindowW('MyCharMap', None) or u.FindWindowW(None, 'Character Map'))
    def give_front(s, h):
        # only when nobody has it: he may be working already
        if h and not u.GetForegroundWindow() and u.IsWindow(h): u.SetForegroundWindow(h)
def system():
    if os.environ.get('KEEPER_TRY'):
        import keeper_try; return keeper_try.Paper(os.environ['KEEPER_TRY'])
    return Real()

class LI(C.Structure): _fields_ = [('n', C.c_uint), ('t', C.c_uint)]
def idle(): l = LI(8, 0); u.GetLastInputInfo(C.byref(l)); return ((k.GetTickCount() - l.t) & 0xffffffff) / 1000
def locked():
    t, b, n = C.WinDLL('wtsapi32'), C.c_void_p(), W.DWORD()
    if not t.WTSQuerySessionInformationW(None, W.DWORD(-1 & 0xffffffff), 25, C.byref(b), C.byref(n)): return False
    flags = C.cast(b, C.POINTER(C.c_long))[4]; t.WTSFreeMemory(b); return flags == 0
def away(): return locked() or idle() >= AWAY
def born(h): v = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(h, *[C.byref(x) for x in v]); return v[0].dwHighDateTime << 32 | v[0].dwLowDateTime

def write(f, d):
    with open(f + '.new', 'w', encoding='utf-8') as o: json.dump(d, o)
    for i in range(40):
        try: return os.replace(f + '.new', f)
        except PermissionError: time.sleep(.05)
    raise RuntimeError('cannot write ' + f)
def read(f):
    try: return json.load(open(f, encoding='utf-8'))
    except (OSError, ValueError): return None

# ---- the small program that waits
def until(f, t, every=.25):
    e = time.time() + t
    while True:
        if f(): return True
        if time.time() > e: return False
        time.sleep(every)
def explorer_back(s, wait=10, tell=lambda x: None):
    """There, or started; and its taskbar is up."""
    if not s.explorer() and not until(s.explorer, wait): tell('Explorer was gone: started'); s.start_explorer()
    return until(lambda: s.explorer() and s.bars(), 40)
def put_back(s, was, tell):
    """Everything as `was` says. Whatever is still so is left alone. True: it is."""
    s.close_copies()
    if not was['charmap'] and s.charmap(): s.close_charmap()
    if was['explorer']: explorer_back(s, 5, tell)
    # the installed Tuck keeps its own dock and taskbar; when a test closed it, the taskbar is first as it was without it
    lives = s.tuck(); hides = was['hides'] if lives or was['note'] is None else was['note']
    def right():
        if s.hides() != hides: s.set_hides(hides)
        return s.hides() == hides
    if s.hides() != hides: tell('the taskbar hides itself: put back to %d' % hides)
    ok = until(right, 40)
    if all(was['bars']) and not all(s.bars()): tell('the taskbar was hidden: shown'); s.show_bars(); ok &= until(lambda: s.bars() and all(s.bars()), 10)
    if was['tuck'] and not lives: tell('the installed Tuck was closed: started'); s.start_tuck()
    s.give_front(was['front'])
    return ok and (s.explorer() or not was['explorer'])
def wait(f):
    s, j = system(), read(f); said = []; gone = None
    q = k.OpenProcess(0x101001, False, j['pid']); there = bool(q) and born(q) == j['born']
    j['ready'] = True; write(f + '.ready', {'pid': os.getpid()})
    how = 'the test was gone before'
    while there:
        time.sleep(.2); j = read(f) or j
        if j.get('done'): how = 'done'; break
        if k.WaitForSingleObject(q, 0) == 0: how = 'the test ended without a word'; break
        if time.time() > j['end']: k.TerminateProcess(q, 9); k.WaitForSingleObject(q, 5000); how = 'the time was over: the test was ended'; break
        if j['was']['explorer'] and not s.explorer():
            gone = gone or time.time()
            if time.time() - gone > j.get('patience', PATIENCE): said.append('Explorer was gone for too long: started'); s.start_explorer(); gone = time.time()
        else: gone = None
    ok = put_back(s, (read(f) or j)['was'], said.append)
    write(f + '.end', {'how': how, 'did': said, 'ok': ok}); return ok

# ---- the test's side
NOW = None
class Kept:
    """Inside another one it only sets the time that is left."""
    def __init__(s, seconds): s.seconds = seconds
    def __enter__(s):
        global NOW
        if NOW: s.outer = NOW.job['end']; NOW.tell(end=time.time() + s.seconds); return NOW
        y = system(); s.outer = None; s.f = os.path.join(tempfile.mkdtemp(prefix='tuck-keeper-'), 'job.json')
        if not y.explorer(): raise RuntimeError('Explorer is not running: no test now')
        s.away = away() if isinstance(y, Real) else y.away
        s.job = {'pid': os.getpid(), 'born': born(k.GetCurrentProcess()), 'end': time.time() + s.seconds, 'patience': float(os.environ.get('KEEPER_PATIENCE', PATIENCE)),
                 'was': {'explorer': True, 'hides': y.hides(), 'bars': y.bars(), 'tuck': y.tuck(), 'note': y.note(), 'front': y.front(), 'charmap': y.charmap()}}
        write(s.f, s.job)
        pw = os.path.join(os.path.dirname(sys.executable), 'pythonw.exe'); a = [pw if os.path.exists(pw) else sys.executable, os.path.abspath(__file__), '--wait', s.f]
        go = lambda more: subprocess.Popen(a, creationflags=0x8 | 0x200 | more, close_fds=True, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={n: v for n, v in os.environ.items() if not n.startswith('TUCK_')})
        try: go(0x01000000)     # out of the job of whoever started this, or it would end with it
        except OSError: go(0)
        if not until(lambda: read(s.f + '.ready'), 15, .05): raise RuntimeError('nobody would put things back: no test now')
        NOW = s; return s
    def tell(s, **more): s.job.update(more); write(s.f, s.job)
    def leave_tuck(s): s.job['was']['tuck'] = False; s.tell()
    def __exit__(s, *_):
        global NOW
        if s.outer is not None: NOW.tell(end=s.outer); return False
        s.tell(done=True); NOW = None; until(lambda: read(s.f + '.end'), 120); r = read(s.f + '.end') or {}
        if r.get('did') or not r.get('ok'): print('put back after the test:', r.get('did'), 'all as before:', r.get('ok'), flush=True)
        return False
def kept(seconds):
    def around(f):
        @functools.wraps(f)
        def g(*a, **b):
            with Kept(seconds): return f(*a, **b)
        return g
    return around
def explorer_anew(folders=(), look=lambda: None):
    """Ends Explorer and has it back. None: not done, because he may be at the PC, or folders are open."""
    if not NOW: raise RuntimeError('Explorer is ended only with somebody waiting to start it again')
    if folders: print('skipped Explorer: folders are open', flush=True); return None
    if not NOW.away: print('skipped Explorer: he may be at the PC (it takes the lock, or 30 minutes without input)', flush=True); return None
    look(); s = system(); s.end_explorer(); time.sleep(.5); return explorer_back(s)

if __name__ == '__main__' and sys.argv[1:2] == ['--wait']: sys.exit(0 if wait(sys.argv[2]) else 1)
