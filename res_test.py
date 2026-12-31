import subprocess as sp
import time
import os
import sys
from pathlib import Path
from PIL import Image

q = Path(os.getenv('LUMA_QEMU', 'C:/Program Files/qemu'))
tests = [
    ('1024x768', '192', ['-vga', 'std']),
    ('1280x720', '192', ['-vga', 'std']),
    ('1280x800', '192', ['-vga', 'std']),
    ('1366x768', '192', ['-vga', 'std']),
    ('1920x1080', '192', ['-vga', 'std']),
    ('2560x1440', '256', ['-device', 'VGA,vgamem_mb=32']),
    ('3840x2160', '384', ['-device', 'VGA,vgamem_mb=64']),
]

for mode, ram, extra in tests:
    env = os.environ.copy()
    env['LUMA_MODE'] = mode
    r = sp.run([sys.executable, '-B', 'build.py'], env=env, capture_output=True, text=True)
    if r.returncode != 0:
        print(f'REQ {mode} -> BUILD_FAIL')
        continue
    log = Path('out/res-check.log')
    log.write_bytes(b'')
    args = [
        str(q / 'qemu-system-x86_64.exe'),
        '-accel', 'tcg,thread=single',
        '-m', ram,
        '-smp', '1',
        '-nic', 'none',
        '-no-reboot',
        '-boot', 'd',
        *extra,
        '-bios', 'out/firmware-03.fd',
        '-cdrom', 'out/Luma-0.3.iso',
        '-debugcon', 'file:' + log.as_posix(),
        '-monitor', 'stdio',
        '-serial', 'none',
        '-display', 'none',
    ]
    p = sp.Popen(args, stdin=sp.PIPE, stdout=sp.DEVNULL, stderr=sp.PIPE,
                 creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS)
    t0 = time.perf_counter()
    ok = False
    while time.perf_counter() - t0 < 14:
        if p.poll() is not None:
            break
        txt = log.read_text(errors='ignore') if log.exists() else ''
        if 'FRAME' in txt:
            ok = True
            break
        time.sleep(0.05)
    if ok:
        time.sleep(0.3)
        ppm = f'out/res-{mode}.ppm'
        p.stdin.write(f'screendump {ppm}\n'.encode())
        p.stdin.flush()
        time.sleep(0.4)
        p.stdin.write(b'quit\n')
        p.stdin.flush()
        p.wait(5)
        txt = log.read_text(errors='ignore')
        gop = next((l for l in txt.splitlines() if l.startswith('GOP ')), '?')
        modes_line = next((l for l in txt.splitlines() if l.startswith('MODES:')), '')
        if Path(ppm).exists():
            im = Image.open(ppm)
            im.save(f'reports/res-{mode}.png')
            matched = f'{im.size[0]}x{im.size[1]}' == mode
            print(f'REQ {mode} -> {gop} IMG {im.size} MATCH={matched}')
        else:
            print(f'REQ {mode} -> {gop} NO_PPM')
        if mode == '1920x1080' and modes_line:
            print(modes_line)
    else:
        err = p.stderr.read().decode(errors='ignore').strip() if p.poll() is not None else 'timeout'
        p.kill()
        print(f'REQ {mode} -> FAIL: {err[:160]}')

# Restore default auto-selected Luma-0.3.iso
sp.run([sys.executable, '-B', 'build.py'], check=True)
print('RESTORED DEFAULT BUILD')
