"""Tuck's trips tried on a desktop of their own that nobody sees, also while the PC is locked:
python scripts/out_unseen.py <tuck.exe> <folder for pictures> [seconds at rest]
Test messages stand for what happens and for the mouse. There is no Explorer there. Drawing costs what it costs on the screen,
but nothing is put together for a monitor."""
import ctypes as C, json, os, sys, tempfile, time
# a folder and a desktop of its own: `dock_unseen.py` may run at the same time
tempfile.tempdir = os.path.join(tempfile.gettempdir(), 'tuck-out'); os.makedirs(tempfile.tempdir, exist_ok=True)
import measure_unseen as m
import dock_unseen as d
u, k = m.u, m.k
MUSIC, NO_MUSIC, TICK, TIMER, MESSAGE, PRAYER, RAIN, LOW, NIGHT, MORNING, WALK, CLICK = range(12)
check, until, state = d.check, d.until, d.state
DESK = m.DESK = 'TuckOutUnseen'
def start(exe):
    # with a data folder of its own (`m.ENV`), never his
    pi = m.launch(exe); until(d.dock, 15); return pi
def trip(n): u.PostMessageW(d.island(), 0x8009, 11, n)
def out(): return d.find('TuckOut')
def tuck(): s = state(); a = s.get('tuck') or [False, 'None', [0, 0], 0]; return dict(away=a[0], does=a[1], at=a[2], frames=a[3], places=dict((p[0], p[1]) for p in s.get('places', [])), home=s.get('home'), island=s.get('frames'))
def does(what, t=12): return until(lambda: (lambda s: s if s['does'] == what and s['away'] else None)(tuck()), t)
def home(t=15): return until(lambda: not out() and not tuck()['away'], t)
def spend(pi, secs):
    """Processor in % of one core, and pictures drawn a second."""
    f = tuck()['frames']; a, t = m.used(pi.p, k.GetProcessTimes), time.time(); time.sleep(secs); s = time.time() - t; b = m.used(pi.p, k.GetProcessTimes)
    return (b - a) / s * 100, (tuck()['frames'] - f) / s
def mem(pi): c = m.PMC(cb=C.sizeof(m.PMC)); m.ps.GetProcessMemoryInfo(pi.p, C.byref(c), C.sizeof(c)); return c.private / 2**20
def touch(msg, x, y): u.PostMessageW(out(), msg, 0, (int(x) & 0xffff) | (int(y) & 0xffff) << 16); time.sleep(.03)

