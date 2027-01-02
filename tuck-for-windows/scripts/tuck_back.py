"""Back to the Tuck from before: python tuck_back.py <backup folder>. The folder holds what was there before an installation: the program, its data,
the guard, the shortcut, starting with Windows, the entry in Windows' list of apps, Claude Code's hooks and the taskbar, all as they
were. It may be run twice, and after it was cut short. The newer data is kept beside the old, nothing of his is deleted for good.
`python tuck_back.py --watch <process id> <backup folder>` waits for the installing program and, if that ends unfinished, asks him.
Nothing goes back in silence (31 Dec 2026): `ask` says why, and without a Yes everything stays as it is."""
import ctypes as C, json, os, shutil, subprocess, sys, time, winreg
from ctypes import wintypes as W
u, k, s32 = C.WinDLL('user32'), C.WinDLL('kernel32'), C.WinDLL('shell32')
u.FindWindowW.restype = k.OpenProcess.restype = C.c_void_p
u.PostMessageW.argtypes = [C.c_void_p, C.c_uint, C.c_size_t, C.c_ssize_t]
u.GetWindowThreadProcessId.argtypes = [C.c_void_p, C.c_void_p]; k.WaitForSingleObject.argtypes = [C.c_void_p, W.DWORD]; k.TerminateProcess.argtypes = [C.c_void_p, W.UINT]
u.ShowWindowAsync.argtypes = [C.c_void_p, C.c_int]; u.IsWindowVisible.argtypes = [C.c_void_p]
class ABD(C.Structure): _fields_ = [('cb', W.DWORD), ('h', W.HWND), ('m', W.UINT), ('e', W.UINT), ('r', W.RECT), ('l', W.LPARAM)]
s32.SHAppBarMessage.argtypes = [W.DWORD, C.c_void_p]; s32.SHAppBarMessage.restype = C.c_size_t
# its own test runs in other folders, with a copy beside the installed one
TRY = bool(os.environ.get('TUCK_BESIDE'))
CLASS, NAME = ('TuckIslandBeside', 'TuckTry') if TRY else ('TuckIsland', 'Tuck')
LOCAL, ROAMING = os.environ['LOCALAPPDATA'], os.environ['APPDATA']
PROGRAM, GUARD, DATA = os.path.join(LOCAL, 'Programs', 'Tuck'), os.path.join(LOCAL, 'Tuck'), os.path.join(ROAMING, 'Tuck')
LINK = os.path.join(ROAMING, r'Microsoft\Windows\Start Menu\Programs\Tuck.lnk')
CLAUDE = os.path.join(os.environ.get('CLAUDE_CONFIG_DIR') or os.path.join(os.environ['USERPROFILE'], '.claude'), 'settings.json')
UNINSTALL, RUN = 'Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\' + NAME, r'Software\Microsoft\Windows\CurrentVersion\Run'
APPROVED, HKCU = r'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run', winreg.HKEY_CURRENT_USER
PAIRS = (('program', PROGRAM), ('data', DATA), ('guard', GUARD))
def desktop():
    if TRY: return os.environ['TUCK_TRY_DESKTOP']
    return subprocess.run(['powershell', '-NoProfile', '-Command', "[Environment]::GetFolderPath('Desktop')"], capture_output=True, text=True).stdout.strip()
def how_to(): return os.path.join(desktop(), 'How to go back.txt')

def bar(to=None):
    d = ABD(); d.cb = C.sizeof(ABD)
    if to is not None: d.l = to; s32.SHAppBarMessage(10, C.byref(d))
    return s32.SHAppBarMessage(4, C.byref(d)) & 1
def bars():
    r = []
    def each(h, _):
        b = C.create_unicode_buffer(40); u.GetClassNameW(C.c_void_p(h), b, 40)
        if b.value in ('Shell_TrayWnd', 'Shell_SecondaryTrayWnd'): r.append(C.c_void_p(h))
        return True
    u.EnumWindows(C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)(each), None); return r
