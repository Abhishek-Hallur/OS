import subprocess as sp
import time
import os
import sys
from pathlib import Path
from PIL import Image

q = Path(os.getenv('LUMA_QEMU', 'C:/Program Files/qemu'))
modes = [
    ('1024x768', '192', ['-vga', 'std']),
    ('1280x720', '192', ['-vga', 'std']),
    ('1280x800', '192', ['-vga', 'std']),
    ('1366x768', '192', ['-vga', 'std']),
    ('1920x1080', '192', ['-vga', 'std']),
    ('2560x1440', '256', ['-device', 'VGA,vgamem_mb=32']),
    ('3840x2160', '384', ['-device', 'VGA,vgamem_mb=64']),
]

def move_to(p, cur, target):
    cx, cy = cur
    tx, ty = target
    while cx != tx or cy != ty:
        dx = max(-100, min(100, tx - cx))
        dy = max(-100, min(100, ty - cy))
        p.stdin.write(f'mouse_move {dx} {dy}\n'.encode())
        p.stdin.flush()
        cx += dx
        cy += dy
        time.sleep(0.05)
    return (cx, cy)

def click(p):
    p.stdin.write(b'mouse_button 1\n'); p.stdin.flush(); time.sleep(0.1)
    p.stdin.write(b'mouse_button 0\n'); p.stdin.flush(); time.sleep(0.25)

results = []
for mode, ram, extra in modes:
    w, h = map(int, mode.split('x'))
    env = os.environ.copy()
    env['LUMA_MODE'] = mode
    r = sp.run([sys.executable, '-B', 'build.py'], env=env, capture_output=True, text=True)
    if r.returncode != 0:
        results.append((mode, 'BUILD_FAIL', '', False))
        continue
    log = Path('out/click-audit.log')
    log.write_bytes(b'')
    args = [
        str(q / 'qemu-system-x86_64.exe'),
        '-accel', 'tcg,thread=single',
        '-m', ram, '-smp', '1', '-nic', 'none', '-no-reboot', '-boot', 'd', *extra,
        '-bios', 'out/firmware-03.fd',
        '-cdrom', 'out/Luma-0.3.iso',
        '-debugcon', 'file:' + log.as_posix(),
        '-monitor', 'stdio', '-serial', 'none', '-display', 'none',
    ]
    p = sp.Popen(args, stdin=sp.PIPE, stdout=sp.DEVNULL, stderr=sp.PIPE,
                 creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS)
    t0 = time.perf_counter()
    ok = False
    while time.perf_counter() - t0 < 14:
        if p.poll() is not None:
            break
        if 'FRAME' in log.read_text(errors='ignore'):
            ok = True
            break
        time.sleep(0.05)
    if not ok:
        p.kill()
        results.append((mode, 'BOOT_FAIL', '', False))
        continue
    time.sleep(0.25)
    cur = (w // 2, h // 2)
    # Click Luma menu at top-left (x=40, y=18)
    cur = move_to(p, cur, (40, 18))
    click(p)
    # Open Settings with F4
    p.stdin.write(b'sendkey f4 35\n'); p.stdin.flush(); time.sleep(0.25)
    ppm = f'out/audit-{mode}.ppm'
    p.stdin.write(f'screendump {ppm}\n'.encode()); p.stdin.flush(); time.sleep(0.35)
    txt = log.read_text(errors='ignore')
    p.stdin.write(b'quit\n'); p.stdin.flush(); p.wait(5)
    im = Image.open(ppm)
    im.save(f'reports/audit-{mode}.png')
    gop = next((l for l in txt.splitlines() if l.startswith('GOP ')), '?')
    menu_hit = 'MENU' in txt
    settings_hit = 'Settings' in txt
    exact = im.size == (w, h)
    status = 'PASS' if (exact and menu_hit and settings_hit) else ('WIDTH_ROUNDED_1360' if mode == '1366x768' and im.size == (1360, 768) else 'CHECK')
    print(f'{mode}: {status} img={im.size} menu={menu_hit} settings={settings_hit} ({gop})')
    results.append((mode, status, str(im.size), menu_hit and settings_hit))

sp.run([sys.executable, '-B', 'build.py'], check=True)
print('RESTORED_DEFAULT')
