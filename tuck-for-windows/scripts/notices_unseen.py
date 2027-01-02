"""The list of notifications in the real program, on a desktop nobody sees: python scripts/notices_unseen.py <tuck.exe> <make_notice.exe>
Windows' list is one for the whole user, so the copy is told (TUCK_NOTICES_TRY) to see only nameless, wordless notices made after this
moment: his own are never in its list and cannot be cleared by it. How many he has is counted before and after. Ours have no popup and
no sound, and the installed Tuck passes them over. Clicks go in at the place of the button, as the mouse's do."""
import os, subprocess, sys, time, json
import measure_unseen as M, dock_unseen as X
from dock_unseen import u, check, until, state
from widgets_unseen import id_
PAGE = 'calendar apps home media notices'.split().index('notices')
def main(exe, make):
    M.ENV['TUCK_NOTICES_TRY'] = str(int(time.time()) - 1)
    new = lambda n: subprocess.run([make, 'show', str(n)], capture_output=True, text=True)
    count = lambda: int(subprocess.run([make, 'count'], capture_output=True, text=True).stdout.split()[0])
    listed = lambda: state().get('notices')
    def spots(): return {k: v for k, v in state().get('spots', [])}
    def press(r): u.PostMessageW(X.island(), 0x8009, 2, int(r[0] + r[2] / 2) | int(r[1] + r[3] / 2) << 16)
    def page(): u.PostMessageW(X.island(), 0x8009, 1, PAGE); time.sleep(1)
    def fold(): u.PostMessageW(X.island(), 0x8009, 6, 0); time.sleep(1)
    his = count(); json.dump({'hide_popups': False}, open(X.SET, 'w')); pi = X.start(exe)
    try:
        time.sleep(3); check('none of his is seen', listed() == 0, f'{his} in Windows, {listed()} here')
        new(5); check('new ones arrive', until(lambda: listed() == 5, 8), listed()); time.sleep(6); page(); s = state()
        xs = [r for k, r in s['spots'] if abs(r[2] - 24) < .1 and abs(r[3] - 24) < .1]; check('the x on a row', bool(xs), len(xs))
        press(sorted(xs, key=lambda r: r[1])[0]); check('takes one away', until(lambda: listed() == 4, 4) and until(lambda: count() == his + 4, 4), f'{listed()} here, {count() - his} of ours in Windows')
        page(); c = spots().get(id_('clear')); t = time.time(); press(c); check('Clear all', until(lambda: listed() == 0, 4), f'after {time.time() - t:.2f} s'); check('also in Windows, and only ours', until(lambda: count() == his, 5), f'{count()} left, {his} are his')
        time.sleep(33); check('still none after the next reading', listed() == 0, 'also after the reading every 30 s')
        new(2); check('new ones still arrive', until(lambda: listed() == 2, 8), listed()); time.sleep(6)
        X.end(pi); pi = X.start(exe); time.sleep(4); check('after a new start: only what was not cleared', listed() == 2, listed())
        page(); press(spots()[id_('clear')]); until(lambda: listed() == 0, 4); X.end(pi); pi = X.start(exe); time.sleep(4); check('cleared stays cleared after a new start', listed() == 0, listed())
        # Windows refuses, or forgets that it was asked: the note on disk is enough
        X.end(pi); new(1); time.sleep(1); ids = json.loads(subprocess.run([make, 'ours'], capture_output=True, text=True).stdout); f = os.path.join(M.DATA, 'cleared.json')
        json.dump(json.load(open(f)) + [{'id': i, 'at': at, 'cleared': int(time.time())} for i, at in ids], open(f, 'w')); pi = X.start(exe); time.sleep(4)
        check('one Windows keeps does not come back', len(ids) == 1 and listed() == 0 and count() == his + 1, f'{len(ids)} still in Windows, {listed()} here')
        check('quits', X.end(pi)); pi = None
    finally:
        if pi: X.end(pi)
        subprocess.run([make, 'away'], capture_output=True)
    check('his are all there', count() == his, f'{count()} of {his}')
    print(sum(X.out), 'of', len(X.out), 'passed'); return all(X.out)
if __name__ == '__main__':
    a = [os.path.abspath(x) for x in sys.argv[1:3]]
    with M.Unseen(): ok = main(*a)
    sys.exit(0 if ok else 1)