class PE(C.Structure): _fields_ = [('n', W.DWORD), ('u', W.DWORD), ('pid', W.DWORD), ('heap', C.c_size_t), ('m', W.DWORD), ('t', W.DWORD), ('parent', W.DWORD), ('pri', C.c_long), ('f', W.DWORD), ('exe', C.c_wchar * 260)]
def shell_runs():
    """Explorer has its taskbar, or at least runs for this user."""
    if u.FindWindowW('Shell_TrayWnd', None): return True
    k.CreateToolhelp32Snapshot.restype = C.c_void_p; k.Process32FirstW.argtypes = k.Process32NextW.argtypes = [C.c_void_p, C.c_void_p]; k.CloseHandle.argtypes = [C.c_void_p]
    own, other = W.DWORD(), W.DWORD(); k.ProcessIdToSessionId(os.getpid(), C.byref(own)); q = k.CreateToolhelp32Snapshot(2, 0); e = PE(); e.n = C.sizeof(PE); found = False; more = k.Process32FirstW(q, C.byref(e))
    while more and not found: found = e.exe.lower() == 'explorer.exe' and bool(k.ProcessIdToSessionId(e.pid, C.byref(other))) and other.value == own.value; more = k.Process32NextW(q, C.byref(e))
    k.CloseHandle(q); return found
def start_shell():
    """Explorer, with none of the tests' variables. Started while one runs it would open a folder: asked first."""
    if not shell_runs(): subprocess.Popen([os.path.join(os.environ.get('SystemRoot', r'C:\Windows'), 'explorer.exe')], env={a: b for a, b in os.environ.items() if not a.startswith(('TUCK_', 'KEEPER_'))}, creationflags=0x8 | 0x200, close_fds=True)
def taskbar(hides):
    """Without Explorer nobody hears this: on 31 Dec 2026 it was lost that way. So Explorer comes first, and it is asked whether it was done."""
    if not TRY:
        for _ in range(40):
            if shell_runs(): break
            time.sleep(.25)
        else: start_shell()
    for _ in range(160):
        if bar() != hides: bar(hides)
        if bar() == hides and (bars() or TRY): break
        time.sleep(.25)
    else: print('The taskbar does not take its setting: Windows Settings, Personalisation, Taskbar, "Automatically hide".'); return False
    [u.ShowWindowAsync(h, 8) for h in bars() if not u.IsWindowVisible(h)]; return True
def close(force=False):
    """The running Tuck, by its own window, as the installer does it. `force`: one that hangs is ended; its guard cleans up."""
    h = u.FindWindowW(CLASS, None)
    if not h: return True
    p = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(p)); q = k.OpenProcess(0x100001, False, p.value); u.PostMessageW(h, 0x10, 0, 0)
    if q and k.WaitForSingleObject(q, 20000) == 0: return True
    return bool(force and q and k.TerminateProcess(q, 1) and k.WaitForSingleObject(q, 5000) == 0)
def start():
    exe = os.path.join(PROGRAM, 'tuck.exe')
    if u.FindWindowW(CLASS, None): return True
    if not os.path.exists(exe): return False
    env = dict(os.environ) if TRY else {a: b for a, b in os.environ.items() if not a.startswith('TUCK_')}
    # his own is started by Explorer, as by a click: a child of this program would end with the session that started it (1 Jan 2027, 00:53)
    if not TRY and u.FindWindowW('Shell_TrayWnd', None): subprocess.Popen([os.path.join(os.environ.get('SystemRoot', r'C:\Windows'), 'explorer.exe'), exe], env=env, creationflags=0x8 | 0x200, close_fds=True)
    else: subprocess.Popen([exe], env=env, creationflags=0x8 | 0x200, close_fds=True)
    for _ in range(80):
        if u.FindWindowW(CLASS, None): return True
        time.sleep(.25)
    return False

# ---- the registry
def value(path, name):
    try:
        with winreg.OpenKey(HKCU, path) as key: v, t = winreg.QueryValueEx(key, name); return [v.hex() if isinstance(v, bytes) else v, t]
    except OSError: return None
def put_value(path, name, old):
    with winreg.CreateKey(HKCU, path) as key:
        if old is not None: winreg.SetValueEx(key, name, 0, old[1], bytes.fromhex(old[0]) if old[1] == winreg.REG_BINARY else old[0])
        else:
            try: winreg.DeleteValue(key, name)
            except FileNotFoundError: pass
def entry():
    try:
        with winreg.OpenKey(HKCU, UNINSTALL) as key: return {n: [v, t] for n, v, t in (winreg.EnumValue(key, i) for i in range(winreg.QueryInfoKey(key)[1]))}
    except OSError: return None
