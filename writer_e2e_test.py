"""End-to-end interactive Writer test (edit, Ctrl+Z undo, Ctrl+Y redo, Ctrl+S save, cold reboot)."""
from pathlib import Path
import os
import subprocess as sp
import sys
import time
import uuid
import zlib

from PIL import Image

os.chdir(Path(__file__).resolve().parent)

from checks import win_pos

SECTOR = 512
SNAP_SIZE = 23040
VOL_MARKER = b"LUMA-VM-VOLUME-01\0"
VOL_BYTES = 1048576
BAD_MARKERS = ("PANIC", "PAGE_FAULT", "!", "SAVE_ERROR")


def make_firmware(q: Path, fw_path: Path) -> None:
    fw_path.write_bytes(
        (q / "share/edk2-i386-vars.fd").read_bytes()
        + (q / "share/edk2-x86_64-code.fd").read_bytes()
    )


def verify_ink(ppm_path: Path, app_idx: int, expected: str, *, light_bg: bool) -> None:
    atlas = Path("out/font").read_bytes()
    with Image.open(ppm_path) as im:
        img = im.convert("L")
        W, H = img.size
    wx, wy, _, _ = win_pos(W, H, app_idx)
    x, y = wx + 24, wy + 100
    for ch in expected:
        off = (ord(ch) - 32) * 1153
        adv = atlas[off]
        hits, total = 0, 0
        peak = 255 if light_bg else 0
        for j in range(20):
            for k in range(1, adv):
                luma = img.getpixel((x + k, y + j))
                peak = min(peak, luma) if light_bg else max(peak, luma)
                if atlas[off + 1 + j * 32 + k] > 180:
                    total += 1
                    nb = [
                        img.getpixel((x + k + dk, y + j + dj))
                        for dj in (-1, 0, 1)
                        for dk in (-2, -1, 0, 1)
                    ]
                    if (min(nb) < 145) if light_bg else (max(nb) > 125):
                        hits += 1
        assert total > 0 and hits * 10 >= total * 9, (ppm_path.name, ch, hits, total, x, y, W, H)
        assert (peak < 100) if light_bg else (peak > 180), (ppm_path.name, ch, peak, x, y, W, H)
        x += adv


def verify_disk_snapshot(disk: Path, name: bytes, expected_content: bytes) -> int:
    data = disk.read_bytes()
    snapshots = []
    for slot, base in enumerate((8, 56)):
        head = data[base * SECTOR : (base + 1) * SECTOR]
        if head[:8] == b"\0" * 8:
            continue
        assert head[:8] == b"LUMA-FS1", f"unexpected magic in slot {slot}: {head[:8]!r}"
        seq = int.from_bytes(head[8:16], "little")
        assert seq > 0 and seq % 2 == slot, (slot, seq)
        assert head[24] == 1, f"unexpected format version {head[24]}"
        assert zlib.crc32(head[:20]) == int.from_bytes(head[20:24], "little"), f"bad header CRC in slot {slot}"
        body = data[(base + 1) * SECTOR : (base + 1) * SECTOR + SNAP_SIZE]
        assert zlib.crc32(body) == int.from_bytes(head[16:20], "little"), f"bad body CRC in slot {slot}"
        snapshots.append((seq, body))
    assert snapshots, "no LUMA-FS1 snapshots found on disk"
    seq, body = max(snapshots, key=lambda item: item[0])
    # Autosave commits each presented edit. The previous generation must
    # contain the undone document, independently of the key event markers.
    assert len(snapshots) == 2, snapshots[0][0]
    prev_seq, prev = min(snapshots, key=lambda item: item[0])
    assert prev_seq + 1 == seq
    previous = next(prev[i:i+2080] for i in range(0, 8*2080, 2080)
                    if prev[i] == len(name) and prev[i+4:i+4+len(name)] == name)
    size = int.from_bytes(previous[2:4], 'little')
    assert previous[32:32+size] == b'ab', 'undo did not persist the previous text'
    rec = next(
        (
            body[i : i + 2080]
            for i in range(0, 8 * 2080, 2080)
            if body[i] == len(name) and body[i + 4 : i + 4 + len(name)] == name
        ),
        None,
    )
    assert rec is not None, f"file record {name!r} missing in latest snapshot seq={seq}"
    assert rec[1] & 1 == 0, "file record unexpectedly trashed"
    assert rec[1] & 4 == 0, "file record unexpectedly compressed"
    length = int.from_bytes(rec[2:4], "little")
    content = rec[32 : 32 + length]
    assert content == expected_content, (content, expected_content)
    return seq


