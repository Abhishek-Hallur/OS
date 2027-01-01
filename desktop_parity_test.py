"""QEMU checks for per-app fault recovery, clipboard, drag/drop, resizing, damage and sampled controls."""
import argparse
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import time
import uuid

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "out"
DISK_MARKER = b"LUMA-VM-VOLUME-01\0"
W, H = 1920, 1080
BAR_H, DOCK_H, DOCK_MARGIN = 38, 72, 14

APP_NAMES = (
    "Files",
    "Writer",
    "Terminal",
    "Settings",
    "Tasks",
    "Software",
    "Monitor",
    "Alerts",
    "Player",
    "Network",
    "Search",
)
APP_KEYS = ("f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f12")

ISOLATION_MARKERS = (
    "ENTRY",
    "FRAME",
    "TIMER",
    "DISP_PROTO_OK",
    "VMM_OK",
    "WRITER_CRASH_SAFE",
    "GUI_CRASH_SAFE",
    *(f"GUI_CRASH_SAFE_{i}" for i in range(11)),
    "USER_OK",
)
PARITY_MARKERS = (
    "CLIPBOARD_OK",
    "DND_OK",
    "RESIZE_SNAP_OK",
    "ZERO_DEAD_CONTROLS",
)
FORBIDDEN_MARKERS = ("PANIC", "PAGE_FAULT", "!", "SAVE_ERROR")


def session_snapshot() -> tuple[int, int] | None:
    session = OUT / "session.lfs"
    if not session.exists():
        return None
    st = session.stat()
    return (st.st_size, st.st_mtime_ns)


def make_disposable_disk(size_bytes: int = 1048576) -> Path:
    if size_bytes < 1048576 or size_bytes % 512 != 0:
        raise ValueError(f"invalid disposable disk size: {size_bytes}")
    tag = uuid.uuid4().hex
    disk = OUT / f"test-{tag}.lfs"
    if disk.resolve() != disk or disk.is_symlink() or disk.exists():
        raise RuntimeError(f"unexpected disposable disk path: {disk}")
    with disk.open("xb") as f:
        f.write(DISK_MARKER)
        f.truncate(size_bytes)
    st = disk.stat()
    if not disk.is_file() or st.st_nlink != 1 or st.st_size != size_bytes:
        raise RuntimeError(f"invalid disposable disk: {disk}")
    return disk