def put_entry(old):
    now = entry()
    if now == old: return
    if old is None: winreg.DeleteKey(HKCU, UNINSTALL); return
    with winreg.CreateKey(HKCU, UNINSTALL) as key:
        for n in now or {}:
            if n not in old: winreg.DeleteValue(key, n)
        for n, (v, t) in old.items(): winreg.SetValueEx(key, n, 0, t, v)

# ---- Claude Code's settings: only Tuck's own hooks are looked at, everything else in the file is his
def ours(h): return isinstance(h, dict) and os.path.basename(str(h.get('command', '')).strip('"').lower()).startswith('tuck')
def hooks():
    """Tuck's hooks by event, each with the group it stands in. None: there is no such file, or it cannot be read."""
    try: c = json.load(open(CLAUDE, encoding='utf-8-sig'))
    except (OSError, ValueError): return None
    return {e: [{**g, 'hooks': [h for h in g['hooks'] if ours(h)]} for g in l if isinstance(g, dict) and any(map(ours, g.get('hooks') or []))] for e, l in (c.get('hooks') or {}).items() if isinstance(l, list)} | {}
def without(c):
    """The settings with Tuck's hooks taken out, and the lists that are empty because of it."""
    c = json.loads(json.dumps(c)); all_ = c.get('hooks')
    if not isinstance(all_, dict): return c
    for e in list(all_):
        if not isinstance(all_[e], list): continue
        kept = [({**g, 'hooks': [h for h in g['hooks'] if not ours(h)]} if isinstance(g, dict) and g.get('hooks') else g) for g in all_[e]]
        kept = [g for g, was in zip(kept, all_[e]) if g == was or g.get('hooks')]
        if kept != all_[e]: all_[e] = kept
        if all_[e] == []: del all_[e]
    if not all_: del c['hooks']
    return c
def put_hooks(old, file=None):
    """`old`: Tuck's hooks as they were. `file`: the settings as they were; when nobody else changed them since, exactly those."""
    now = hooks(); some = lambda x: {e: g for e, g in (x or {}).items() if g}
    if now is None or old is None or some(now) == some(old): return
    raw = open(CLAUDE, 'rb').read(); c = json.loads(raw.decode('utf-8-sig')); new = None
    if file and os.path.exists(file):
        was = open(file, 'rb').read()
        if without(json.loads(was.decode('utf-8-sig'))) == without(c): new = was
    if new is None:
        c = without(c)
        for e, groups in some(old).items(): c.setdefault('hooks', {}).setdefault(e, []).extend(groups)
        new = (json.dumps(c, ensure_ascii=False, indent=2) + chr(10)).encode('utf-8')
    with open(CLAUDE + '.before-going-back', 'wb') as f: f.write(raw)
    with open(CLAUDE + '.new', 'wb') as f: f.write(new); f.flush(); os.fsync(f.fileno())
    if open(CLAUDE, 'rb').read() == raw: os.replace(CLAUDE + '.new', CLAUDE)

def ask(why, backup):
    """True only when he says Yes. No answer in ten minutes is a No, and is written down."""
    text = why + '\n\nGo back to the Tuck from before? Your newer settings are kept beside it.\n\nNo leaves everything as it is now. Later: python "%s" "%s"' % (os.path.join(backup, 'tuck_back.py'), backup)
    # tests answer in advance; nothing appears then
    said = os.environ.get('TUCK_TRY_ANSWER'); yes = said == 'yes' if said else u.MessageBoxTimeoutW(None, text, 'Tuck', 0x4 | 0x20 | 0x100 | 0x40000, 0, 600000) == 6
    with open(os.path.join(backup, 'report.txt'), 'a', encoding='utf-8') as f: f.write(time.strftime('%H:%M:%S ') + 'asked: ' + why.replace('\n', ' ') + (' He said yes: going back' if yes else ' No yes: nothing was changed') + '\n')
    return yes

# ---- taking it down and putting it back
def capture(to, step=lambda name: None):
    """Everything an installation touches. `about.json` comes last: without it nothing has been changed yet."""
    os.makedirs(to, exist_ok=True); have = {}
    for name, place in PAIRS:
        have[name] = os.path.isdir(place)
        if have[name]: shutil.copytree(place, os.path.join(to, name), dirs_exist_ok=True)
        step('copy ' + name)
    have['link'] = os.path.exists(LINK)
    if have['link']: shutil.copy2(LINK, os.path.join(to, 'Tuck.lnk'))
    if os.path.exists(CLAUDE): shutil.copy2(CLAUDE, os.path.join(to, 'claude-settings.json'))
    about = {'have': have, 'uninstall': entry(), 'run': value(RUN, NAME), 'approved': value(APPROVED, NAME), 'hooks': hooks(), 'taskbar': bar(), 'note': os.path.exists(how_to())}
    with open(os.path.join(to, 'about.new'), 'w', encoding='utf-8') as f: json.dump(about, f); f.flush(); os.fsync(f.fileno())
    os.replace(os.path.join(to, 'about.new'), os.path.join(to, 'about.json'))
