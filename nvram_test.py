import subprocess as sp
import time
import os
import sys
import struct
import zlib
import uuid
import atexit
from pathlib import Path
from PIL import Image

q = Path(os.getenv('LUMA_QEMU', 'C:/Program Files/qemu'))
disk = Path('out') / f'test-{uuid.uuid4().hex}.lfs'
marker = b'LUMA-VM-VOLUME-01\0'
with disk.open('xb') as f:
    f.write(marker)
    f.truncate(1048576)

def boot():
    log = Path('out/disp-test.log')
    log.write_bytes(b'')
    args = [
        str(q / 'qemu-system-x86_64.exe'),
        '-accel', 'tcg,thread=single',
        '-m', '192', '-smp', '1', '-nic', 'none', '-no-reboot', '-boot', 'd', '-vga', 'std',
        '-bios', 'out/firmware-03.fd',
        '-cdrom', 'out/Luma-0.3.iso',
        '-drive', f'file={disk.as_posix()},format=raw,if=none,id=local,cache=writeback',
        '-device', 'virtio-blk-pci,drive=local,disable-modern=on,addr=06.0,serial=LUMA_LOCAL_V1',
        '-debugcon', 'file:' + log.as_posix(),
        '-monitor', 'stdio', '-serial', 'none', '-display', 'none',
    ]
    p = sp.Popen(args, stdin=sp.PIPE, stdout=sp.DEVNULL, stderr=sp.PIPE,
                 creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS)
    atexit.register(stop_guest, p)
    return p, log

def stop_guest(p):
    if p.poll() is None:
        p.kill()
        p.wait()

def wait_for(p, log, mark, timeout=15):
    t0 = time.perf_counter()
    while time.perf_counter() - t0 < timeout:
        if p.poll() is not None:
            raise RuntimeError('QEMU exited early: ' + log.read_text(errors='ignore'))
        if mark in log.read_text(errors='ignore'):
            return
        time.sleep(0.05)
    raise RuntimeError(f'Timeout waiting for {mark}: ' + log.read_text(errors='ignore'))

def send(p, cmd):
    p.stdin.write((cmd + '\n').encode())
    p.stdin.flush()

sp.run([sys.executable, '-B', 'build.py'], check=True)

# Boot 1: open Settings, scroll down, click 1280x800
p, log = boot()
wait_for(p, log, 'FRAME')
send(p, 'sendkey f4 35')
wait_for(p, log, 'Settings')
for _ in range(5):
    send(p, 'sendkey down 35')
    time.sleep(0.15)
time.sleep(0.25)
send(p, 'mouse_move -78 35')
time.sleep(0.15)
send(p, 'mouse_move -78 36')
time.sleep(0.15)
send(p, 'mouse_button 1')
time.sleep(0.15)
send(p, 'mouse_button 0')
wait_for(p, log, 'DISK_PREF_SAVED')
wait_for(p, log, '\nRES\n')
txt1 = log.read_text(errors='ignore')
send(p, 'quit')
p.wait(5)
print('BOOT1 PASS:', [l for l in txt1.splitlines() if any(k in l for k in ('GOP', 'DISK_PREF', 'RES'))])

# Boot 2: EXACT SAME ISO, SAME disk -> must apply 1280x800!
p, log = boot()
wait_for(p, log, 'FRAME')
time.sleep(0.3)
send(p, 'screendump out/disp-boot2.ppm')
time.sleep(0.3)
txt2 = log.read_text(errors='ignore')
send(p, 'quit')
p.wait(5)
im2 = Image.open('out/disp-boot2.ppm')
im2.save('reports/disp-boot2.png')
assert 'DISK_PREF 1280x800' in txt2 and 'GOP 1280x800' in txt2 and im2.size == (1280, 800), txt2
print('BOOT2 PASS (SAME BUILD APPLIED 1280x800):', im2.size)

# Boot 3: invalid mode at the display preference sector must fall back.
hdr = b'LUMA-DSP' + struct.pack('<HH', 9999, 9999)
sec = hdr + struct.pack('<I', zlib.crc32(hdr) & 0xffffffff)
sec = sec.ljust(512, b'\0')
if disk.resolve() != Path.cwd() / disk or disk.stat().st_nlink != 1:
    raise RuntimeError('unexpected test volume')
with disk.open('r+b') as f:
    f.seek(104 * 512)
    f.write(sec)
p, log = boot()
wait_for(p, log, 'FRAME')
time.sleep(0.3)
txt3 = log.read_text(errors='ignore')
send(p, 'quit')
p.wait(5)
assert 'DISK_PREF 9999x9999' in txt3 and 'GOP_FALLBACK' in txt3 and 'GOP 1920x1080' in txt3, txt3
print('BOOT3 PASS (INVALID MODE FELL BACK TO 1920x1080)')
