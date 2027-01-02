"""Fails if a spec line has no result, or a result has no evidence. Usage: python scripts/check_spec.py"""
import json, os, re, sys
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
ids = [m for m in re.findall(r'^\| ([a-z]+) \|', open(os.path.join(root, 'SPEC.md'), encoding='utf-8').read(), re.M) if m != 'id']
p = os.path.join(root, 'results.json')
res = json.load(open(p, encoding='utf-8')) if os.path.exists(p) else {}
bad = [f'{i}: no result' for i in ids if i not in res]
bad += [f'{i}: not in the spec' for i in res if i not in ids]
bad += [f'{i}: needs a state and evidence' for i, r in res.items() if r.get('state') not in ('pass', 'fail', 'untested') or not r.get('evidence')]
n = lambda s: sum(r.get('state') == s for r in res.values())
print(f"{len(ids)} lines: {n('pass')} pass, {n('fail')} fail, {n('untested')} untested, {len(bad)} problems")
print('\n'.join(bad))
sys.exit(bool(bad or n('fail') or n('untested')))