def win_pos(w: int, h: int, i: int) -> tuple[int, int, int, int]:
    default_w = max(624, min(920, w * 60 // 100))
    win_h = max(456, min(560, h - 178))
    area_h = max(24, h - BAR_H - DOCK_H - DOCK_MARGIN - win_h)
    spread_x = max(1, w - default_w - 40)
    base_x = max(16, (w - default_w) // 2 - 90)
    x = max(12, min(spread_x + 28, base_x + (i * 43) % 181))
    spread_y = max(1, area_h - 12)
    y = max(BAR_H + 10, min(BAR_H + area_h, BAR_H + 14 + (i * 23) % spread_y))
    return x, y, default_w, win_h


def diff_pct(a: Image.Image, b: Image.Image) -> float:
    d = ImageChops.difference(a, b).convert("L")
    hist = d.histogram()
    changed = sum(hist[8:])
    return changed * 100.0 / (a.width * a.height)


class QemuVm:
    def __init__(self, label: str, iso_path: Path, disk_path: Path | None) -> None:
        if not iso_path.is_file():
            raise FileNotFoundError(f"missing ISO image: {iso_path}")
        qemu_dir = Path(os.getenv("LUMA_QEMU", "C:/Program Files/qemu"))
        qemu_exe = qemu_dir / "qemu-system-x86_64.exe"
        if not qemu_exe.is_file():
            raise FileNotFoundError(f"missing QEMU binary: {qemu_exe}")

        self.label = label
        run_id = uuid.uuid4().hex
        self.log_path = OUT / f"desktop-parity-{run_id}.log"
        self.fw_path = OUT / f"firmware-desktop-parity-{run_id}.fd"
        self.tmp_ppms: list[Path] = []
        self.log_path.write_bytes(b"")
        self.fw_path.write_bytes(
            (qemu_dir / "share/edk2-i386-vars.fd").read_bytes()
            + (qemu_dir / "share/edk2-x86_64-code.fd").read_bytes()
        )

        args = [
            str(qemu_exe),
            "-accel", "tcg,thread=single",
            "-m", "192",
            "-smp", "1",
            "-nic", "none",
            "-no-reboot",
            "-boot", "d",
            "-vga", "std",
            "-bios", self.fw_path.as_posix(),
            "-cdrom", iso_path.as_posix(),
            "-debugcon", f"file:{self.log_path.as_posix()}",
            "-monitor", "stdio",
            "-serial", "none",
            "-display", "none",
        ]
        if disk_path is not None:
            args.extend([
                "-drive", f"file={disk_path.as_posix()},format=raw,if=none,id=local,cache=writeback",
                "-device", "virtio-blk-pci,drive=local,disable-modern=on,addr=06.0,serial=LUMA_LOCAL_V1",
            ])

        self.start = time.perf_counter()
        self.proc = sp.Popen(
            args,
            cwd=ROOT,
            stdin=sp.PIPE,
            stdout=sp.DEVNULL,
            creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS,
        )
        self.cursor = (W // 2, H // 2)

    def read_log(self) -> str:
        return self.log_path.read_text(errors="replace")

    def check_clean(self, txt: str) -> None:
        for bad in FORBIDDEN_MARKERS:
            if bad in txt:
                raise RuntimeError(f"[{self.label}] forbidden marker {bad!r}:\n{txt}")

    def wait_for(self, mark: str, *, offset: int = 0, timeout: float = 45.0) -> int:
        deadline = time.perf_counter() + timeout
        while True:
            txt = self.read_log()
            self.check_clean(txt)
            if mark in txt[offset:]:
                return round((time.perf_counter() - self.start) * 1000)
            if self.proc.poll() is not None:
                raise RuntimeError(f"[{self.label}] QEMU exited ({self.proc.returncode}) before {mark!r}:\n{txt}")
            if time.perf_counter() > deadline:
                raise RuntimeError(f"[{self.label}] timed out waiting for {mark!r}:\n{txt}")
            time.sleep(0.01)

    def send(self, cmd: str) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write((cmd + "\n").encode())
        self.proc.stdin.flush()

    def key(self, k: str, *, timeout: float = 5.0) -> None:
        presented = self.read_log().count("PRESENT\n")
        self.send(f"sendkey {k} 35")
        deadline = time.perf_counter() + timeout
        time.sleep(0.06)
        while True:
            txt = self.read_log()
            self.check_clean(txt)
            if txt.count("PRESENT\n") > presented:
                return
            if self.proc.poll() is not None:
                raise RuntimeError(f"[{self.label}] QEMU exited on key {k!r}:\n{txt}")
            if time.perf_counter() > deadline:
                raise RuntimeError(f"[{self.label}] missing PRESENT for key {k!r}:\n{txt}")
            time.sleep(0.01)

    def keys(self, seq: str) -> None:
        for k in seq.split():
            self.key(k)

    def move_to(self, tx: int, ty: int) -> None:
        cx, cy = self.cursor
        tx = max(0, min(W - 1, int(tx)))
        ty = max(0, min(H - 1, int(ty)))
        while cx != tx or cy != ty:
            dx = max(-100, min(100, tx - cx))
            dy = max(-100, min(100, ty - cy))
            self.send(f"mouse_move {dx} {dy}")
            cx += dx
            cy += dy
            time.sleep(0.04)
        self.cursor = (cx, cy)

    def click_at(self, tx: int, ty: int) -> None:
        self.move_to(tx, ty)
        self.send("mouse_button 1")
        time.sleep(0.10)
        self.send("mouse_button 0")
        time.sleep(0.25)

    def drag_to(self, sx: int, sy: int, tx: int, ty: int) -> None:
        self.move_to(sx, sy)
        self.send("mouse_button 1")
        time.sleep(0.10)
        self.move_to(tx, ty)
        time.sleep(0.10)
        self.send("mouse_button 0")
        time.sleep(0.30)

    def dump(self, tag: str) -> Image.Image:
        ppm = OUT / f"parity-{tag}-{uuid.uuid4().hex[:8]}.ppm"
        self.tmp_ppms.append(ppm)
        time.sleep(0.30)
        self.send(f'screendump "{ppm.as_posix()}"')
        deadline = time.perf_counter() + 4.0
        last_size = -1
        while time.perf_counter() < deadline:
            if ppm.exists():
                sz = ppm.stat().st_size
                if sz > 0 and sz == last_size:
                    with Image.open(ppm) as im:
                        return im.convert("RGB")
                last_size = sz
            time.sleep(0.05)
        raise RuntimeError(f"[{self.label}] screendump {ppm} timed out")

    def close(self) -> str:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(3)
            except (BrokenPipeError, sp.TimeoutExpired):
                self.proc.kill()
                self.proc.wait()
        trace = self.read_log()
        for p in self.tmp_ppms:
            if p.exists():
                p.unlink()
        if self.log_path.exists():
            self.log_path.unlink()
        if self.fw_path.exists():
            self.fw_path.unlink()
        return trace


def run_isolation_crash_suite(iso_path: Path, disk_path: Path, timeout_sec: float) -> str:
    vm = QemuVm("isolation-11apps", iso_path, disk_path)
    try:
        for marker in ISOLATION_MARKERS:
            ms = vm.wait_for(marker + "\n", timeout=timeout_sec)
            print(f"  [isolation] {marker} ({ms} ms)")
        time.sleep(0.25)
        trace = vm.read_log()
        vm.check_clean(trace)
        for marker in ISOLATION_MARKERS:
            assert marker in trace.splitlines(), f"missing isolation marker {marker!r}"
        assert trace.index("ENTRY") < trace.index("FRAME") < trace.index("TIMER")
        return trace
    finally:
        vm.close()


def run_desktop_parity_suite(luma_iso: Path, disk_path: Path, timeout_sec: float) -> str:
    vm = QemuVm("desktop-parity", luma_iso, disk_path)
    try:
        for mark in ("ENTRY", "FRAME", "TIMER", f"GOP {W}x{H} ", "UI_SCALE 100\n", "EMPTY_VOLUME"):
            vm.wait_for(mark, timeout=timeout_sec)

        # 1. Cross-app clipboard: Writer -> Ctrl+A/C/X/V -> Terminal -> Search -> Writer.
        vm.keys("n p a r i t y ret ret h e l l o")
        vm.wait_for("Writer\n", timeout=8.0)
        vm.wait_for("EDIT\n", timeout=8.0)
        wx, wy, ww, wh = win_pos(W, H, 1)
        # Compare the actual first text line. Five glyphs occupy far less
        # than 0.05% of the screen, and other windows/clock can also change.
        first_line = (wx + 20, wy + 96, wx + 200, wy + 129)
        im_writer_before = vm.dump("writer-before").crop(first_line)
        off_cut = len(vm.read_log())
        vm.keys("ctrl-a ctrl-c ctrl-x")
        vm.wait_for("EDIT\n", offset=off_cut, timeout=6.0)
        im_writer_cut = vm.dump("writer-cut").crop(first_line)
        assert diff_pct(im_writer_before, im_writer_cut) > 1.0, "Ctrl+X did not clear the first line"
        off_paste = len(vm.read_log())
        vm.keys("ctrl-v")
        vm.wait_for("EDIT\n", offset=off_paste, timeout=6.0)
        im_writer_pasted = vm.dump("writer-pasted").crop(first_line)
        assert im_writer_before.tobytes() == im_writer_pasted.tobytes(), "Ctrl+V did not restore the original text"

        vm.key("f3")
        vm.wait_for("Terminal\n", timeout=6.0)
        tx, ty, _, _ = win_pos(W, H, 2)
        output = (tx + 20, ty + 96, tx + 360, ty + 129)
        im_term_before = vm.dump("term-before").crop(output)
        off_term = len(vm.read_log())
        vm.keys("e c h o spc ctrl-v ret")
        vm.wait_for("SHELL\n", offset=off_term, timeout=6.0)
        im_term_after = vm.dump("term-after").crop(output)
        assert diff_pct(im_term_before, im_term_after) > 1.0, "Terminal output did not change"
        vm.keys("e c h o spc h e l l o ret")
        expected = vm.dump("term-manual").crop(output)
        assert im_term_after.tobytes() == expected.tobytes(), "Pasted output differs from typed hello"
        # The toolbar and keyboard use different event permissions. Exercise both.
        vm.keys("e c h o spc")
        before_click = len(vm.read_log())
        vm.click_at(tx + 818, ty + 70)
        vm.wait_for("CLIPBOARD_OK\n", offset=before_click, timeout=6.0)
        vm.key("ret")
        assert vm.dump("term-button").crop(output).tobytes() == expected.tobytes(), (
            "Terminal Paste button differs from Ctrl+V"
        )

        vm.key("f12")
        vm.wait_for("Search\n", timeout=6.0)
        im_search_before = vm.dump("search-before")
        vm.key("ctrl-v")
        im_search_after = vm.dump("search-after")
        assert diff_pct(im_search_before, im_search_after) > 0.05, "Ctrl+V in Search did not filter"
        vm.key("esc")

        # 2. Mouse drag move, mouse border resize, Ctrl+L/R/U edge snap, and Alt+Tab switch.
        vm.key("f2")
        im_pre_drag = vm.dump("pre-drag")
        vm.drag_to(wx + ww // 2, wy + 24, wx + ww // 2 + 60, wy + 24 + 20)
        im_post_drag = vm.dump("post-drag")
        assert diff_pct(im_pre_drag, im_post_drag) > 1.0, "mouse titlebar drag move had no visible effect"

        # Right/bottom-right border resize after move (+60, +20).
        rx, ry = wx + 60 + ww - 2, wy + 20 + wh - 2
        vm.drag_to(rx, ry, rx + 80, ry + 40)
        im_post_resize = vm.dump("post-resize")
        assert diff_pct(im_post_drag, im_post_resize) > 0.3, "mouse border resize had no visible effect"

        vm.key("ctrl-l")
        im_snap_l = vm.dump("snap-left")
        assert diff_pct(im_post_resize, im_snap_l) > 2.0, "Ctrl+L left snap did not move/resize window"

        vm.key("ctrl-r")
        im_snap_r = vm.dump("snap-right")
        assert diff_pct(im_snap_l, im_snap_r) > 5.0, "Ctrl+R right snap did not move window"

        vm.key("ctrl-u")
        im_snap_u = vm.dump("snap-restore")
        assert diff_pct(im_snap_r, im_snap_u) > 2.0, "Ctrl+U snap restore did not restore window"

        # The current desktop cycles from Writer to the oldest visible window.
        off_alt = len(vm.read_log())
        vm.key("alt-tab")
        im_alt_tab = vm.dump("alt-tab")
        assert diff_pct(im_snap_u, im_alt_tab) > 0.5, "Alt+Tab did not switch active window"
        alt_log = vm.read_log()[off_alt:].splitlines()
        assert "ALT_TAB" in alt_log and any(app in alt_log for app in ("Files", "Terminal")), alt_log

        # 3. Cross-window Drag-and-Drop: snap Files left (Ctrl+L) & Writer right (Ctrl+R), drag row -> Writer.
        vm.key("f1")
        vm.wait_for("Files\n", timeout=6.0)
        vm.key("ctrl-l")
        vm.key("f2")
        vm.wait_for("Writer\n", timeout=6.0)
        vm.key("ctrl-r")
        # snap_app centers the window above the dock (46px icons, two 14px pads).
        top = BAR_H + (H - (46 + 2 * 14) - DOCK_MARGIN - BAR_H - wh) // 2
        im_before_drop = vm.dump("before-dnd")
        off_drop = len(vm.read_log())
        vm.drag_to(200, top + 100 + 18, W * 3 // 4, H // 2)
        vm.wait_for("DND_OK\n", offset=off_drop, timeout=6.0)
        im_dnd = vm.dump("after-dnd")
        assert diff_pct(im_before_drop, im_dnd) > 0.1, "cross-window DnD produced no desktop update"

        # 4. Verify each app raises. The isolation suite probes one control per app.
        for idx, (app_name, key_name) in enumerate(zip(APP_NAMES, APP_KEYS)):
            off_app = len(vm.read_log())
            vm.key(key_name)
            vm.wait_for(f"{app_name}\n", offset=off_app, timeout=6.0)
            print(f"  [desktop] app {idx} ({app_name}) raised and responsive")

        time.sleep(0.25)
        trace = vm.read_log()
        vm.check_clean(trace)
        assert trace.index("ENTRY") < trace.index("FRAME") < trace.index("TIMER")

        # 5. Verify partial damage redraw telemetry (DAMAGE_PCT < 100).
        dmg_values = [
            float(m.group(1))
            for m in re.finditer(r"DAMAGE_PCT[=:\s]+([0-9]+(?:\.[0-9]+)?)", trace)
        ]
        assert dmg_values, "missing DAMAGE_PCT partial damage telemetry in trace"
        assert any(0.0 < pct < 100.0 for pct in dmg_values), (
            f"expected at least one partial damage frame (<100%), got {dmg_values}"
        )
        print(f"  [desktop] DAMAGE_PCT samples={len(dmg_values)} min={min(dmg_values):.1f}%")
        return trace
    finally:
        vm.close()


def run_m8_test(isolation_iso: Path, luma_iso: Path, timeout_sec: float) -> None:
    OUT.mkdir(exist_ok=True)
    session_before = session_snapshot()
    disk_iso = make_disposable_disk()
    disk_desk = make_disposable_disk()
    try:
        iso_trace = run_isolation_crash_suite(isolation_iso, disk_iso, timeout_sec)
        desk_trace = run_desktop_parity_suite(luma_iso, disk_desk, timeout_sec)
        combined = iso_trace + "\n" + desk_trace
        for marker in PARITY_MARKERS:
            assert marker in combined, f"missing M8 parity marker {marker!r}"
        print("PASS: 11 app fault recoveries, clipboard, DnD, resize/snap, damage and one control per app")
    finally:
        for d in (disk_iso, disk_desk):
            if d.exists():
                d.unlink()
        assert session_snapshot() == session_before, "out/session.lfs was modified during test"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--isolation-iso",
        type=Path,
        default=OUT / "Isolation.iso",
        help="Isolation ISO for 11-app ring-3 crash containment (default: out/Isolation.iso)",
    )
    parser.add_argument(
        "--luma-iso",
        type=Path,
        default=OUT / "Luma-0.3.iso",
        help="Desktop ISO for interactive M8 parity tests (default: out/Luma-0.3.iso)",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=45.0,
        help="Boot/step timeout in seconds (default: 45)",
    )
    args = parser.parse_args()
    iso_path = args.isolation_iso if args.isolation_iso.is_absolute() else (ROOT / args.isolation_iso)
    luma_path = args.luma_iso if args.luma_iso.is_absolute() else (ROOT / args.luma_iso)
    run_m8_test(iso_path, luma_path, timeout_sec=args.timeout)
    return 0


if __name__ == "__main__":
    sys.exit(main())
