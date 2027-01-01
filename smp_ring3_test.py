"""Black-box QEMU acceptance test for M5: SMP ring-3 scheduling & AP fault containment."""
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
REQUIRED_MARKERS = (
    "ENTRY",
    "FRAME",
    "TIMER",
    "ECHO",
    "AP1_TSS",
    "CROSS_IPC_OK",
    "AP1_THREAD_OK",
    "AP1_WORK",
    "SMP_RING3_OK",
    "AP_FAULT_CONTAINED",
    "FUTEX_OK",
    "POLL_OK",
    "SPAWN_WAIT_OK",
    "ELF_SUITE_OK",
    "IPC_OK",
    "THREAD_OK",
    "THREAD_REUSE_OK",
    "POOL_OK",
    "VMM_OK",
    "ELF_OK",
    "ELF_LOAD_OK",
    "ACCESS_OK",
    "LINUX_ABI_OK",
    "LINUX_SYSCALLS_OK",
    "DISP_PROTO_OK",
    "FILE_COMMANDS_OK",
    "FAULTS_CONTAINED",
    "WRITER_CRASH_SAFE",
    "GUI_CRASH_SAFE",
    "USER_OK",
    "CODEC_OK",
    "ROUNDTRIPS_512",
    "SYSCALL_OK",
    "VOLUME_UNIT_OK",
)
FORBIDDEN_MARKERS = ("PANIC", "PAGE_FAULT", "AP_FALLBACK", "!")


def collect_markers(trace: str, timings: dict[str, int], elapsed_ms: int) -> None:
    """Only complete lines count. AP1_THREAD_OK cannot satisfy THREAD_OK."""
    for bad in FORBIDDEN_MARKERS:
        if bad in trace:
            raise RuntimeError(f"forbidden marker {bad!r}:\n{trace}")
    for line in trace.split("\n")[:-1]:
        if line in REQUIRED_MARKERS:
            timings.setdefault(line, elapsed_ms)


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


def run_smp_ring3_test(iso_path: Path, attach_volume: bool, timeout_sec: float) -> None:
    if not iso_path.is_file():
        raise FileNotFoundError(f"missing ISO image: {iso_path}")

    qemu_dir = Path(os.getenv("LUMA_QEMU", "C:/Program Files/qemu"))
    qemu_exe = qemu_dir / "qemu-system-x86_64.exe"
    if not qemu_exe.is_file():
        raise FileNotFoundError(f"missing QEMU binary: {qemu_exe}")

    OUT.mkdir(exist_ok=True)
    session_before = session_snapshot()
    run_id = uuid.uuid4().hex
    log_path = OUT / f"smp-ring3-{run_id}.log"
    fw_path = OUT / f"firmware-smp-ring3-{run_id}.fd"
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
        "-smp", "2",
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

    try:
        timings: dict[str, int] = {}
        while len(timings) < len(REQUIRED_MARKERS):
            txt = read_log()
            elapsed = time.perf_counter() - start
            collect_markers(txt, timings, round(elapsed * 1000))
            missing = [m for m in REQUIRED_MARKERS if m not in timings]
            if proc.poll() is not None:
                raise RuntimeError(f"QEMU exited ({proc.returncode}), missing {missing}:\n{txt}")
            if missing and elapsed > timeout_sec:
                raise RuntimeError(f"timed out after {timeout_sec}s waiting for {missing}:\n{txt}")
            time.sleep(0.01)

        for marker, ms in timings.items():
            print(f"  {marker} ({ms} ms)")

        # Verify FRAME / TIMER / input stability after SMP ring-3 & AP fault probes.
        assert proc.stdin is not None
        presented_before = read_log().count("PRESENT\n")
        proc.stdin.write(b"sendkey f3 35\n")
        proc.stdin.flush()
        present_deadline = time.perf_counter() + min(5.0, timeout_sec)
        while True:
            txt = read_log()
            for bad in FORBIDDEN_MARKERS:
                if bad in txt:
                    raise RuntimeError(f"forbidden marker {bad!r} after key probe:\n{txt}")
            if txt.count("PRESENT\n") > presented_before:
                break
            if proc.poll() is not None:
                raise RuntimeError(f"QEMU exited ({proc.returncode}) before PRESENT:\n{txt}")
            if time.perf_counter() > present_deadline:
                raise RuntimeError(f"desktop PRESENT stalled under -smp 2:\n{txt}")
            time.sleep(0.01)

        # Allow one extra tick settle window to catch delayed faults/leaks.
        time.sleep(0.25)
        trace = read_log()
        for bad in FORBIDDEN_MARKERS:
            assert bad not in trace, f"forbidden marker {bad!r} in trace:\n{trace}"
        lines = trace.splitlines()
        idx_entry = lines.index("ENTRY")
        idx_frame = lines.index("FRAME")
        idx_timer = lines.index("TIMER")
        assert idx_entry < idx_frame < idx_timer, (
            f"unexpected ENTRY/FRAME/TIMER order: {idx_entry}, {idx_frame}, {idx_timer}"
        )
        assert lines.count("APP_STOP") >= 3, f"expected >= 3 APP_STOP markers, got {lines.count('APP_STOP')}"
        if proc.poll() is not None:
            raise RuntimeError(f"QEMU exited during input probe ({proc.returncode}):\n{trace}")

        print(
            f"entry {timings['ENTRY']} frame {timings['FRAME']} timer {timings['TIMER']} "
            f"ap1_work={lines.count('AP1_WORK')} present={lines.count('PRESENT')}"
        )
        print("PASS: smp_ring3_test.py verified M5 SMP ring-3, AP fault containment & FRAME/TIMER stability")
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


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--iso",
        type=Path,
        default=OUT / "Isolation.iso",
        help="ISO image to boot under -smp 2 (default: out/Isolation.iso)",
    )
    parser.add_argument(
        "--volume",
        action="store_true",
        help="Attach a disposable 1 MiB test-<uuid>.lfs virtio-blk disk",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=45.0,
        help="Per-run timeout in seconds (default: 45)",
    )
    args = parser.parse_args()
    iso_path = args.iso if args.iso.is_absolute() else (ROOT / args.iso)
    run_smp_ring3_test(iso_path, attach_volume=args.volume, timeout_sec=args.timeout)
    return 0


if __name__ == "__main__":
    sys.exit(main())
