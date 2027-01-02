import subprocess as sp
import time
import os
import sys
import atexit
from pathlib import Path
from PIL import Image, ImageChops

q = Path(os.getenv('LUMA_QEMU', 'C:/Program Files/qemu'))
W, H = 1920, 1080
from checks import win_pos
STEP, TASKBAR = 48, 60

def move_to(p, cur, target):
    cx, cy = cur
    tx, ty = int(target[0]), int(target[1])
    while cx != tx or cy != ty:
        dx = max(-100, min(100, tx - cx))
        dy = max(-100, min(100, ty - cy))
        p.stdin.write(f'mouse_move {dx} {dy}\n'.encode())
        p.stdin.flush()
        cx += dx
        cy += dy
        time.sleep(0.04)
    return (cx, cy)

def click(p):
    p.stdin.write(b'mouse_button 1\n'); p.stdin.flush(); time.sleep(0.1)
    p.stdin.write(b'mouse_button 0\n'); p.stdin.flush(); time.sleep(0.3)

def dump(p, name):
    ppm = Path(f'out/{name}.ppm')
    p.stdin.write(f'screendump {ppm.as_posix()}\n'.encode())
    p.stdin.flush()
    time.sleep(0.35)
    im = Image.open(ppm).convert('RGB')
    directory = Path('out' if '--local' in sys.argv else 'reports')
    im.save(directory / f'{name}.png')
    return im

def diff_pct(a, b):
    d = ImageChops.difference(a, b).convert('L')
    hist = d.histogram()
    changed = sum(hist[8:])
    return changed * 100.0 / (a.width * a.height)

def wait_for(log, mark, start_len=0, timeout=10):
    t0 = time.perf_counter()
    while time.perf_counter() - t0 < timeout:
        txt = log.read_text(errors='ignore')[start_len:]
        if mark in txt:
            return True
        time.sleep(0.05)
    return False

log = Path('out/click-suite.log')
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

if not wait_for(log, 'FRAME', 0, 18):
    raise RuntimeError('Boot timeout')
boot = log.read_text()
if f'GOP {W}x{H} ' not in boot or 'UI_SCALE 100' not in boot.splitlines():
    raise RuntimeError('Click suite requires 1920x1080 at 100%')
time.sleep(0.3)

cur = (W // 2, H // 2)
results = []

# 1. Click Luma menu (bottom-left) -> Settings in the first launcher row
n0 = len(log.read_text(errors='ignore'))
cur = move_to(p, cur, (40, H - 30))
click(p)
ok_menu = wait_for(log, 'MENU', n0, 4)
results.append(('taskbar_luma_menu', ok_menu))

n0 = len(log.read_text(errors='ignore'))
cur = move_to(p, cur, (398, H - TASKBAR - 8 - 396 + 106))
click(p)
ok_item = wait_for(log, 'Settings', n0, 4)
results.append(('menu_item_settings', ok_item))
time.sleep(0.25)

im_set = dump(p, 'suite-settings')
sx, sy, sw, _ = win_pos(W, H, 3)
# The three caption actions are right-aligned in 46-pixel slots.
cur = move_to(p, cur, (sx + sw - 69, sy + 24))
click(p)
im_max = dump(p, 'suite-max')
d_max = diff_pct(im_set, im_max)
results.append(('window_ctrl_maximize', d_max > 15.0))
print(f'Maximize diff: {d_max:.1f}%')

# Restore from maximized bounds.
cur = move_to(p, cur, (W - 12 - 69, 34))
click(p)
im_rest = dump(p, 'suite-restored')
d_rest = diff_pct(im_max, im_rest)
results.append(('window_ctrl_restore', d_rest > 15.0))
print(f'Restore diff: {d_rest:.1f}%')

# 3. Minimize Settings
cur = move_to(p, cur, (sx + sw - 115, sy + 24))
click(p)
im_min = dump(p, 'suite-minimized')
d_min = diff_pct(im_rest, im_min)
results.append(('window_ctrl_minimize', d_min > 5.0))
print(f'Minimize diff: {d_min:.1f}%')

# 4. Restore Settings from its taskbar button.
def task_button(index):
    return (W // 2 + (index - 5) * STEP, H - TASKBAR // 2)

n0 = len(log.read_text(errors='ignore'))
cur = move_to(p, cur, task_button(3))
click(p)
ok_dock_restore = wait_for(log, 'Settings', n0, 4)
results.append(('dock_icon_restore_settings', ok_dock_restore))

# 5. Close Settings
cur = move_to(p, cur, (sx + sw - 23, sy + 24))
click(p)
im_closed = dump(p, 'suite-closed')
d_close = diff_pct(im_rest, im_closed)
results.append(('window_ctrl_close', d_close > 5.0))
print(f'Close diff: {d_close:.1f}%')

# 6. Clicking the active Files button minimizes it, and another click restores it.
n0 = len(log.read_text(errors='ignore'))
cur = move_to(p, cur, task_button(0))
click(p)
im_hidden = dump(p, 'files-minimized')
results.append(('taskbar_minimize_active', diff_pct(im_closed, im_hidden) > 5.0))
click(p)
ok_dock_files = wait_for(log, 'Files', n0, 4)
results.append(('dock_icon_files', ok_dock_files))

# 7. App button inside Files: click Trash T button
im_files = dump(p, 'suite-files')
fx, fy = (W - 920)//2, 38 + (H - 38 - TASKBAR - 560)//2
cur = move_to(p, cur, (fx + 56, fy + 71))
click(p)
im_trash = dump(p, 'suite-files-trash')
d_trash = diff_pct(im_files, im_trash)
results.append(('app_btn_files_trash', d_trash > 0.5))
print(f'Files Trash diff: {d_trash:.1f}%')

# 8. Open Settings (F4), scroll down, click 200% scale button, capture native-rasterized 200%
n0 = len(log.read_text(errors='ignore'))
p.stdin.write(b'sendkey f4 35\n'); p.stdin.flush()
wait_for(log, 'Settings', n0, 4)
for _ in range(5):
    p.stdin.write(b'sendkey down 35\n'); p.stdin.flush(); time.sleep(0.12)
time.sleep(0.25)
n0 = len(log.read_text(errors='ignore'))
# At the lower scroll limit the scale row is 114px above the window bottom.
cur = move_to(p, cur, (sx + 800, sy + 560 - 114))
click(p)
ok_scale = wait_for(log, 'UI_SCALE 200\n', n0, 4)
results.append(('app_btn_settings_200pct', ok_scale))
time.sleep(0.35)
dump(p, 'scale-200-v2')

# At 200%, the normal window is 1840 px wide with a 40 px left margin.
if ok_scale:
    for action, margin in [('MAXIMIZED', 40), ('RESTORED', 12)]:
        n0 = len(log.read_text(errors='ignore'))
        cur = move_to(p, cur, (W - margin - 69, 34))
        click(p)
        ok = wait_for(log, f'WINDOW_{action}\n', n0, 4)
        results.append((f'window_{action.lower()}_200pct', ok))

p.stdin.write(b'quit\n'); p.stdin.flush()
p.wait(5)

print('\n=== CLICK SUITE RESULTS ===')
failed = 0
for name, ok in results:
    print(f'  [{"PASS" if ok else "FAIL"}] {name}')
    if not ok:
        failed += 1
print(f'TOTAL: {len(results) - failed}/{len(results)} passed, {failed} failed')
sys.exit(0 if failed == 0 else 1)