class QemuSession:
    def __init__(self, q: Path, fw_path: Path, disk: Path, log_path: Path) -> None:
        self.log_path = log_path
        self.log_path.write_bytes(b"")
        make_firmware(q, fw_path)
        args = [
            str(q / "qemu-system-x86_64.exe"),
            "-accel",
            "tcg,thread=single",
            "-m",
            "192",
            "-smp",
            "1",
            "-nic",
            "none",
            "-no-reboot",
            "-boot",
            "d",
            "-vga",
            "std",
            "-bios",
            fw_path.as_posix(),
            "-cdrom",
            "out/Luma-0.3.iso",
            "-drive",
            f"file={disk.as_posix()},format=raw,if=none,id=local,cache=writeback",
            "-device",
            "virtio-blk-pci,drive=local,disable-modern=on,addr=06.0,serial=LUMA_LOCAL_V1",
            "-debugcon",
            "file:" + log_path.as_posix(),
            "-monitor",
            "stdio",
            "-serial",
            "none",
            "-display",
            "none",
        ]
        self.start = time.perf_counter()
        self.proc = sp.Popen(
            args,
            stdin=sp.PIPE,
            stdout=sp.DEVNULL,
            creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS,
        )

    def read_log(self) -> str:
        return self.log_path.read_text(errors="replace")

    def check_clean(self, txt: str) -> None:
        for bad in BAD_MARKERS:
            if bad in txt:
                raise RuntimeError(f"forbidden trace marker {bad!r} in log:\n{txt}")

    def send(self, cmd: str) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write((cmd + "\n").encode())
        self.proc.stdin.flush()

    def wait_mark(self, mark: str, *, offset: int = 0, timeout: float = 25.0) -> int:
        deadline = self.start + timeout
        while True:
            txt = self.read_log()
            self.check_clean(txt)
            if mark in txt[offset:]:
                return round((time.perf_counter() - self.start) * 1000)
            if self.proc.poll() is not None or time.perf_counter() > deadline:
                raise RuntimeError(f"timed out waiting for {mark!r}\n{txt}")
            time.sleep(0.005)

    def volume_key(self, key: str) -> None:
        presented = self.read_log().count("PRESENT\n")
        self.send(f"sendkey {key} 35")
        deadline = time.perf_counter() + 4.0
        time.sleep(0.06)
        while True:
            txt = self.read_log()
            self.check_clean(txt)
            if txt.count("PRESENT\n") > presented:
                return
            if self.proc.poll() is not None or time.perf_counter() > deadline:
                raise RuntimeError(f"missing presentation for {key}\n{txt}")
            time.sleep(0.01)

    def screendump(self, ppm_path: Path) -> None:
        if ppm_path.exists():
            ppm_path.unlink()
        time.sleep(0.35)
        self.send("screendump " + ppm_path.as_posix())
        deadline = time.perf_counter() + 4.0
        last_size = -1
        while time.perf_counter() < deadline:
            if ppm_path.exists():
                sz = ppm_path.stat().st_size
                if sz > 0 and sz == last_size:
                    return
                last_size = sz
            time.sleep(0.05)
        raise RuntimeError(f"screendump {ppm_path} did not complete")

    def close(self) -> str:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(3)
            except (BrokenPipeError, sp.TimeoutExpired):
                self.proc.kill()
                self.proc.wait()
        return self.read_log()


