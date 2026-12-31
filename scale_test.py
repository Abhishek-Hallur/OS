import subprocess as sp
import time
import os
import sys
from pathlib import Path
from PIL import Image

q = Path(os.getenv('LUMA_QEMU', 'C:/Program Files/qemu'))
sp.run([sys.executable, '-B', 'build.py'], check=True)

log = Path('out/scale-test.log')
log.write_bytes(b'')
args = [
    str(q / 'qemu-system-x86_64.exe'),
    '-accel', 'tcg,thread=single',
    '-m', '192', '-smp', '1', '-nic', 'none', '-no-reboot', '-boot', 'd', '-vga', 'std',
    '-bios', 'out/firmware-03.fd',
    '-cdrom', 'out/Luma-0.3.iso',
    '-debugcon', 'file:' + log.as_posix(),
    '-monitor', 'stdio', '-serial', 'none', '-display', 'none',
]
p = sp.Popen(args, stdin=sp.PIPE, stdout=sp.DEVNULL, stderr=sp.PIPE,
             creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS)

def wait_for(mark, timeout=15):
    t0 = time.perf_counter()
    while time.perf_counter() - t0 < timeout:
        if p.poll() is not None:
            raise RuntimeError('QEMU exited early: ' + log.read_text(errors='ignore'))
        if mark in log.read_text(errors='ignore'):
            return
        time.sleep(0.05)
    raise RuntimeError(f'Timeout waiting for {mark}: ' + log.read_text(errors='ignore'))

def send(cmd):
    p.stdin.write((cmd + '\n').encode())
    p.stdin.flush()

wait_for('FRAME')
send('sendkey f4 35')
wait_for('Settings')
for _ in range(5):
    send('sendkey down 35')
    time.sleep(0.15)
time.sleep(0.25)
send('screendump out/scale-100.ppm')
time.sleep(0.25)

# Pointer starts at (960, 540). 200% button is at x=1335, y=432 -> dx=+375, dy=-108
for _ in range(3):
    send('mouse_move 125 -36')
    time.sleep(0.1)
time.sleep(0.15)
send('mouse_button 1')
time.sleep(0.15)
send('mouse_button 0')
wait_for('SCALE')
time.sleep(0.4)
send('screendump out/scale-200.ppm')
time.sleep(0.3)
send('quit')
p.wait(5)

Image.open('out/scale-100.ppm').save('reports/scale-100.png')
Image.open('out/scale-200.ppm').save('reports/scale-200.png')
print('SCALE_TEST_PASS: saved reports/scale-100.png and reports/scale-200.png')
