"""Explorer goes and comes, on a desktop nobody sees, with a stand-in for it (`examples/stand_in_shell.rs`): his own is not touched.
python scripts/mend_unseen.py <tuck.exe> <stand_in_shell.exe> [--old]
The guard starts it again after ten seconds, shows its taskbar when that is hidden without a dock, and the dock and the widgets are
there afterwards, over the new desktop. `--old`: a guard from before 0.4.3; the script starts the stand-in itself."""
import json, os, sys, time
import measure_unseen as M, dock_unseen as X
from dock_unseen import C, W, u, k, check, until, tops, widgets
import guard_try as G
u.GetShellWindow.restype = C.c_void_p; u.GetWindowLongW.argtypes = [C.c_void_p, C.c_int]
def desk(): return u.GetShellWindow()
def tray(): return X.find('StandInTray')
def shown(): return bool(tray() and u.IsWindowVisible(tray()))
def over():
    """Every widget lies over the desktop, and none on top of everything."""
    t = tops(); d = desk(); ws = widgets()
    return bool(ws and d in t and all(t.index(w) < t.index(d) for w in ws)) and not any(u.GetWindowLongW(w, -20) & 8 for w in ws)
def settings(dock):
    f = os.path.join(M.DATA, 'settings.json'); c = json.load(open(f, encoding='utf-8')) if os.path.exists(f) else {}
    c.setdefault('dock', {})['on'] = dock; c['hide_popups'] = False; c['widgets'] = {'on': ['Clock', 'Todo', 'Prayer', 'Weather']}; json.dump(c, open(f, 'w', encoding='utf-8'))
def main(exe, shell, old):
    M.ENV['TUCK_SHELL_TRY'] = shell + '|StandInTray'
    ours = lambda: G.programs(shell)
    def end(): [G.kill(p) for p in ours()]
    pi = None
    try:
        M.launch(shell); check('stand-in', until(lambda: desk() and shown(), 8)); settings(True); pi = X.start(exe)
        check('widgets and dock', until(lambda: len(widgets()) == 4 and X.dock() and over(), 12), len(widgets())); time.sleep(4); was = (set(widgets()), X.dock(), desk())
        end(); t = time.time(); check('gone', until(lambda: not desk() and not tray(), 5))
        if old: time.sleep(3); M.launch(shell)
        a = until(lambda: desk() and shown(), 20); check('Explorer is started again', a, f'after {time.time() - t:.1f} s' + (' by the test' if old else ' by the guard')); time.sleep(5)
        check('one of it', len(ours()) == 1, len(ours()))
        check('the widgets are there', set(widgets()) == was[0] and over(), f'{len(widgets())} of 4, over the new desktop: {over()}'); s = X.tell(1)
        check('the dock is there', X.dock() == was[1] and s.get('stand') in ('Rest', 'Away'), s.get('stand'))
        if not old:
            u.ShowWindow(tray(), 0); time.sleep(14); check('the dock may hide the taskbar', not shown())
            u.ShowWindow(tray(), 8); X.end(pi); settings(False); pi = X.start(exe); time.sleep(4); u.ShowWindow(tray(), 0); t = time.time(); check('without a dock it is shown', not shown() and until(shown, 18), f'after {time.time() - t:.1f} s')
            # both at once: nobody comes after this guard
            end(); time.sleep(.5); M.k.TerminateProcess(pi.p, 1); t = time.time(); check('gone together with Tuck', until(lambda: desk() and shown(), 20), f'back after {time.time() - t:.1f} s'); pi = None
    finally:
        if pi: X.end(pi)
        until(lambda: not G.guards(), 15); [G.kill(p) for p in G.guards()]; end()
    print(sum(X.out), 'of', len(X.out), 'passed'); return all(X.out)
if __name__ == '__main__':
    a = [os.path.abspath(x) for x in sys.argv[1:3]]
    with M.Unseen(): ok = main(*a, '--old' in sys.argv)
    sys.exit(0 if ok else 1)
