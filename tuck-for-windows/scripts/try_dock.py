"""The dock in a copy of Tuck beside the installed one, with its own data and guard: nothing is installed.
python scripts/try_dock.py start <tuck.exe>   shows it until `stop` (the copy's island is parked at the left edge)
python scripts/try_dock.py stop               ends it and puts the taskbar back
python scripts/try_dock.py test <tuck.exe> [picture.png]   the short live test on an unused PC; stops when a hand comes back"""
import ctypes as C, json, os, subprocess, sys, tempfile, time
from ctypes import wintypes as W
u, s32 = C.WinDLL('user32'), C.WinDLL('shell32')
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
u.FindWindowW.restype = u.GetForegroundWindow.restype = u.CreateWindowExW.restype = C.c_void_p
u.PostMessageW.argtypes = [C.c_void_p, C.c_uint, C.c_size_t, C.c_ssize_t]
u.GetWindowThreadProcessId.argtypes = [C.c_void_p, C.c_void_p]; u.GetWindowRect.argtypes = [C.c_void_p, C.c_void_p]; u.IsWindowVisible.argtypes = [C.c_void_p]
HOME = os.path.join(tempfile.gettempdir(), 'tuck-dock-try')
DATA, STATE, NOTE = os.path.join(HOME, 'data'), os.path.join(HOME, 'state.json'), os.path.join(HOME, 'guard', 'taskbar.before')
ENV = {**os.environ, 'TUCK_BESIDE': 'live', 'TUCK_TEST': STATE, 'TUCK_DATA': DATA, 'TUCK_GUARD_DIR': os.path.join(HOME, 'guard')}

class ABD(C.Structure): _fields_ = [('cb', W.DWORD), ('h', W.HWND), ('m', W.UINT), ('e', W.UINT), ('r', W.RECT), ('l', W.LPARAM)]
s32.SHAppBarMessage.argtypes = [W.DWORD, C.c_void_p]; s32.SHAppBarMessage.restype = C.c_size_t
def bar(set_to=None):
    d = ABD(); d.cb = C.sizeof(ABD)
    if set_to is not None: d.l = set_to; s32.SHAppBarMessage(10, C.byref(d))
    return s32.SHAppBarMessage(4, C.byref(d)) & 1
class LI(C.Structure): _fields_ = [('n', C.c_uint), ('t', C.c_uint)]
def idle(): l = LI(8, 0); u.GetLastInputInfo(C.byref(l)); return ((C.windll.kernel32.GetTickCount() - l.t) & 0xffffffff) / 1000
def island(): return u.FindWindowW('TuckIslandBeside', None)
def dock(): return u.FindWindowW('TuckDock', None)
def locked():
    """The PC is locked: nothing can be tried, and nobody tries to. Asked of the session; the lock screen's picture lies on the
    ordinary desktop, so looking at the desktop says nothing."""
    t, b, n = C.WinDLL('wtsapi32'), C.c_void_p(), W.DWORD()
    if not t.WTSQuerySessionInformationW(None, W.DWORD(-1 & 0xffffffff), 25, C.byref(b), C.byref(n)): return True
    # WTSINFOEXW: level, then (at 8, aligned) session, state, flags: 0 locked, 1 not
    flags = C.cast(b, C.POINTER(C.c_long))[4]; t.WTSFreeMemory(b); return flags != 1
def until(f, secs):
    end = time.time() + secs
    while time.time() < end:
        r = f()
        if r: return r
        time.sleep(.1)
    return False
def tell(alone=0):
    f = STATE[:-5] + '.dock.json'
    if os.path.exists(f): os.remove(f)
    u.PostMessageW(dock(), 0x8000 + 25, alone, 0)
    def read():
        try: return json.load(open(f, encoding='utf-8'))
        except Exception: return None
    return until(read, 3) or {}
def start(exe, side='left'):
    os.makedirs(DATA, exist_ok=True)
    f = os.path.join(DATA, 'settings.json'); c = json.load(open(f, encoding='utf-8')) if os.path.exists(f) else {}
    c.setdefault('dock', {})['on'] = True; c['hide_popups'] = False; c['position'] = {'side': side, 'offset': .5}
    json.dump(c, open(f, 'w', encoding='utf-8'))
    p = subprocess.Popen([os.path.abspath(exe)], env=ENV, creationflags=0x8 | 0x200, close_fds=True)
    until(island, 15); return p
def stop():
    if island(): u.PostMessageW(island(), 0x10, 0, 0)
    return until(lambda: not island(), 8)

if __name__ == '__main__':
    if sys.argv[1] == 'start': start(sys.argv[2])
    elif sys.argv[1] == 'stop': print('stopped' if stop() else 'still running', '- taskbar hides itself:', bool(bar()))
    else:
        import dock_live; dock_live.main(*sys.argv[2:])
