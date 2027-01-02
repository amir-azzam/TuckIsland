"""The taskbar hidden altogether, on the real screen: python scripts/taskbar_gone.py <tuck.exe> [explorer]
A copy beside; the installed Tuck must be closed first. While each thing is done the taskbars are looked at every 10 ms: at the edge,
Start, Win+A, Win+N, Alt+Tab, a program that asks for attention, a full screen, Explorer anew; then quit and every kind of kill.
Keys are pressed only while our own Character Map is in front."""
import sys, threading
from taskbar_try import *
LONGEST = .15   # Windows shows it, Tuck takes it away: more than this can be seen
class Look:
    """How long a taskbar was to be seen at a stretch."""
    def __init__(s): s.run, s.since, s.most, s.times = True, None, 0, 0; threading.Thread(target=s.go, daemon=True).start()
    def go(s):
        while s.run:
            a, n = any(seen()), time.time()
            if a and s.since is None: s.since = n; s.times += 1
            if a: s.most = max(s.most, n - (s.since or n))
            else: s.since = None
            time.sleep(.01)
    def new(s): s.most, s.times, s.since = 0, 0, None
    def ok(s): return s.most <= LONGEST
    def __str__(s): return f'seen {s.times} times, at most {s.most * 1000:.0f} ms'
class FW(C.Structure): _fields_ = [('cb', W.UINT), ('h', W.HWND), ('f', W.DWORD), ('n', W.UINT), ('t', W.DWORD)]

