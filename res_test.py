import subprocess as sp
import time
import os
from pathlib import Path
from PIL import Image

q = Path(os.getenv('LUMA_QEMU', 'C:/Program Files/qemu'))
tests = [
    (1280, 720, '192', ['-device', 'VGA,xres=1280,yres=720']),
    (1280, 800, '192', ['-device', 'VGA,xres=1280,yres=800']),
    (1366, 768, '192', ['-device', 'VGA,xres=1366,yres=768']),
    (1920, 1080, '192', ['-vga', 'std']),
    (2560, 1440, '256', ['-device', 'VGA,xres=2560,yres=1440,vgamem_mb=32']),
    (3840, 2160, '384', ['-device', 'VGA,xres=3840,yres=2160,vgamem_mb=64']),
]

for w, h, ram, extra in tests:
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
    while time.perf_counter() - t0 < 12:
        if p.poll() is not None:
            break
        txt = log.read_text(errors='ignore') if log.exists() else ''
        if 'FRAME' in txt:
            ok = True
            break
        time.sleep(0.05)
    if ok:
        time.sleep(0.3)
        ppm = f'out/res-{w}x{h}.ppm'
        p.stdin.write(f'screendump {ppm}\n'.encode())
        p.stdin.flush()
        time.sleep(0.4)
        p.stdin.write(b'quit\n')
        p.stdin.flush()
        p.wait(5)
        txt = log.read_text(errors='ignore')
        gop = [line for line in txt.splitlines() if line.startswith('GOP ')]
        gop_str = gop[0] if gop else '?'
        if Path(ppm).exists():
            im = Image.open(ppm)
            im.save(f'reports/res-{w}x{h}.png')
            print(f'REQ {w}x{h} -> {gop_str} IMG {im.size}')
        else:
            print(f'REQ {w}x{h} -> {gop_str} NO_PPM')
    else:
        err = p.stderr.read().decode(errors='ignore').strip() if p.poll() is not None else 'timeout'
        p.kill()
        print(f'REQ {w}x{h} -> FAIL: {err[:160]}')
