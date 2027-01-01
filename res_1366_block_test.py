import subprocess as sp
import time
import os
import sys
import struct
import zlib
import uuid
from pathlib import Path

q = Path(os.getenv('LUMA_QEMU', 'C:/Program Files/qemu'))
disk = Path('out') / f'test-{uuid.uuid4().hex}.lfs'
marker = b'LUMA-VM-VOLUME-01\0'
hdr = b'LUMA-DSP' + struct.pack('<HH', 1366, 768)
sec = (hdr + struct.pack('<I', zlib.crc32(hdr) & 0xffffffff)).ljust(512, b'\0')
with disk.open('xb') as f:
    f.write(marker)
    f.truncate(1048576)
    f.seek(104 * 512)
    f.write(sec)

def run_boot(use_disk=False, env_mode=None):
    env = os.environ.copy()
    if env_mode:
        env['LUMA_MODE'] = env_mode
    else:
        env.pop('LUMA_MODE', None)
    sp.run([sys.executable, '-B', 'build.py'], env=env, check=True, stdout=sp.DEVNULL)
    log = Path('out/block-1366.log')
    log.write_bytes(b'')
    args = [
        str(q / 'qemu-system-x86_64.exe'),
        '-accel', 'tcg,thread=single',
        '-m', '192', '-smp', '1', '-nic', 'none', '-no-reboot', '-boot', 'd', '-vga', 'std',
        '-bios', 'out/firmware-03.fd',
        '-cdrom', 'out/Luma-0.3.iso',
    ]
    if use_disk:
        args += [
            '-drive', f'file={disk.as_posix()},format=raw,if=none,id=local,cache=writeback',
            '-device', 'virtio-blk-pci,drive=local,disable-modern=on,addr=06.0,serial=LUMA_LOCAL_V1',
        ]
    args += ['-debugcon', 'file:' + log.as_posix(), '-monitor', 'stdio', '-serial', 'none', '-display', 'none']
    p = sp.Popen(args, stdin=sp.PIPE, stdout=sp.DEVNULL, stderr=sp.PIPE,
                 creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS)
    t0 = time.perf_counter()
    while time.perf_counter() - t0 < 15:
        txt = log.read_text(errors='ignore')
        if 'FRAME' in txt:
            break
        time.sleep(0.05)
    p.stdin.write(b'quit\n'); p.stdin.flush(); p.wait(5)
    trace = log.read_text(errors='ignore')
    if 'FRAME' not in trace or 'MODES:' not in trace or 'GOP ' not in trace:
        raise RuntimeError(trace)
    return trace

fails = []

# Test A: saved preference 1366x768 at LBA 104 must be blocked & fall back
txt_a = run_boot(use_disk=True)
gop_a = next((l for l in txt_a.splitlines() if l.startswith('GOP ')), '?')
modes_a = next((l for l in txt_a.splitlines() if l.startswith('MODES:')), '')
if 'DISK_PREF 1366x768' not in txt_a or 'GOP 1366x768' in gop_a or 'GOP_FALLBACK' not in txt_a:
    fails.append(f'SAVED_PREF_NOT_BLOCKED ({gop_a})')
if '1366x768' in modes_a:
    fails.append(f'SETTINGS_LIST_CONTAINS_1366 ({modes_a})')

# Test B: forced LUMA_MODE=1366x768 must also be blocked & fall back
txt_b = run_boot(use_disk=False, env_mode='1366x768')
gop_b = next((l for l in txt_b.splitlines() if l.startswith('GOP ')), '?')
if 'GOP 1366x768' in gop_b or 'GOP_FALLBACK' not in txt_b:
    fails.append(f'FORCED_MODE_NOT_BLOCKED ({gop_b})')

# Restore default build
sp.run([sys.executable, '-B', 'build.py'], check=True, stdout=sp.DEVNULL)

if fails:
    print('FAIL:', '; '.join(fails))
    sys.exit(1)
print(f'PASS: 1366x768 blocked in saved pref ({gop_a}), forced mode ({gop_b}), and Settings list')