@keeper.kept(480)
def main(exe, *more):
    was = bar(); n0 = len(D.out)
    if u.FindWindowW('TuckIsland', None): print('not run: the installed Tuck is there'); return False
    if not all(seen()): print('a taskbar is hidden already: not run'); return False
    if D.windows('charmap.exe'): print('not run: a Character Map is open'); return False
    root = browser = look = None; here = W.POINT(); u.GetCursorPos(C.byref(here)); first = u.GetForegroundWindow()
    front = lambda: D.exe_of(u.GetForegroundWindow())
    try:
        settings(on=True, hide_taskbar=True); p = start(exe); check('goes', until(lambda: not any(seen()), 15) and bar() == 1, seen())
        root, w, h = D.backdrop(); hand = D.Hand(root); look = Look()
        subprocess.Popen(['charmap.exe']); hand.wait(lambda: D.windows('charmap.exe'), 8); x = C.c_void_p(D.windows('charmap.exe')[0])
        def mine():
            """Character Map in front, by a click on its title."""
            u.ShowWindowAsync(x, 9); u.SetWindowPos(x, C.c_void_p(-1), 300, 200, 0, 0, 0x11); hand.rest(.2); hand.click(420, 212); return hand.wait(lambda: front() == 'charmap.exe', 3)
        def keys(*vk):
            if front() != 'charmap.exe': raise RuntimeError('our own window is not in front: no key is pressed')
            hand.look()
            for v in vk: u.keybd_event(v, 0, 0, 0)
            for v in reversed(vk): u.keybd_event(v, 0, 2, 0)
            hand.mine = time.time()
        # ---- the edge, ten times
        good, off = 0, []
        look.new()
        for i in range(10):
            hand.to(w // 2 - 200 + 40 * i, h // 2); hand.rest(.9)
            hand.to(w // 2 - 200 + 40 * i, h - 1); came = hand.wait(lambda: bool(u.IsWindowVisible(dock())), 3); hand.rest(.6); s = tell(); hand.mine = time.time()
            if came and s.get('stand') == 'Rest' and not any(seen()): good += 1
            else: off.append((i, came, s.get('stand'), seen()))
        check('the edge ten times', good == 10 and look.ok(), f'{good} of 10, dock at its normal place, {look} {off or ""}')
        hand.to(w // 2, h // 3); hand.rest(1)
        # ---- Windows' own panels
        for name, vk in (('Win key', (0x5B,)), ('Win+A', (0x5B, 0x41)), ('Win+N', (0x5B, 0x4E))):
            if not mine(): check(name, False, 'our window does not come forward'); continue
            look.new(); keys(*vk); a = hand.wait(lambda: front() not in ('charmap.exe', ''), 4); who = front(); hand.rest(1); ok, text = look.ok(), str(look)
            mine(); hand.rest(.6); check(name, a and ok and look.ok(), f'{who} opens; {text}')
        # ---- Alt+Tab, back to where it was
        mine(); look.new(); hand.look(); u.keybd_event(0x12, 0, 0, 0)
        try:
            u.keybd_event(9, 0, 0, 0); u.keybd_event(9, 0, 2, 0); time.sleep(.7)
            u.keybd_event(0x10, 0, 0, 0); u.keybd_event(9, 0, 0, 0); u.keybd_event(9, 0, 2, 0); u.keybd_event(0x10, 0, 2, 0); time.sleep(.3)
        finally: u.keybd_event(0x12, 0, 2, 0); hand.mine = time.time()
        hand.rest(.6); check('Alt+Tab', look.ok(), look)
        # ---- asks for attention
        u.ShowWindowAsync(x, 6); hand.rest(.6); look.new(); f = FW(C.sizeof(FW), x.value, 3 | 12, 0, 0); u.FlashWindowEx(C.byref(f)); hand.rest(4); ok, text = look.ok(), str(look); f.f = 0; u.FlashWindowEx(C.byref(f)); check('asks for attention', ok, text)
        # ---- called by its key, and away
        mine(); hand.rest(.3); keys(0x11, 0x12, 0x42); a = hand.wait(lambda: all(seen()), 3); hand.rest(1); r = W.RECT(); u.GetWindowRect(C.c_void_p(bars()[0]), C.byref(r)); came = r.top < h - 20
        mine(); b = hand.wait(lambda: not any(seen()), 3); check('Ctrl+Alt+B', a and came and b, f'comes {a}, on the screen {came}, goes with the next window {b}')
        # ---- called by the launcher's menu
        hand.to(w // 2, h // 2); hand.rest(.5); hand.to(w // 2, h - 1); hand.wait(lambda: bool(u.IsWindowVisible(dock())), 3); hand.rest(.7)
        up = lambda: u.SetWindowPos(C.c_void_p(dock()), C.c_void_p(-1), 0, 0, 0, 0, 0x13); up(); s = tell(); r = W.RECT(); u.GetWindowRect(dock(), C.byref(r)); q, b = s['scale'], s['bar']
        hand.click(r.left + (b[0] + 46) * q, r.top + (b[1] + 39) * q, right=True); hand.rest(.7); up(); s = tell(); row = next((v for v in s.get('rows') or [] if v[0] == 'Taskbar'), None)
        if check('its row in the menu', row): hand.click(r.left + row[1] * q, r.top + row[2] * q); check('called by the menu', hand.wait(lambda: all(seen()), 4)); mine(); check('and goes again', hand.wait(lambda: not any(seen()), 4))
        # ---- a browser's full screen
        chrome = next((c for c in (r'C:\Program Files\Google\Chrome\Application\chrome.exe', r'C:\Program Files (x86)\Google\Chrome\Application\chrome.exe') if os.path.exists(c)), None)
        look.new(); browser = subprocess.Popen([chrome, '--user-data-dir=' + os.path.join(HOME, 'browser'), '--no-first-run', '--no-default-browser-check', '--start-fullscreen', '--window-position=0,0', 'about:blank'])
        u.ShowWindowAsync(x, 6); root.withdraw(); a = hand.wait(lambda: tell().get('full'), 15); hand.rest(.5); hand.to(w // 2, h - 1); hand.rest(1); s = tell(); browser.terminate(); browser.wait(8); browser = None; root.deiconify(); root.attributes('-topmost', True); hand.mine = time.time(); hand.to(w // 2, h // 3); hand.rest(1)
        check('a full screen', a and s.get('stand') == 'Gone' and look.ok(), f'the dock is {s.get("stand")}, {look}')
        # ---- Explorer anew
        if 'explorer' in more:
            if keeper.explorer_anew(D.windows('explorer.exe'), hand.look):
                t = time.time(); a = until(lambda: seen() and not any(seen()) and bar() == 1, 20); t = time.time() - t; time.sleep(4); check('Explorer anew', a and not any(seen()) and dock(), f'hidden again after {t:.1f} s by itself')
        for z in D.windows('charmap.exe'): u.PostMessageW(z, 0x10, 0, 0)
        root.destroy(); root = None
        # ---- the ends: back within 3 s
        def gone(): until(lambda: not any(seen()), 15); time.sleep(1)
        def ends(name, how, also=lambda: True, text='', most=3):
            t = time.time(); how(); a = back(was, 12); t = time.time() - t; check(name, a and t <= most and also(), f'{text}back after {t:.1f} s')
        gone(); ends('quit', stop)
        p = start(exe); gone(); ends('Tuck killed', lambda: kill(p))
        p = start(exe); gone(); look.new(); old = G.programs(GUARD); [G.kill(v) for v in old]; new = until(lambda: [v for v in G.programs(GUARD) if v not in old], 15); time.sleep(2); a, text = look.ok(), str(look)
        ends('the guard killed', lambda: kill(p), lambda: bool(old and new and a), f'stays away ({text}), another guard comes; then Tuck killed: ')
        # none can be started (a security program ends every one): Tuck lives, and does not keep it hidden without anybody to bring it back
        p = start(exe); gone(); end = time.time() + 45; own = os.path.dirname(os.path.abspath(exe))
        while time.time() < end and not all(seen()): [G.kill(v) for v in G.programs(GUARD) + [v for v in G.programs(own) if v != p.pid]]; time.sleep(.05)
        check('no guard to be had', all(seen()) and island(), f'there again while Tuck runs, after {45 - end + time.time():.0f} s'); stop(); back(was)
        def both():
            q = start(exe); gone(); [G.kill(v) for v in G.programs(GUARD)]; kill(q); time.sleep(1)
        both(); left = not any(seen()); p = start(exe); a = until(lambda: not any(seen()) and bar() == 1 and dock(), 15); time.sleep(1)
        ends('both killed, the next start', stop, lambda: bool(a), f'gone meanwhile: {left}; the next one keeps it away, and at its quit: ')
        both(); settings(on=False); ends('both killed, the next start without the dock', lambda: subprocess.Popen([os.path.abspath(exe)], env=ENV, creationflags=0x8 | 0x200, close_fds=True)); until(island, 8); stop()
    except (KeyboardInterrupt, RuntimeError, IndexError) as e: check('to the end', False, repr(e))
    finally:
        if look: look.run = False
        if browser: browser.terminate()
        for z in D.windows('charmap.exe'): u.PostMessageW(z, 0x10, 0, 0)
        stop()
        if not back(was): bar(was); [u.ShowWindowAsync(C.c_void_p(b), 8) for b in bars()]; print('the test had to put the taskbar back itself')
        if root: root.destroy()
        settings(on=True, hide_taskbar=False); u.SetCursorPos(here.x, here.y); first and u.IsWindow(C.c_void_p(first)) and u.SetForegroundWindow(C.c_void_p(first))
    got = D.out[n0:]; print(sum(o[1] for o in got), 'of', len(got), 'passed', flush=True); return all(o[1] for o in got)
if __name__ == '__main__': sys.exit(0 if main(*sys.argv[1:]) else 1)
