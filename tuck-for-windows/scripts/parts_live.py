"""The notch and the widgets with a hand, on an unlocked, unused PC: python scripts/parts_live.py <tuck.exe> <folder for pictures>
A copy beside the installed Tuck, whose own island lies under it at the top. Nothing is recorded, no call is made."""
import sys, os, json, time
from try_dock import *
import dock_clicks as D, keeper
from PIL import ImageGrab
check = D.check
EACH = C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)
def state():
    if os.path.exists(STATE): os.remove(STATE)
    u.PostMessageW(island(), 0x8009, 7, 0)
    def read():
        try: return json.load(open(STATE, encoding='utf-8'))
        except Exception: return None
    return until(read, 4) or {}
def order():
    """Every window, the uppermost first."""
    r = []; u.EnumWindows(EACH(lambda h, _: r.append(h) or True), None); return r
def widgets(): return [h for h in order() if D.cls(C.c_void_p(h)) == 'TuckWidget' and u.IsWindowVisible(h)]

@keeper.kept(180)
def main(exe, pics):
    os.makedirs(pics, exist_ok=True); n0 = len(D.out); was = bar(); root, w, h = D.backdrop(); hand = D.Hand(root)
    def shot(name): root.update(); ImageGrab.grab((0, 0, w, h)).save(os.path.join(pics, name + '.png'))
    try:
        start(exe, 'top'); hand.rest(4)
        for x in (island(), dock()): u.SetWindowPos(C.c_void_p(x), C.c_void_p(-1), 0, 0, 0, 0, 0x13)
        hand.to(w // 2, h // 2); hand.rest(1)
        s = state(); check('notch', s.get('mode') == 'Folded' and s['shape'][1] == 0, s.get('shape')); shot('notch')
        ws = widgets(); check('widgets', len(ws) == 2, len(ws))
        # they lie at the bottom, under every program
        o = order(); programs = [o.index(x) for x in D.windows('chrome.exe') + D.windows('slack.exe') if x in o and not u.IsIconic(x)]
        check('under the windows', all(o.index(x) > max(programs, default=-1) for x in ws if x in o), 'below his programs')
        r = W.RECT(); u.GetWindowRect(island(), C.byref(r)); k = (r.right - r.left) / 760; x, y = r.left + (s['shape'][0] + 30) * k, r.top + 8 * k
        hand.to(x, y); hand.rest(.2); hand.to(x + 2, y); a = hand.wait(lambda: str(state().get('mode')).startswith('Open'), 3); hand.rest(.6); shot('notch-open')
        hand.to(w // 2, h // 2); b = hand.wait(lambda: state().get('mode') == 'Folded', 4); check('opens and folds', a and b, f'opens {a}, folds {b}')
        # a mouse on its way across does not open it
        for i in range(12): hand.to(w * i / 11, y); time.sleep(.008)
        hand.to(w // 2, h // 2); hand.rest(.5); check('not in passing', state().get('mode') == 'Folded')
    except KeyboardInterrupt as e: check('not disturbed', False, e)
    finally: stop(); until(lambda: bar() == was, 5); root.destroy()
    got = D.out[n0:]; print(sum(o[1] for o in got), 'of', len(got), 'passed', flush=True); return all(o[1] for o in got)
if __name__ == '__main__': sys.exit(0 if main(*sys.argv[1:]) else 1)
