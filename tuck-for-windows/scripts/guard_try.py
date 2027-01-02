"""Nobody stays muted, whatever ends Tuck: python scripts/guard_try.py <tuck.exe> <check_mic.exe>
A copy on the unseen desktop mutes the real microphone for a few seconds at a time, as its button does. Not while a program uses it."""
import os, subprocess, sys, time
import ctypes as C
from ctypes import wintypes as W
import measure_unseen as M, dock_unseen as X
from dock_unseen import check, until, state
NOTE = os.path.join(M.DATA, 'mic-undo.json')
K = C.WinDLL('kernel32'); K.OpenProcess.restype = C.c_void_p; K.QueryFullProcessImageNameW.argtypes = [C.c_void_p, W.DWORD, C.c_wchar_p, C.POINTER(W.DWORD)]; K.TerminateProcess.argtypes = [C.c_void_p, W.UINT]; K.CloseHandle.argtypes = [C.c_void_p]
def programs(folder):
    """The running programs from this folder: process id and path."""
    ids, n = (W.DWORD * 8192)(), W.DWORD(); C.WinDLL('psapi').EnumProcesses(ids, C.sizeof(ids), C.byref(n)); r = []
    for p in ids[:n.value // 4]:
        h = K.OpenProcess(0x1000, False, p)
        if not h: continue
        b, l = C.create_unicode_buffer(1024), W.DWORD(1024)
        if K.QueryFullProcessImageNameW(h, 0, b, C.byref(l)) and os.path.normcase(b.value).startswith(os.path.normcase(folder)): r.append(p)
        K.CloseHandle(h)
    return r
def kill(p): h = K.OpenProcess(1, False, p); K.TerminateProcess(h, 1); K.CloseHandle(h)
def guards(): return programs(M.GUARD)
def main(exe, ask):
    mic = lambda: subprocess.run([ask], capture_output=True, text=True).stdout.strip()
    if mic() != 'heard': print('not run: the microphone is muted already, or there is none'); return False
    say = lambda part: M.u.PostMessageW(X.island(), 0x8009, 10, part)
    def on():
        pi = X.start(exe); time.sleep(4); until(guards, 8); return pi
    def mute():
        say(20); return until(lambda: mic() == 'muted' and os.path.exists(NOTE), 5)
    pi = on()
    try:
        if state().get('mic_users'): print('not run: a program uses the microphone'); return False
        check('its button mutes', mute(), 'and that is on disk'); say(21); check('and unmutes', until(lambda: mic() == 'heard' and not os.path.exists(NOTE), 5))
        mute(); X.end(pi); check('quit', until(lambda: mic() == 'heard' and not os.path.exists(NOTE), 5))
        pi = on(); a = mute(); M.k.TerminateProcess(pi.p, 1); t = time.time(); check('killed', a and until(lambda: mic() == 'heard' and not os.path.exists(NOTE), 10), f'heard again after {time.time() - t:.1f} s, by the guard')
        # a power cut takes both at once
        pi = on(); a = mute(); g = guards(); [kill(p) for p in g]; M.k.TerminateProcess(pi.p, 1); time.sleep(3); still = mic() == 'muted'
        pi = on(); check('both killed', a and g and still and until(lambda: mic() == 'heard' and not os.path.exists(NOTE), 10), 'heard again at the next start')
        a = mute(); g = guards(); [kill(p) for p in g]; M.k.TerminateProcess(pi.p, 1); time.sleep(2); still = mic() == 'muted'
        subprocess.run([os.path.join(M.GUARD, 'tuck-guard.exe'), '--tuck-put-back'], env=M.ENV, timeout=40); check('put back by hand', a and still and mic() == 'heard', 'the guard program alone')
        # Tuck and guard lost, then he takes Tuck away: the uninstaller alone, in folders and registry names of its own
        pi = on(); a = mute(); g = guards(); [kill(p) for p in g]; M.k.TerminateProcess(pi.p, 1); time.sleep(2); still = mic() == 'muted'
        own = {n: os.path.join(M.HOME, 'gone', n) for n in ('LOCALAPPDATA', 'APPDATA', 'CLAUDE_CONFIG_DIR')}; [os.makedirs(v, exist_ok=True) for v in own.values()]
        subprocess.run([exe, '--uninstall', '--quiet'], env={**M.ENV, **own}, timeout=60); check('uninstalled while muted', a and g and still and mic() == 'heard', 'the uninstaller gave it back')
        # the guard is lost and Tuck lives: there is another one, and it does the work
        pi = on(); a = mute(); old = guards(); [kill(p) for p in old]; new = until(lambda: [p for p in guards() if p not in old], 15); M.k.TerminateProcess(pi.p, 1)
        check('guard killed first', a and old and new and until(lambda: mic() == 'heard', 10), 'the next guard gave it back')
    finally:
        X.end(pi); time.sleep(1)
        if mic() != 'heard': subprocess.run([os.path.join(M.GUARD, 'tuck-guard.exe'), '--tuck-put-back'], env=M.ENV, timeout=40); print('at the end the microphone was', mic())
    print(sum(X.out), 'of', len(X.out), 'passed'); return all(X.out)
if __name__ == '__main__':
    exe, ask = map(os.path.abspath, sys.argv[1:3])
    with M.Unseen(): ok = main(exe, ask)
    sys.exit(0 if ok else 1)
