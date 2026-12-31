"""Run serially to keep the VM budget at one emulated CPU."""
from pathlib import Path
import subprocess,sys,hashlib,platform
from statistics import median
import csv,os
os.chdir(Path(__file__).resolve().parent)
p=Path('out/bench.csv')
p.write_text('MiB,entry_ms,frame_ms,delta_ms,f3_ms\n')
for mode in ['small','normal']*3:
    subprocess.run([sys.executable,'-B','vm.py','bench',mode],check=True,timeout=35)
with p.open() as f:rows=list(csv.reader(f))[1:]
for m in ['96','192']:
    print(m,[median(int(r[i]) for r in rows if r[0]==m) for i in range(1,5)])
print(hashlib.sha256(Path('out/Luma-0.3.iso').read_bytes()).hexdigest())


