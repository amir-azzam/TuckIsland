"""What Tuck costs with the dock off and on, by thread, on a desktop of its own that nobody sees: no window appears, the taskbar
and the mouse are not reached. So what other programs' windows cause is missing here (see `examples/check_dock.rs`).
python scripts/measure_unseen.py <tuck.exe> [seconds] [rounds]"""
import ctypes as C, json, os, shutil, sys, tempfile, time
from ctypes import wintypes as W
u, k, ps = C.WinDLL('user32', use_last_error=True), C.WinDLL('kernel32', use_last_error=True), C.WinDLL('psapi')
for f in (u.CreateDesktopW, u.FindWindowW, u.GetThreadDesktop, k.OpenProcess, k.OpenThread, k.CreateToolhelp32Snapshot): f.restype = C.c_void_p
u.SetThreadDesktop.argtypes = u.CloseDesktop.argtypes = [C.c_void_p]
u.CreateDesktopW.argtypes = [C.c_wchar_p, C.c_void_p, C.c_void_p, W.DWORD, W.DWORD, C.c_void_p]
u.PostMessageW.argtypes = [C.c_void_p, C.c_uint, C.c_size_t, C.c_ssize_t]
k.CreateProcessW.argtypes = [C.c_wchar_p, C.c_void_p, C.c_void_p, C.c_void_p, W.BOOL, W.DWORD, C.c_void_p, C.c_wchar_p, C.c_void_p, C.c_void_p]
k.GetProcessTimes.argtypes = k.GetThreadTimes.argtypes = [C.c_void_p] * 5
k.Thread32First.argtypes = k.Thread32Next.argtypes = k.GetThreadDescription.argtypes = [C.c_void_p, C.c_void_p]
k.WaitForSingleObject.argtypes = [C.c_void_p, W.DWORD]; k.TerminateProcess.argtypes = [C.c_void_p, W.UINT]
ps.GetProcessMemoryInfo.argtypes = [C.c_void_p, C.c_void_p, W.DWORD]
class SI(C.Structure): _fields_ = [('cb', W.DWORD), ('r', W.LPWSTR), ('desk', W.LPWSTR), ('t', W.LPWSTR)] + [(n, W.DWORD) for n in 'abcdefgh'] + [('sw', W.WORD), ('r2', W.WORD), ('p', C.c_void_p), ('i', C.c_void_p), ('o', C.c_void_p), ('e', C.c_void_p)]
class PI(C.Structure): _fields_ = [('p', C.c_void_p), ('t', C.c_void_p), ('pid', W.DWORD), ('tid', W.DWORD)]
class TE(C.Structure): _fields_ = [('s', W.DWORD), ('u', W.DWORD), ('tid', W.DWORD), ('pid', W.DWORD), ('a', C.c_long), ('b', C.c_long), ('f', W.DWORD)]
class PMC(C.Structure): _fields_ = [('cb', W.DWORD), ('f', W.DWORD)] + [(n, C.c_size_t) for n in ('pw', 'ws', 'a', 'b', 'c', 'd', 'pf', 'ppf', 'private')]
# folders of its own, never his; this program's own environment stays as it is, so whoever imports this passes nothing of it on
HOME = os.path.join(tempfile.gettempdir(), 'tuck-unseen-%d' % os.getpid())
DATA, GUARD, STATE, DESK = os.path.join(HOME, 'data'), os.path.join(HOME, 'guard'), os.path.join(HOME, 'state.json'), 'TuckUnseen%d' % os.getpid()
ENV = {**{a: b for a, b in os.environ.items() if not a.startswith('TUCK_')}, 'TUCK_BESIDE': 'unseen%d' % os.getpid(), 'TUCK_DATA': DATA, 'TUCK_GUARD_DIR': GUARD, 'TUCK_TEST': STATE}
def launch(exe, args=None):
    """On the unseen desktop, with `ENV`."""
    si, pi = SI(), PI(); si.cb = C.sizeof(SI); si.desk = 'WinSta0\\' + DESK
    block = C.create_unicode_buffer(''.join('%s=%s\0' % p for p in sorted(ENV.items(), key=lambda p: p[0].upper())) + '\0')
    if not k.CreateProcessW(os.path.abspath(exe), C.create_unicode_buffer('"%s" %s' % (exe, args)) if args else None, None, None, False, 0x8 | 0x400, block, None, C.byref(si), C.byref(pi)): raise C.WinError(C.get_last_error())
    return pi
