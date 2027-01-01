"""Black-box QEMU acceptance test for M6: POSIX/Linux ELF64 syscalls, futex, poll, execve/wait4 & static freestanding Rust executable."""
import argparse
import os
from pathlib import Path
import subprocess as sp
import sys
import time
import uuid

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "out"
DISK_MARKER = b"LUMA-VM-VOLUME-01\0"

BASE_MARKERS = (
    "ENTRY",
    "FRAME",
    "TIMER",
    "ECHO",
    "VMM_OK",
    "ELF_OK",
    "ELF_LOAD_OK",
    "ACCESS_OK",
    "LINUX_ABI_OK",
    "LINUX_SYSCALLS_OK",
    "FUTEX_OK",
    "POLL_OK",
    "SPAWN_WAIT_OK",
    "ELF_SUITE_OK",
    "USER_OK",
)
SMP_MARKERS = (
    "AP1_TSS",
    "CROSS_IPC_OK",
    "AP1_THREAD_OK",
    "AP1_WORK",
)
FORBIDDEN_MARKERS = ("PANIC", "PAGE_FAULT", "!")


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


def run_once(iso_path: Path, smp: int, attach_volume: bool, timeout_sec: float) -> None:
    if not iso_path.is_file():
        raise FileNotFoundError(f"missing ISO image: {iso_path}")

    qemu_dir = Path(os.getenv("LUMA_QEMU", "C:/Program Files/qemu"))
    qemu_exe = qemu_dir / "qemu-system-x86_64.exe"
    if not qemu_exe.is_file():
        raise FileNotFoundError(f"missing QEMU binary: {qemu_exe}")

    OUT.mkdir(exist_ok=True)
    session_before = session_snapshot()
    run_id = uuid.uuid4().hex
    log_path = OUT / f"elf-posix-{run_id}.log"
    fw_path = OUT / f"firmware-elf-posix-{run_id}.fd"
    disk_path = make_disposable_disk() if attach_volume else None

    log_path.write_bytes(b"")
    fw_path.write_bytes(
        (qemu_dir / "share/edk2-i386-vars.fd").read_bytes()
        + (qemu_dir / "share/edk2-x86_64-code.fd").read_bytes()
    )

    args = [
        str(qemu_exe),
        "-accel", "tcg,thread=single",
        "-m", "192",
        "-smp", str(smp),
        "-nic", "none",
        "-no-reboot",
        "-boot", "d",
        "-vga", "std",
        "-bios", fw_path.as_posix(),
        "-cdrom", iso_path.as_posix(),
        "-debugcon", f"file:{log_path.as_posix()}",
        "-monitor", "stdio",
        "-serial", "none",
        "-display", "none",
    ]
    if disk_path is not None:
        args.extend([
            "-drive", f"file={disk_path.as_posix()},format=raw,if=none,id=local,cache=writeback",
            "-device", "virtio-blk-pci,drive=local,disable-modern=on,addr=06.0,serial=LUMA_LOCAL_V1",
        ])

    required = BASE_MARKERS + (SMP_MARKERS if smp >= 2 else ())
    start = time.perf_counter()
    proc = sp.Popen(
        args,
        cwd=ROOT,
        stdin=sp.PIPE,
        stdout=sp.DEVNULL,
        creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS,
    )

    def read_log() -> str:
        return log_path.read_text(errors="replace")

    def wait_for(mark: str) -> int:
        while True:
            txt = read_log()
            for bad in FORBIDDEN_MARKERS:
                if bad in txt:
                    raise RuntimeError(f"[smp={smp}] forbidden marker {bad!r} before {mark!r}:\n{txt}")
            if mark in txt.split("\n")[:-1]:
                return round((time.perf_counter() - start) * 1000)
            if proc.poll() is not None:
                raise RuntimeError(f"[smp={smp}] QEMU exited ({proc.returncode}) before {mark!r}:\n{txt}")
            if time.perf_counter() - start > timeout_sec:
                raise RuntimeError(f"[smp={smp}] timed out after {timeout_sec}s waiting for {mark!r}:\n{txt}")
            time.sleep(0.01)

    try:
        timings = {}
        for marker in required:
            ms = wait_for(marker)
            timings[marker] = ms
            print(f"  [smp={smp}] {marker} ({ms} ms)")

        # Verify desktop FRAME / TIMER / PS2 liveness after M6 ELF suites.
        assert proc.stdin is not None
        presented_before = read_log().count("PRESENT\n")
        proc.stdin.write(b"sendkey f3 35\n")
        proc.stdin.flush()
        present_deadline = time.perf_counter() + min(5.0, timeout_sec)
        while True:
            txt = read_log()
            for bad in FORBIDDEN_MARKERS:
                if bad in txt:
                    raise RuntimeError(f"[smp={smp}] forbidden marker {bad!r} after key probe:\n{txt}")
            if txt.count("PRESENT\n") > presented_before:
                break
            if proc.poll() is not None:
                raise RuntimeError(f"[smp={smp}] QEMU exited ({proc.returncode}) before PRESENT:\n{txt}")
            if time.perf_counter() > present_deadline:
                raise RuntimeError(f"[smp={smp}] desktop PRESENT stalled after M6 suite:\n{txt}")
            time.sleep(0.01)

        time.sleep(0.25)
        trace = read_log()
        for bad in FORBIDDEN_MARKERS:
            assert bad not in trace, f"[smp={smp}] forbidden marker {bad!r} in trace:\n{trace}"
        for marker in required:
            assert marker in trace.splitlines(), f"[smp={smp}] missing required marker {marker!r}:\n{trace}"

        idx_entry = trace.index("ENTRY")
        idx_frame = trace.index("FRAME")
        idx_timer = trace.index("TIMER")
        assert idx_entry < idx_frame < idx_timer, (
            f"[smp={smp}] unexpected ENTRY/FRAME/TIMER order: {idx_entry}, {idx_frame}, {idx_timer}"
        )

        print(
            f"[smp={smp}] entry {timings['ENTRY']} frame {timings['FRAME']} timer {timings['TIMER']} "
            f"present={trace.splitlines().count("PRESENT")}"
        )
    finally:
        if proc.poll() is None:
            try:
                assert proc.stdin is not None
                proc.stdin.write(b"quit\n")
                proc.stdin.flush()
                proc.wait(3)
            except (BrokenPipeError, sp.TimeoutExpired):
                proc.kill()
                proc.wait()
        if log_path.exists():
            log_path.unlink()
        if fw_path.exists():
            fw_path.unlink()
        if disk_path is not None and disk_path.exists():
            disk_path.unlink()
        assert session_snapshot() == session_before, "out/session.lfs was modified during test"


