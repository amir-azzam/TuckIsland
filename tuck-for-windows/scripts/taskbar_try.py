"""The real taskbar with a copy of Tuck beside the installed one: python scripts/taskbar_try.py <tuck.exe> [hand] [explorer]
Without more words nothing is pressed or shown, so it also runs while the PC is locked: hides itself, hides altogether, comes
back after a quit and after a kill. `hand` (unlocked, unused PC) adds the way back by the launcher's menu, Win+A, Win+N and the
Win key, with a window of our own in front. `explorer` ends Explorer and has it back; only when he is away (`keeper.py`), and not with folders open."""
import sys, time, subprocess, json, os
from try_dock import *
import try_dock, dock_clicks as D, guard_try as G, keeper
u.IsWindowVisible.argtypes = [C.c_void_p]
u.FindWindowExW.restype = C.c_void_p; u.FindWindowExW.argtypes = [C.c_void_p, C.c_void_p, C.c_wchar_p, C.c_wchar_p]
check = D.check
GUARD = os.path.join(HOME, 'guard')
def bars():
    r = [u.FindWindowW('Shell_TrayWnd', None)]; h = None
    while True:
        h = u.FindWindowExW(None, h, 'Shell_SecondaryTrayWnd', None)
        if not h: return [x for x in r if x]
        r.append(h)
def seen(): return [bool(u.IsWindowVisible(h)) for h in bars()]
def kill(p): h = D.k.OpenProcess(1, False, p.pid); D.k.TerminateProcess(h, 1); D.k.CloseHandle(h)
def settings(**dock):
    os.makedirs(DATA, exist_ok=True); f = os.path.join(DATA, 'settings.json'); c = json.load(open(f, encoding='utf-8')) if os.path.exists(f) else {}
    c.setdefault('dock', {}).update(dock); json.dump(c, open(f, 'w', encoding='utf-8'))
def back(was, t=6): return until(lambda: bar() == was and seen() and all(seen()) and not os.path.exists(NOTE), t)

@keeper.kept(300)
def main(exe, *more):
    was = bar(); print('hid itself before:', was, '- taskbars', len(bars())); start_n = len(D.out)
    if not all(seen()): print('a taskbar is hidden already: not run'); return False
    root = None
    try:
        settings(hide_taskbar=False); until(lambda: not island(), 10); print('one still there:', bool(island())); p = start(exe); check('hides itself', until(lambda: bar() == 1, 12) and all(seen()) and os.path.exists(NOTE), 'and is still there')
        t = time.time(); stop(); check('back after a quit', back(was), f'{time.time() - t:.1f} s')
        # the guard is lost: another one comes, and it does the work when Tuck is killed too
        p = start(exe); until(lambda: bar() == 1, 8); old = G.programs(GUARD); [G.kill(x) for x in old]; new = until(lambda: [x for x in G.programs(GUARD) if x not in old], 15)
        t = time.time(); kill(p); check('back after both kills', old and new and back(was, 15), f'a new guard, then {time.time() - t:.1f} s')
        # none can be started (a security program ends every one): Tuck lives, and the taskbar comes back
        p = start(exe); until(lambda: bar() == 1, 8); end = time.time() + 45
        while time.time() < end and bar() != was: [G.kill(x) for x in G.programs(GUARD) + [x for x in G.programs(os.path.dirname(os.path.abspath(exe))) if x != p.pid]]; time.sleep(.05)   # also Tuck itself in the guard's place
        check('no guard to be had', bar() == was and island(), f'the taskbar is back while Tuck runs, after {45 - end + time.time():.0f} s'); stop(); back(was)
        # a power cut: both gone at once, the taskbar still hides itself. The next start with the dock off puts it right
        p = start(exe); until(lambda: bar() == 1, 8); g = G.programs(GUARD); [G.kill(x) for x in g]; kill(p); time.sleep(2); left = bar() == 1 and os.path.exists(NOTE)
        settings(on=False)
        q = subprocess.Popen([os.path.abspath(exe)], env=ENV, creationflags=0x8 | 0x200, close_fds=True); check('after a power cut', left and back(was, 12), 'left hiding itself, put right at the next start'); until(island, 8); stop()
        settings(hide_taskbar=True); p = start(exe); check('hidden altogether', until(lambda: not any(seen()), 12), seen())
        t = time.time(); kill(p); check('back after a kill', back(was, 10), f'{time.time() - t:.1f} s, {seen()}')
        p = start(exe); until(lambda: not any(seen()), 12)
        if 'explorer' in more:
            if keeper.explorer_anew(D.windows('explorer.exe')): check('Explorer anew', until(lambda: seen() and not any(seen()), 20), 'hidden again by itself')
        if 'hand' in more:
            root, w, h = D.backdrop(); hand = D.Hand(root); own = C.c_void_p(u.GetAncestor(root.winfo_id(), 2))
            def keys(*vk):
                # only into a window of our own
                u.SetForegroundWindow(own); hand.rest(.4)
                if D.exe_of(u.GetForegroundWindow()).startswith('t3'): raise RuntimeError('T3 is in front: no key is pressed')
                hand.look()
                for v in vk: u.keybd_event(v, 0, 0, 0)
                for v in reversed(vk): u.keybd_event(v, 0, 2, 0)
                hand.mine = time.time()
            def flyout(name, key, programs):
                on = lambda: D.exe_of(u.GetForegroundWindow()) in programs
                keys(0x5B, key) if key else keys(0x5B); a = hand.wait(on, 5); hand.rest(.6)
                # the same again closes it; no Escape anywhere
                hand.look(); [u.keybd_event(v, 0, f, 0) for f in (0, 2) for v in ((0x5B, key) if key else (0x5B,))]; hand.mine = time.time()
                check(name, a and hand.wait(lambda: not on(), 5) and not any(seen()), f'opens {a}, taskbar stays away {not any(seen())}')
            flyout('Win+A', 0x41, ('shellexperiencehost.exe', 'shellhost.exe')); flyout('Win+N', 0x4E, ('shellexperiencehost.exe', 'shellhost.exe')); flyout('Win key', 0, ('startmenuexperiencehost.exe', 'searchhost.exe'))
            # the way back in two clicks
            tell(1); hand.rest(1); s = tell(); r = W.RECT(); u.GetWindowRect(dock(), C.byref(r)); q, b = s['scale'], s['bar']
            hand.click(r.left + (b[0] + 46) * q, r.top + (b[1] + 39) * q, right=True); hand.rest(.6); s = tell(); row = next((x for x in s.get('rows') or [] if x[0] == 'Taskbar'), None)
            if check('its row in the menu', row):
                hand.click(r.left + row[1] * q, r.top + row[2] * q); check('called by the menu', hand.wait(lambda: all(seen()), 4)); u.SetForegroundWindow(own); check('and goes again', hand.wait(lambda: not any(seen()), 6))
        t = time.time(); stop(); check('back after that quit', back(was), f'{time.time() - t:.1f} s')
    except KeyboardInterrupt as e: check('not disturbed', False, e)
    finally:
        stop()
        if not back(was): bar(was); [u.ShowWindowAsync(h, 8) for h in bars()]; print('the test had to put the taskbar back itself')
        if root: root.destroy()
        settings(hide_taskbar=False)
    got = D.out[start_n:]; print(sum(o[1] for o in got), 'of', len(got), 'passed', flush=True); return all(o[1] for o in got)
if __name__ == '__main__': sys.exit(0 if main(*sys.argv[1:]) else 1)
