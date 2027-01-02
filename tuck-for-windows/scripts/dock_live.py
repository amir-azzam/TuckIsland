"""The live test of `try_dock.py`. Nobody's window is touched: a wallpaper of our own lies over them while the picture is taken.
The mouse is moved a little over the dock and put back. It stops as soon as somebody touches the PC.
`measure` instead of a picture: only memory, processor, the crash and the quit."""
import ctypes as C, json, os, subprocess, sys, time, tkinter as tk
from ctypes import wintypes as W
from try_dock import *
from PIL import Image, ImageGrab, ImageTk
k = C.WinDLL('kernel32'); ps = C.WinDLL('psapi')
k.OpenProcess.restype = C.c_void_p; k.GetProcessTimes.argtypes = [C.c_void_p] * 5; k.TerminateProcess.argtypes = [C.c_void_p, C.c_uint]
ps.GetProcessMemoryInfo.argtypes = [C.c_void_p, C.c_void_p, C.c_uint]
u.SetCursorPos.argtypes = [C.c_int, C.c_int]
class PMC(C.Structure): _fields_ = [('cb', W.DWORD), ('f', W.DWORD)] + [(n, C.c_size_t) for n in ('pw', 'ws', 'a', 'b', 'c', 'd', 'pf', 'ppf', 'private')]
import keeper
out = []
def check(n, ok, why=''): out.append((n, bool(ok), str(why))); print(('PASS ' if ok else 'FAIL ') + n + ': ' + str(why), flush=True)

def main(exe, picture=None, wait='900'):
    end = time.time() + float(wait)
    while locked() or idle() < 60:
        if time.time() > end: print('not run: the PC is in use'); return
        time.sleep(1)
    return run(exe, picture)
@keeper.kept(240)
def run(exe, picture):
    was = bar(); w, h = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
    print('taskbar hid itself before:', was, '- screen', w, h)
    here = W.POINT(); u.GetCursorPos(C.byref(here))
    mine = [time.time()]      # the last moment the mouse was moved by this script
    def hand():
        if idle() < time.time() - mine[0] - .4 and idle() < 1: raise KeyboardInterrupt('somebody is back')
    def move(x, y): hand(); u.SetCursorPos(int(x), int(y)); u.mouse_event(1, 0, 0, 0, 0); mine[0] = time.time()
    root = tk.Tk(); root.overrideredirect(True); root.geometry(f'{w}x{h}+0+0')
    root.attributes('-toolwindow', True, '-topmost', True)
    paper = C.create_unicode_buffer(520); u.SystemParametersInfoW(0x73, 520, paper, 0)
    im = Image.open(paper.value).convert('RGB'); s = max(w / im.width, h / im.height); im = im.resize((round(im.width * s), round(im.height * s)))
    im = im.crop(((im.width - w) // 2, (im.height - h) // 2, (im.width - w) // 2 + w, (im.height - h) // 2 + h)); ph = ImageTk.PhotoImage(im)
    tk.Label(root, image=ph, bd=0).pack(); root.update()
    def rest(t):
        e = time.time() + t
        while time.time() < e: root.update(); hand(); time.sleep(.03)
    def shot(name): root.update(); ImageGrab.grab((0, 0, w, h)).save(name)
    base = os.path.splitext(picture)[0] if picture and picture != 'measure' else os.path.join(HOME, 'dock')
    proc = None
    try:
        proc = start(exe, 'top'); rest(4); tell(1); rest(1.2)
        check('starts', island() and dock(), f'pid {proc.pid}')
        s = tell(); check('icons', s and all(p[2] or p[0] == 'Zoho Mail' for p in s['pins']), s)
        check('taskbar', bar() == 1 and os.path.exists(NOTE), 'hides itself, and how it was is on disk')
        if picture != 'measure':
            check('rests', s.get('stand') == 'Rest', s.get('stand')); shot(base + '.png')
            # the edge calls it
            move(w // 2, h - 1); rest(1.2); s = tell(); check('edge', s.get('stand') == 'Lifted', s.get('stand')); shot(base + '-edge.png')
            x = w / 2 - 470 / 2 + 108 + 72 + 28
            for i in range(12): move(x - 60 + i * 5, h - 58 - 40); rest(.03)
            rest(.8); shot(base + '-hover.png')
            move(w // 2, h // 3); rest(1.5); s = tell(); check('back down', s.get('stand') == 'Rest', s.get('stand')); tell(2); rest(1); s = tell(); print('with the windows that are there:', s.get('stand'), 'crowded', s.get('crowded')); tell(1); rest(1)
        root.withdraw(); root.update()
        f0 = tell()['frames']; p = k.OpenProcess(0x1000 | 0x10, False, proc.pid)
        def cpu():
            t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(p, *[C.byref(x) for x in t]); return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) / 1e7 for x in t[2:])
        a, t0 = cpu(), time.time(); rest(30); used = (cpu() - a) / (time.time() - t0) * 100
        m = PMC(); m.cb = C.sizeof(PMC); ps.GetProcessMemoryInfo(p, C.byref(m), m.cb)
        check('memory', m.private < 30 * 2**20, f'{m.private / 2**20:.1f} MB private'); check('processor', used < .5, f'{used:.2f} % of one core over 30 s')
        check('still', tell()['frames'] - f0 <= 1, f"{tell()['frames'] - f0} pictures drawn at rest")
        # killed the hard way: the guard puts the taskbar back
        kill = k.OpenProcess(1, False, proc.pid); k.TerminateProcess(C.c_void_p(kill), 1); t0 = time.time()
        check('crash', until(lambda: bar() == was and not os.path.exists(NOTE), 10), f'taskbar as before after {time.time() - t0:.1f} s')
        rest(.5); proc = start(exe, 'top'); rest(3); on = bar(); stop(); back = until(lambda: bar() == was and not os.path.exists(NOTE), 3); check('quit', on == 1 and back, f'hidden while it ran: {on}, as before after: {back}')
    except KeyboardInterrupt as e: print('stopped:', e)
    finally:
        stop(); until(lambda: bar() == was, 5)
        if bar() != was: bar(was); print('the test had to put the taskbar back itself')
        if time.time() - mine[0] < idle() + .5: u.SetCursorPos(here.x, here.y)
        root.destroy(); print('taskbar hides itself now:', bar(), '-', sum(o[1] for o in out), 'of', len(out), 'passed')