def run_elf_posix_test(iso_path: Path, smp_mode: str, attach_volume: bool, timeout_sec: float) -> None:
    if smp_mode == "1":
        counts = (1,)
    elif smp_mode == "2":
        counts = (2,)
    else:
        counts = (1, 2)

    for idx, smp in enumerate(counts):
        # Exercise both virtual /dev+/etc fallback (without disk when --volume not forced)
        # and attached disposable volume when --volume is set (or on the second pass).
        use_vol = attach_volume or (len(counts) == 2 and idx == 1)
        run_once(iso_path, smp=smp, attach_volume=use_vol, timeout_sec=timeout_sec)

    print("PASS: elf_posix_test.py verified M6 (FUTEX_OK, POLL_OK, SPAWN_WAIT_OK, ELF_SUITE_OK)")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--iso",
        type=Path,
        default=OUT / "Isolation.iso",
        help="ISO image to boot (default: out/Isolation.iso)",
    )
    parser.add_argument(
        "--smp",
        choices=("1", "2", "both"),
        default="both",
        help="CPU count(s) to verify serially (default: both)",
    )
    parser.add_argument(
        "--volume",
        action="store_true",
        help="Force attaching a disposable 1 MiB test-<uuid>.lfs disk on every run",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=45.0,
        help="Per-boot timeout in seconds (default: 45)",
    )
    args = parser.parse_args()
    iso_path = args.iso if args.iso.is_absolute() else (ROOT / args.iso)
    run_elf_posix_test(iso_path, smp_mode=args.smp, attach_volume=args.volume, timeout_sec=args.timeout)
    return 0


if __name__ == "__main__":
    sys.exit(main())
