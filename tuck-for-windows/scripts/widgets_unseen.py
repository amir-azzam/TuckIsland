"""All widgets in the real program, on a desktop nobody sees: python scripts/widgets_unseen.py <tuck.exe> <folder for pictures>
Messages stand for the mouse. Every one is there, none on another, none under the notch or the dock; a click fills a cup and another
place takes it back; the book's page turns; the right button opens the picker, and a click there takes a widget off and puts it on."""
import json, os, sys, time
import measure_unseen as M, dock_unseen as X
from dock_unseen import C, W, u, check, until, state, widgets
ALL = {'Clock': (228, 108), 'Playing': (228, 168), 'Todo': (228, 168), 'Habits': (228, 128), 'Prayer': (228, 168), 'Weather': (108, 148), 'Moon': (108, 148), 'Water': (108, 148), 'Countdown': (108, 148), 'Photos': (228, 188), 'Pictures': (228, 148), 'Note': (228, 128), 'Reading': (228, 108), 'Line': (228, 88)}
SET = X.SET
def kept(): return json.load(open(SET, encoding='utf-8'))['widgets']
def id_(name, n=0):
    m = (1 << 64) - 1; h = 0xcbf29ce484222325 ^ (n * 0x9E3779B97F4A7C15 & m)
    for b in name.encode(): h = (h ^ b) * 0x100000001b3 & m
    return '%x' % h
def box(h): r = W.RECT(); u.GetWindowRect(h, C.byref(r)); return r.left, r.top, r.right, r.bottom
def meet(a, b): return a[0] < b[2] and b[0] < a[2] and a[1] < b[3] and b[1] < a[3]
def main(exe, pics):
    X.PICS = pics; os.makedirs(pics, exist_ok=True); today = time.strftime('%Y-%m-%d')
    base = {'dock': {'on': True}, 'hide_popups': False, 'widgets': {'on': list(ALL), 'habits': [{'name': 'Read', 'done': [today]}], 'countdown': {'name': 'Day', 'date': '2030-01-01'}, 'book': {'name': 'Book', 'page': 9, 'pages': 10}, 'water': {'goal': 8, 'cups': 7, 'day': '2020-01-01'}}}
    json.dump(base, open(SET, 'w', encoding='utf-8')); pi = X.start(exe)
    try:
        ws = until(lambda: widgets() if len(widgets()) == len(ALL) else None, 15) or widgets(); check('all there', len(ws) == len(ALL), f'{len(ws)} of {len(ALL)}'); time.sleep(3)
        b = {h: box(h) for h in ws}; bad = [(b[p], b[q]) for i, p in enumerate(ws) for q in ws[i + 1:] if meet(b[p], b[q])]; check('none on another', not bad, bad)
        w, h = u.GetSystemMetrics(0), u.GetSystemMetrics(1); s = X.tell(1); r = box(X.dock()); q = s['scale']; bar = s['bar']; dock = (r[0] + bar[0] * q, r[1] + bar[1] * q, r[0] + (bar[0] + bar[2]) * q, h)
        s = state(); i = box(X.island()); k = (i[2] - i[0]) / 760; notch = (i[0] + s['shape'][0] * k, 0, i[0] + (s['shape'][0] + s['shape'][2]) * k, s['shape'][3] * k)
        check('nothing under the notch or the dock', not any(meet(v, dock) or meet(v, notch) for v in b.values()), (notch, dock)); check('inside the screen', all(v[0] >= 0 and v[1] >= 0 and v[2] <= w and v[3] <= h for v in b.values()))
        [X.photo(x, 'w%02d' % n) for n, x in enumerate(sorted(ws, key=lambda x: b[x]))]
        scale = (b[ws[0]][2] - b[ws[0]][0]) / 228 if b[ws[0]][2] - b[ws[0]][0] > 150 else (b[ws[0]][2] - b[ws[0]][0]) / 108
        # the small ones in their pairs: moon and countdown, water and weather under them
        small = sorted((x for x in ws if (b[x][2] - b[x][0]) < 150 * scale), key=lambda x: (b[x][1], b[x][0])); water = small[2]; note = {ALL[n]: n for n in ('Reading', 'Clock')}
        at = lambda x, y: (int(x * scale) & 0xffff) | (int(y * scale) & 0xffff) << 16
        def click(win, x, y):
            # the button's place is asked of the mouse, which stays where it is: down and up at one point is a click
            u.PostMessageW(win, 0x201, 0, at(x, y)); u.PostMessageW(win, 0x202, 0, at(x, y)); time.sleep(.4)
        click(water, 54, 50); click(water, 54, 50); check('two cups, and yesterday counts no more', until(lambda: kept()['water']['cups'] == 2 and kept()['water']['day'] == today, 4), kept()['water'])
        click(water, 18, 18); check('one taken back', until(lambda: kept()['water']['cups'] == 1, 4), kept()['water']); X.photo(water, 'water')
        book = next(x for x in ws if b[x][0] > w / 2 and round((b[x][3] - b[x][1]) / scale) == 108); click(book, 205, 76); click(book, 205, 76); check('the page turns and stops at the last', until(lambda: kept()['book']['page'] == 10, 4), kept()['book']); X.photo(book, 'book')
        u.PostMessageW(water, 0x204, 0, at(50, 140)); u.PostMessageW(water, 0x205, 0, at(50, 140)); s = until(lambda: (lambda s: s if 'Widgets' in str(s.get('mode')) else None)(state()), 4); check('the right button opens the picker', s, s and s['mode'])
        if s:
            time.sleep(1); X.photo(X.island(), 'picker'); s = state(); spot = next((p for p in s['spots'] if p[0] == id_('widget', 0)), None); press = lambda: u.PostMessageW(X.island(), 0x8009, 2, int(spot[1][0] + spot[1][2] / 2) | int(spot[1][1] + spot[1][3] / 2) << 16)
            if check('its first picture', spot, spot):
                press(); check('off', until(lambda: 'Clock' not in kept()['on'] and len(widgets()) == len(ALL) - 1, 5)); press(); check('and on', until(lambda: 'Clock' in kept()['on'] and len(widgets()) == len(ALL), 5))
        u.PostMessageW(X.island(), 0x8009, 6, 0); time.sleep(75)   # Tuck looks about for a while after somebody was there
        c = M.PMC(cb=C.sizeof(M.PMC)); M.ps.GetProcessMemoryInfo(pi.p, C.byref(c), C.sizeof(c)); check('memory', c.private / 2**20 < 30, f'{c.private / 2**20:.1f} MB private with all of them')
        a, t = M.used(pi.p, M.k.GetProcessTimes), time.time(); time.sleep(40); rest = (M.used(pi.p, M.k.GetProcessTimes) - a) / (time.time() - t); player = state().get('track')
        # with a player open Tuck is awake and moves: 1.5 to 1.8 %, the same in 0.4.2, which has nothing to do with the widgets
        check('at rest', rest < (.05 if player else .01), f'{rest * 100:.2f} % of a core' + (', a player is open' if player else ''))
        check('quits', X.end(pi)); pi = None; f = os.path.join(M.DATA, 'tuck.log'); check('log', not os.path.exists(f) or 'broke' not in open(f, encoding='utf-8').read(), 'nothing broke')
    finally:
        if pi: X.end(pi)
    print(sum(X.out), 'of', len(X.out), 'passed'); return all(X.out)
if __name__ == '__main__':
    paper = X.wallpaper()
    with M.Unseen(): ok = main(os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]))
    same = X.wallpaper() == paper; print('PASS' if same else 'FAIL', 'wallpaper: the same picture as before'); sys.exit(0 if ok and same else 1)
