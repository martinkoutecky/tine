#!/usr/bin/env python3
"""outside.qnt: its properties hold over random runs, and each mutant breaks them.

Quint as in run.py. SAMPLES (default 20000) runs of 30 steps on the model; a mutant gets as many.
"""
from concurrent.futures import ThreadPoolExecutor
import os, re, subprocess
import run

SAMPLES = os.environ.get('SAMPLES', '20000')
MUTANTS = ['NoWait', 'LateBefore', 'KeepsRemoved', 'NeverAsks', 'Overwrites', 'NoRecord']


def check(case):
    mutant, invariant = case
    text = (run.ROOT / 'outside.qnt').read_text().replace('MUTANT: str = "none"', f'MUTANT: str = "{mutant}"')
    file = run.OUT / 'gen' / f'outside-{mutant}.qnt'
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text)
    out = subprocess.run([run.Q, 'run', str(file), '--main', 'outside', '--backend', 'typescript', '--invariant',
                          invariant, '--max-samples', SAMPLES, '--max-steps', '30'],
                         capture_output=True, text=True, env=run._env()).stdout
    assert '[ok]' in out or '[violation]' in out, out
    bad = re.findall(r'bad: Set\((.*?)\)', out)
    return mutant, invariant, '[violation]' in out, bad[-1:] or ['']


cases = [('none', 'safe'), ('none', 'wAsks'), ('none', 'wJoined')] + [(m, 'safe') for m in MUTANTS]
with ThreadPoolExecutor(4) as pool:
    for mutant, invariant, broken, bad in pool.map(check, cases):
        print(f'{mutant}/{invariant}: {"violated " + bad[0] if broken else "holds"}', flush=True)
        assert broken == ((mutant, invariant) != ('none', 'safe'))