class Unseen:
    """The desktop, for a `with`. Everything of it is gone afterwards."""
    def __enter__(s):
        os.makedirs(DATA, exist_ok=True); s.was = u.GetThreadDesktop(k.GetCurrentThreadId()); s.d = u.CreateDesktopW(DESK, None, None, 0, 0x10000000, None)
        if not s.d or not u.SetThreadDesktop(s.d): raise C.WinError(C.get_last_error())
    def __exit__(s, *_): u.SetThreadDesktop(s.was); u.CloseDesktop(s.d); time.sleep(1); shutil.rmtree(HOME, ignore_errors=True)
def used(h, f): v = [W.FILETIME() for _ in range(4)]; f(h, *[C.byref(x) for x in v]); return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) / 1e7 for x in v[2:])
def threads(pid):
    s = k.CreateToolhelp32Snapshot(4, 0); e = TE(); e.s = C.sizeof(TE); o = {}; m = k.Thread32First(s, C.byref(e))
    while m:
        if e.pid == pid and (h := k.OpenThread(0x0840, False, e.tid)): n = C.c_wchar_p(); k.GetThreadDescription(h, C.byref(n)); o[e.tid] = (h, n.value or '?')
        m = k.Thread32Next(s, C.byref(e))
    return o
def run(exe, on, secs):
    f = os.path.join(DATA, 'settings.json'); c = json.load(open(f, encoding='utf-8')) if os.path.exists(f) else {}
    c.setdefault('dock', {})['on'] = on; c['hide_popups'] = False
    json.dump(c, open(f, 'w', encoding='utf-8'))
    pi = launch(exe)
    try:
        # by then he sleeps and the start is over
        time.sleep(30); t = threads(pi.pid); a = used(pi.p, k.GetProcessTimes); b = {i: used(x[0], k.GetThreadTimes) for i, x in t.items()}; t0 = time.time()
        time.sleep(secs); s = time.time() - t0
        m = PMC(); m.cb = C.sizeof(PMC); ps.GetProcessMemoryInfo(pi.p, C.byref(m), m.cb)
        by = sorted(((round((used(x[0], k.GetThreadTimes) - b[i]) / s * 100, 3), x[1]) for i, x in t.items()), reverse=True)
        total = (used(pi.p, k.GetProcessTimes) - a) / s * 100
        print(f"dock {'on ' if on else 'off'} {total:.3f} % of a core, {m.private / 2**20:.1f} MB, dock window {bool(u.FindWindowW('TuckDock', None))}:", ', '.join(f'{n} {p}' for p, n in by if p > 0 or n.startswith('dock')), flush=True)
        return total
    finally:
        h = u.FindWindowW('TuckIslandBeside', None)
        if h: u.PostMessageW(h, 0x10, 0, 0)
        if k.WaitForSingleObject(pi.p, 8000): k.TerminateProcess(pi.p, 1)
if __name__ == '__main__':
    secs, rounds = int(sys.argv[2]) if len(sys.argv) > 2 else 30, int(sys.argv[3]) if len(sys.argv) > 3 else 2
    off, on = [], []
    with Unseen():
        for _ in range(rounds): off.append(run(sys.argv[1], False, secs)); on.append(run(sys.argv[1], True, secs))
    print(f'mean: off {sum(off) / len(off):.3f} %, on {sum(on) / len(on):.3f} %')
