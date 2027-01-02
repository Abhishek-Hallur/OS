import subprocess as sp
import time
import os
import sys
import atexit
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

@atexit.register
def stop_guest():
    if p.poll() is None:
        p.kill()
        p.wait()

def wait_for(mark, timeout=15, start=0):
    t0 = time.perf_counter()
    while time.perf_counter() - t0 < timeout:
        if p.poll() is not None:
            raise RuntimeError('QEMU exited early: ' + log.read_text(errors='ignore'))
        if mark in log.read_text(errors='ignore')[start:]:
            return
        time.sleep(0.05)
    raise RuntimeError(f'Timeout waiting for {mark}: ' + log.read_text(errors='ignore'))

def send(cmd):
    p.stdin.write((cmd + '\n').encode())
    p.stdin.flush()

wait_for('FRAME')
wait_for('GOP 1920x1080 ')
wait_for('UI_SCALE 100\n')
send('sendkey f4 35')
wait_for('Settings')
for _ in range(5):
    send('sendkey down 35')
    time.sleep(0.15)
time.sleep(0.25)
send('screendump out/scale-100.ppm')
time.sleep(0.25)

# At the scroll limit, the 200% button is centered at (1335, 567).
for _ in range(3):
    send('mouse_move 125 9')
    time.sleep(0.1)
time.sleep(0.15)
before = len(log.read_text())
send('mouse_button 1')
time.sleep(0.15)
send('mouse_button 0')
wait_for('UI_SCALE 200\n', timeout=4, start=before)
time.sleep(0.4)
for _ in range(10):
    send('sendkey down 35')
    time.sleep(.16)
time.sleep(.4)
send('screendump out/scale-200.ppm')
time.sleep(0.3)
# The 200% Settings window ends ten pixels above the 92 px taskbar.
# At maximum scroll, the scale row center is 12 px plus 102 scaled
# pixels above that edge. Move from (1335, 567) to (597, 762).
target_y = 1080 - 92 - 10 - 12 - 2 * 102
for _ in range(6):
    delta, remainder = divmod(target_y - 567, 6)
    send(f'mouse_move -123 {delta + int(_ < remainder)}')
    time.sleep(.1)
before = len(log.read_text())
send('mouse_button 1')
time.sleep(.15)
send('mouse_button 0')
wait_for('UI_SCALE 100\n', timeout=4, start=before)
send('quit')
p.wait(5)
presented = [line for line in log.read_text().splitlines() if line.startswith('UI_SCALE ')]
if presented != ['UI_SCALE 100', 'UI_SCALE 200', 'UI_SCALE 100']:
    raise RuntimeError(f'Unexpected scale sequence: {presented}')

destination = Path('out' if '--local' in sys.argv else 'reports')
for scale in [100, 200]:
    with Image.open(f'out/scale-{scale}.ppm') as image:
        image.save(destination / f'scale-{scale}.png')
print('SCALE_TEST_PASS: switched scale in both directions')