def main(exe, rest):
    os.makedirs(m.DATA, exist_ok=True)
    c = json.load(open(d.SET, encoding='utf-8')) if os.path.exists(d.SET) else {}
    c.setdefault('dock', {})['on'] = True; c['hide_popups'] = False; c['trips'] = 'lively'; c['tuck'] = None; c['shape'] = 'notch'
    c['widgets'] = {'on': ['Clock', 'Playing', 'Todo', 'Weather'], 'places': []}
    json.dump(c, open(d.SET, 'w', encoding='utf-8'))
    pi = start(exe)
    try:
        time.sleep(12); trip(MORNING); s = tuck(); check('at home', not s['away'] and not out(), 'no window')
        i0 = state()['frames']; home_cpu, _ = spend(pi, rest); at_home = (state()['frames'] - i0) / rest; a = mem(pi)
        trip(MUSIC); s = does('Dance'); p = s and s['places'].get('Widget(Music)')
        check('music', s and p and s['at'][1] == int(p[1]) and p[0] < s['at'][0] < p[2], s and (s['at'], p)); d.photo(out(), 'out-dance')
        check('places', s and {'Notch', 'Dock', 'Widget(Music)', 'Widget(Todo)', 'Widget(Weather)'} <= set(s['places']), sorted(s['places']) if s else '')
        i0 = tuck()['island']; busy, pics = spend(pi, 4); i1 = tuck()['island']; b = mem(pi)
        check('moves smoothly', 45 < pics < 80, f'{pics:.0f} pictures a second'); check('the notch rests meanwhile', (i1 - i0) / 4 < at_home + 5, f'{(i1 - i0) / 4:.1f} pictures of it a second, {at_home:.1f} with him at home')
        # a hand: a click, then picked up and dropped over the dock
        trip(NO_MUSIC); check('goes home', home()); trip(NIGHT); s = does('Sleep'); check('to bed', s and s['at'][1] == int(s['places']['Dock'][1]), s and s['at'])
        time.sleep(18); d.photo(out(), 'out-sleep'); asleep, pics = spend(pi, rest); check('asleep nothing is drawn', pics == 0, f'{pics:.2f} pictures a second'); b = max(b, mem(pi))
        x, y = s['at']; touch(0x201, x, y - 12); touch(0x202, x, y - 12); check('a click makes him giggle', does('Poke', 2)); check('and he sleeps on', does('Sleep', 4))
        touch(0x201, x, y - 12)
        for n in range(1, 30): touch(0x200, x - n * 6, y - 12 - n * 9)
        s = tuck(); check('picked up', s['does'] == 'Carried', s['at']); d.photo(out(), 'out-carried')
        touch(0x202, x - 174, y - 273); check('falls', does('Tumble', 2) or tuck()['does'] in ('Dizzy', 'Sit', 'Land')); s = does('Sit', 6); check('lands', s and s['at'][1] == int(s['places']['Dock'][1]), s and s['at'])
        trip(MORNING); check('home', home(25))
        trip(TICK); s = does('Joy'); check('a tick', s and s['at'][1] == int(s['places']['Widget(Todo)'][1]), s and s['at']); d.photo(out(), 'out-joy'); check('home by himself', home(25))
        # the widget he is on is covered by a window of a program
        trip(RAIN); s = does('Rain'); check('rain', s, s and s['at']); d.photo(out(), 'out-rain')
        check('home again', home(40))
        # on his way, there and back: he sets off for one reason once a minute, and strolls once in five
        time.sleep(62); walks = []
        for go in (MUSIC, TICK):
            trip(go)
            if until(out, 6): walks.append(spend(pi, 1.6))
            if go == MUSIC: does('Dance'); trip(NO_MUSIC); walks.append(spend(pi, 1.6))
            home(30)
        walk = sum(w[0] for w in walks) / max(len(walks), 1); check('ways', len(walks) == 3 and min(w[1] for w in walks) > 20, ', '.join(f'{w[1]:.0f}' for w in walks) + ' pictures a second')
        for n in range(12): trip([CLICK, WALK, TIMER, MUSIC, NO_MUSIC, TICK][n % 6]); time.sleep(.45)
        trip(NO_MUSIC); check('after a flood of news he is home', home(40)); time.sleep(3); e = mem(pi)
        trip(NIGHT); does('Sleep'); check('quits while he is out', d.end(pi), 'by itself'); pi = None
        log = os.path.join(m.DATA, 'tuck.log'); check('log', not os.path.exists(log) or 'broke' not in open(log, encoding='utf-8').read() and 'Tuck out' not in open(log, encoding='utf-8').read(), 'nothing broke')
        print(f'at home {home_cpu:.2f} %, on his way {walk:.2f} %, dancing {busy:.2f} %, asleep {asleep:.2f} % of one core\nmemory {a:.1f} MB before, {b:.1f} MB at most while out (+{b - a:.1f}), {e:.1f} MB home again')
        check('under 4 MB more', b - a < 4, f'{b - a:.1f} MB')
    finally:
        if pi: d.end(pi)
    print(sum(d.out), 'of', len(d.out), 'passed'); return all(d.out)

if __name__ == '__main__':
    d.PICS = sys.argv[2]; os.makedirs(d.PICS, exist_ok=True)
    was = u.GetThreadDesktop(k.GetCurrentThreadId()); desk = u.CreateDesktopW(DESK, None, None, 0, 0x10000000, None)
    if not desk or not u.SetThreadDesktop(desk): raise C.WinError(C.get_last_error())
    try: ok = main(sys.argv[1], float(sys.argv[3]) if len(sys.argv) > 3 else 20)
    finally: u.SetThreadDesktop(was); u.CloseDesktop(desk)
    sys.exit(not ok)
