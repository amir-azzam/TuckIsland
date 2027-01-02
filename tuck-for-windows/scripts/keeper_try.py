"""Tries `keeper.py` without touching anything of his: python scripts/keeper_try.py
The processes, the waiting and the killing are real; Explorer, the taskbars and Tuck are a file. Each round takes everything away and
then ends in another way. The last ones ask that no script goes round it."""
import json, os, re, subprocess, sys, tempfile, time
HERE = os.path.dirname(os.path.abspath(__file__))
class Paper:
    """A system that is only a file."""
    def __init__(s, f): s.f = f
    def g(s, n):
        for _ in range(50):
            try: return json.load(open(s.f))[n]
            except (OSError, ValueError): time.sleep(.02)
    def p(s, **v):
        for _ in range(50):
            try:
                d = json.load(open(s.f)); d.update(v); t = '%s.%d' % (s.f, os.getpid()); json.dump(d, open(t, 'w')); os.replace(t, s.f); return
            except (OSError, ValueError): time.sleep(.02)
        raise RuntimeError('paper')
    away = property(lambda s: s.g('away'))
    def explorer(s): return s.g('explorer')
    # as the real one: it comes with what Windows has on disk
    def start_explorer(s): s.p(explorer=True, bars=[True, True], starts=s.g('starts') + 1)
    def end_explorer(s): s.p(explorer=False, bars=[])
    def hides(s): return s.g('hides')
    def set_hides(s, on):
        if s.explorer(): s.p(hides=on)      # without Explorer nobody hears it
    def bars(s): return s.g('bars')
    def show_bars(s): s.p(bars=[True] * len(s.bars()))
    def tuck(s): return s.g('tuck')
    def start_tuck(s): s.p(tuck=True)
    def note(s): return s.g('note')
    def front(s): return 0
    def give_front(s, h): pass
    def close_copies(s): s.p(copy=False)
    def charmap(s): return s.g('charmap')
    def close_charmap(s): s.p(charmap=False)

def takes(how):
    """In a process of its own: a test that takes everything and ends in this way."""
    import keeper as K
    s = K.system()
    with K.Kept(3 if how == 'hangs' else 60):
        s.set_hides(1); s.p(bars=[False, False], copy=True, charmap=True, tuck=False)
        if how == 'only explorer': s.set_hides(0); s.p(bars=[True, True], tuck=True); s.end_explorer(); time.sleep(60)
        s.end_explorer()
        if how == 'killed': os._exit(9)
        if how == 'breaks': raise RuntimeError('on purpose')
        if how in ('hangs', 'from outside'): time.sleep(60)
    print('through')
def main():
    d = tempfile.mkdtemp(prefix='tuck-keeper-try-'); f = os.path.join(d, 'world.json'); out = []
    env = {**os.environ, 'KEEPER_TRY': f, 'KEEPER_PATIENCE': '1'}
    def check(n, ok, why=''): out.append(bool(ok)); print(('PASS ' if ok else 'FAIL ') + n + ': ' + str(why), flush=True)
    whole = {'explorer': True, 'hides': 0, 'bars': [True, True], 'tuck': True, 'note': None, 'charmap': False, 'copy': False}
    for how in ('killed', 'breaks', 'ends', 'hangs', 'from outside', 'only explorer'):
        json.dump({**whole, 'away': True, 'starts': 0}, open(f, 'w')); p = subprocess.Popen([sys.executable, __file__, '--takes', how], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        s = Paper(f)
        if how == 'from outside':
            while s.explorer(): time.sleep(.05)
            time.sleep(.3); p.kill()
        t = time.time(); same = lambda: all(s.g(n) == v for n, v in whole.items() if how != 'only explorer' or n in ('explorer', 'hides', 'bars'))
        if how == 'only explorer':
            while s.explorer(): time.sleep(.05)
            t = time.time()
        time.sleep(.5)
        while not same() and time.time() - t < 30: time.sleep(.1)
        took = time.time() - t
        if how != 'only explorer':
            try: p.wait(10)
            except subprocess.TimeoutExpired: pass
        alive = p.poll() is None; check(how, same() and s.g('starts') == 1 and alive == (how == 'only explorer'), f'all as before after {took:.1f} s' + (', while the test goes on' if alive else '') if same() else open(f).read())
        if alive: p.kill()
        p.wait(); time.sleep(1)
    # Explorer is ended only when he is away, and never without somebody waiting
    code = "import sys; sys.path.insert(0, %r); import keeper as K\ntry: K.explorer_anew(); print('went')\nexcept RuntimeError: print('refused')\nwith K.Kept(30): print(K.explorer_anew())" % HERE
    for is_away, want in ((False, 'None'), (True, 'True')):
        json.dump({**whole, 'away': is_away, 'starts': 0}, open(f, 'w')); r = subprocess.run([sys.executable, '-c', code], env=env, capture_output=True, text=True).stdout.split('\n')
        check('Explorer ' + ('away' if is_away else 'at the PC'), r[0] == 'refused' and want in r and Paper(f).g('starts') == int(is_away), r)
    json.dump({**whole, 'explorer': False, 'bars': [], 'away': True, 'starts': 0}, open(f, 'w'))
    r = subprocess.run([sys.executable, '-c', "import sys; sys.path.insert(0, %r); import keeper as K\nwith K.Kept(5): print('ran')" % HERE], env=env, capture_output=True, text=True); check('no test without Explorer', 'ran' not in r.stdout)
    # ---- no script goes round it
    bad = []
    for n in sorted(os.listdir(HERE)):
        if not n.endswith('.py') or n in ('keeper.py', 'keeper_try.py'): continue
        t = open(os.path.join(HERE, n), encoding='utf-8').read()
        if re.search(r'taskkill|explorer\.exe.*(kill|Terminate)', t, re.I): bad.append(n + ' ends Explorer itself')
        if re.search(r'\bbackdrop\(\)|tk\.Tk\(\)|hide_taskbar=True', t) and 'keeper' not in t: bad.append(n + ' takes the screen without it')
    check('every script', not bad, bad or 'uses it')
    print(sum(out), 'of', len(out), 'passed'); return all(out)
if __name__ == '__main__':
    if sys.argv[1:2] == ['--takes']: sys.path.insert(0, HERE); takes(sys.argv[2])
    else: sys.exit(0 if main() else 1)
