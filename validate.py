"""Luma VM acceptance suite. Serialized by design. No existing user volume attached."""
from pathlib import Path
import subprocess as sp, sys, os, hashlib
from PIL import Image
os.chdir(Path(__file__).resolve().parent)
report=Path('reports')
def run(cmd,timeout=65):
    print(cmd, flush=True)
    try:
        r=sp.run([sys.executable,'-B',*cmd.split()],timeout=timeout,capture_output=True,text=True)
    except sp.TimeoutExpired:
        if os.getenv('GITHUB_ACTIONS'):
            print(f'::error::{cmd} exceeded {timeout}s')
        raise
    if r.returncode:
        print(r.stdout,r.stderr)
        if os.getenv('GITHUB_ACTIONS'):
            print(f'::error::{cmd} exited with {r.returncode}')
            # Preserve useful diagnostics in the public check summary even
            # when the full runner console requires an authenticated session.
            detail = ' '.join(r.stderr.splitlines()[-8:])[-480:]
            if detail:
                print('::error::'+detail.replace('%','%25'))
        raise SystemExit(r.returncode)
    return r.stdout
def check(name,flags):
    output=run('vm.py '+flags,120)
    (report/(name+'.log')).write_text(output)
    print('  '+output.splitlines()[0],flush=True)
print(run('build.py',240),run('verify.py'))
for flavor in ('fault','isolation'):
    run('build.py '+flavor,240)
    check(flavor,flavor)
for suite in ('elf_posix_test', 'smp_ring3_test', 'fs_v2_test', 'desktop_parity_test', 'file_preview_test', 'palette_test'):
    result = run(suite + '.py', 240)
    (report / (suite + '.log')).write_text(result, encoding='utf-8')
    print(result.splitlines()[-1], flush=True)
check('panels','panels')
check('idle','idle')
for name,flags in [('desktop-96','small test'),('q35','q35 test'),('smp','smp test')]:
    check(name,flags)
for name in ['desktop','shell','calc','words','movie','network']:
    Image.open('out/'+name+'.ppm').save(report/(name+'.png'))
print(run('storage_test.py',120))
for name in ['record','recover','remount']:
    (report/(name+'.log')).write_bytes(Path('out/'+name+'.log').read_bytes())
print(run('lifecycle_test.py',150))
print(run('recovery_test.py',270))
print(run('net_test.py',90))
print(run('writer_e2e_test.py',120))
print(run('bench.py',180)[-200:])
(report/'final.csv').write_bytes(Path('out/bench.csv').read_bytes())
(report/'validated.sha256').write_text(hashlib.sha256(Path('out/Luma-0.3.iso').read_bytes()).hexdigest()+'  Luma-0.3.iso\n')