def main() -> int:
    q = Path(os.getenv("LUMA_QEMU", "C:/Program Files/qemu"))
    tag = uuid.uuid4().hex
    disk = Path("out") / f"test-{tag}.lfs"
    fw_path = Path("out/firmware-writer-e2e.fd")
    log_path = Path("out/writer-e2e.log")
    ppm_phase1 = Path("out/writer-e2e.ppm")
    ppm_phase2 = Path("out/writer-e2e-reboot.ppm")

    assert not disk.exists()
    with disk.open("xb") as f:
        f.write(VOL_MARKER)
        f.truncate(VOL_BYTES)

    phase1_trace = ""
    phase2_trace = ""
    vm: QemuSession | None = None

    try:
        # Phase 1: Interactive Edit -> Ctrl+Z -> Ctrl+Y -> Ctrl+S
        vm = QemuSession(q, fw_path, disk, log_path)
        for mark in ("ENTRY", "FRAME", "TIMER", "EMPTY_VOLUME"):
            vm.wait_mark(mark)

        for key in "n t e s t ret ret".split():
            vm.volume_key(key)
        p1_so_far = vm.read_log()
        assert "FILE\n" in p1_so_far, p1_so_far
        assert "Writer\n" in p1_so_far, p1_so_far

        open_offset = len(p1_so_far)
        for key in "a b c".split():
            vm.volume_key(key)
        after_abc = vm.read_log()
        edit_count = after_abc[open_offset:].count("EDIT\n")
        assert edit_count == 3, (edit_count, after_abc[open_offset:])

        undo_offset = len(after_abc)
        vm.volume_key("ctrl-z")
        vm.wait_mark("UNDO\n", offset=undo_offset)

        redo_offset = len(vm.read_log())
        vm.volume_key("ctrl-y")
        vm.wait_mark("REDO\n", offset=redo_offset)

        save_offset = len(vm.read_log())
        vm.volume_key("ctrl-s")
        vm.wait_mark("SAVE_KEY\n", offset=save_offset)

        phase1_mid = vm.read_log()
        commit_count = phase1_mid.count("COMMIT\n")
        assert commit_count >= 1, phase1_mid

        vm.screendump(ppm_phase1)
        verify_ink(ppm_phase1, 1, "abc", light_bg=False)
        phase1_trace = vm.close()
        vm = None
        for bad in BAD_MARKERS:
            assert bad not in phase1_trace, (bad, phase1_trace)

        # Phase 2: Disk CRC32 & Cold Reboot Persistence
        seq = verify_disk_snapshot(disk, b"test", b"abc")

        vm = QemuSession(q, fw_path, disk, log_path)
        for mark in ("ENTRY", "FRAME", "TIMER", "RESTORED"):
            vm.wait_mark(mark)

        for key in "f3 c a t spc t e s t ret".split():
            vm.volume_key(key)
        vm.wait_mark("SHELL\n")
        vm.screendump(ppm_phase2)
        verify_ink(ppm_phase2, 2, "abc", light_bg=False)

        # Trashing the active document selects another file implicitly.
        # Undo there must never restore bytes from the discarded document.
        start = len(vm.read_log())
        for key in "e d i t spc t e s t ret x f3 t r a s h spc t e s t ret f2".split():
            vm.volume_key(key)
        changes = vm.read_log()[start:]
        assert changes.count("Writer\n") == 2 and changes.count("EDIT\n") == 1, changes
        assert changes.count("COMMIT\n") >= 2, changes
        start = len(vm.read_log())
        vm.volume_key("ctrl-z")
        tail = vm.read_log()[start:]
        assert "UNDO\n" not in tail and "COMMIT\n" not in tail, tail
        phase2_trace = vm.close()
        vm = None
        for bad in BAD_MARKERS:
            assert bad not in phase2_trace, (bad, phase2_trace)

        print(
            f"PASS: writer_e2e_test "
            f"(edits={edit_count}, undo=1, redo=1, save_key=1, commits={commit_count}, "
            f"disk_seq={seq}, reboot=RESTORED+cat:abc, cross_document_undo=blocked)"
        )
        return 0
    finally:
        if vm is not None:
            vm.close()
        for tmp in (disk, fw_path, ppm_phase1, ppm_phase2):
            if tmp.exists():
                tmp.unlink()


if __name__ == "__main__":
    raise SystemExit(main())