def patient(f, tries=40):
    """A program that just ended may hold its file a moment longer."""
    for i in range(tries):
        try: return f()
        except OSError:
            if i == tries - 1: raise
            time.sleep(.25)
def mirror(old, place):
    """`place` as `old`: what is not in there goes."""
    os.makedirs(place, exist_ok=True)
    for n in os.listdir(place):
        if not os.path.exists(os.path.join(old, n)): p = os.path.join(place, n); patient(lambda: shutil.rmtree(p) if os.path.isdir(p) else os.remove(p))
    for n in os.listdir(old):
        a, b = os.path.join(old, n), os.path.join(place, n)
        if os.path.isdir(a): mirror(a, b)
        else: patient(lambda: (shutil.copy2(a, b + '.old'), os.replace(b + '.old', b)))
def main(backup):
    f = os.path.join(backup, 'about.json')
    if not os.path.exists(f): print('The backup was not finished, so nothing had been changed.'); return start()
    about = json.load(open(f, encoding='utf-8')); have = about['have']
    if not close(force=True): raise RuntimeError('Tuck does not close: end tuck.exe in the Task Manager, then run this again')
    # its guard gives back the taskbar and the microphone; asked once more, in case that was lost too
    guard = os.path.join(GUARD, 'tuck-guard.exe')
    for _ in range(24):
        if not any(os.path.exists(p) for p in (os.path.join(GUARD, 'taskbar.before'), os.path.join(DATA, 'mic-undo.json'), os.path.join(DATA, 'call-undo.json'))): break
        time.sleep(.25)
    else:
        if os.path.exists(guard):
            try: subprocess.run([guard, '--tuck-put-back'], timeout=45, creationflags=0x08000000)
            except (OSError, subprocess.TimeoutExpired) as e: print('the guard did not answer:', e)
    time.sleep(1)
    if have['program']: mirror(os.path.join(backup, 'program'), PROGRAM)
    elif os.path.isdir(PROGRAM): patient(lambda: shutil.rmtree(PROGRAM))
    kept = None
    if os.path.isdir(DATA): kept = DATA + '-from-newer-version-' + time.strftime('%Y%m%d-%H%M%S'); patient(lambda: os.rename(DATA, kept))
    if have['data']: shutil.copytree(os.path.join(backup, 'data'), DATA + '.back', dirs_exist_ok=True); os.rename(DATA + '.back', DATA)
    taskbar(about['taskbar'])
    if have['guard']: mirror(os.path.join(backup, 'guard'), GUARD)
    elif os.path.isdir(GUARD): patient(lambda: shutil.rmtree(GUARD))
    if have['link']: os.makedirs(os.path.dirname(LINK), exist_ok=True); shutil.copy2(os.path.join(backup, 'Tuck.lnk'), LINK)
    elif os.path.exists(LINK): os.remove(LINK)
    put_entry(about['uninstall']); put_value(RUN, NAME, about['run']); put_value(APPROVED, NAME, about['approved']); put_hooks(about['hooks'], os.path.join(backup, 'claude-settings.json'))
    if not about['note'] and os.path.exists(how_to()): os.remove(how_to())
    done = start(); print('The Tuck from before', 'runs again.' if done else 'is back, but did not start: open it from the Start menu.', f'The newer data is in {kept}' if kept else ''); return done
def watch(pid, backup):
    q = k.OpenProcess(0x100000, False, int(pid))
    if q: k.WaitForSingleObject(q, 0xffffffff)
    if os.path.exists(os.path.join(backup, 'done')): return True
    if not ask('Installing a new Tuck was cut off half way.', backup): open(os.path.join(backup, 'done'), 'w').write('left'); return False
    ok = main(backup); open(os.path.join(backup, 'done'), 'w').write('back'); return ok
if __name__ == '__main__': sys.exit(0 if (watch(*sys.argv[2:]) if sys.argv[1] == '--watch' else main(sys.argv[1])) else 1)
