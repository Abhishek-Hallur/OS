"""Black-box QEMU acceptance test for M7: LumaFS v2, multi-size disks, cold reboots & torn WAL recovery."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import time
import uuid
import zlib

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "out"

SECTOR = 512
BLK_SIZE = 4096
DISK_MARKER = b"LUMA-VM-VOLUME-01\0"
PROBE_MARKER = b"LUMA-FSV2-TEST\0"

# SPEC §2.4 LumaFS v2 Zone B geometry (LBAs 128..capacity).
SB_PRIMARY_LBA = 128
SB_MIRROR_LBA = 129
WAL_START_LBA = 136
WAL_SECTORS = 64  # 8 x 4096-byte WAL blocks (LBAs 136..199)
DATA_START_LBA = 200
LUMAV2_MAGIC = b"LUMAV2\x00\x00"

V2_SUITE_MARKERS = (
    "ENTRY",
    "FRAME",
    "TIMER",
    "VIRTIO_BLK",
    "FS_V2_DIRS_OK",
    "FS_V2_LARGE_OK",
    "FS_V2_TAR_OK",
    "FS_V2_TORN_RECOVERED",
)
REBOOT_MARKERS = (
    "ENTRY",
    "FRAME",
    "TIMER",
    "VIRTIO_BLK",
    "FS_V2_DIRS_OK",
)
FORBIDDEN_MARKERS = (
    "PANIC",
    "PAGE_FAULT",
    "!",
    "SAVE_ERROR",
    "VOLUME_ERROR",
    "UNSUPPORTED_VOLUME",
)


def session_snapshot() -> tuple[int, int] | None:
    session = OUT / "session.lfs"
    if not session.exists():
        return None
    st = session.stat()
    return (st.st_size, st.st_mtime_ns)


def new_disposable_disk(size_bytes: int) -> Path:
    if size_bytes < 1048576 or size_bytes % SECTOR != 0:
        raise ValueError(f"invalid disk size: {size_bytes}")
    tag = uuid.uuid4().hex
    disk = OUT / f"test-{tag}.lfs"
    if disk.resolve() != disk or disk.is_symlink() or disk.exists():
        raise RuntimeError(f"unexpected disposable disk path: {disk}")
    with disk.open("xb") as f:
        f.write(DISK_MARKER)
        f.seek(127 * SECTOR)
        f.write(PROBE_MARKER)
        f.truncate(size_bytes)
    st = disk.stat()
    if not disk.is_file() or st.st_nlink != 1 or st.st_size != size_bytes:
        raise RuntimeError(f"invalid disposable disk: {disk}")
    return disk


def clone_disposable_disk(src: Path) -> Path:
    tag = uuid.uuid4().hex
    dst = OUT / f"test-{tag}.lfs"
    if dst.resolve() != dst or dst.is_symlink() or dst.exists():
        raise RuntimeError(f"unexpected cloned disk path: {dst}")
    shutil.copyfile(src, dst)
    st = dst.stat()
    if not dst.is_file() or st.st_nlink != 1:
        raise RuntimeError(f"invalid cloned disk: {dst}")
    return dst


def verify_lumav2_on_disk(disk: Path, expected_size: int) -> None:
    if not disk.is_file() or disk.stat().st_size != expected_size:
        raise AssertionError(
            f"unexpected disk size for {disk}: {disk.stat().st_size} != {expected_size}"
        )
    data = disk.read_bytes()
    assert data[:len(DISK_MARKER)] == DISK_MARKER, "sector 0 marker corrupted"

    sb0 = data[SB_PRIMARY_LBA * SECTOR:(SB_PRIMARY_LBA + 1) * SECTOR]
    sb1 = data[SB_MIRROR_LBA * SECTOR:(SB_MIRROR_LBA + 1) * SECTOR]
    assert sb0[:8] == LUMAV2_MAGIC and sb0 == sb1, "superblock pair missing or unrepaired"
    assert int.from_bytes(sb0[60:64], "little") == zlib.crc32(sb0[:60]), "invalid superblock CRC"
    assert int.from_bytes(sb0[16:20], "little") == (expected_size - DATA_START_LBA * SECTOR) // BLK_SIZE
    for lba in (WAL_START_LBA, WAL_START_LBA + WAL_SECTORS - 8):
        assert not any(data[lba * SECTOR:lba * SECTOR + BLK_SIZE]), f"uncleared WAL at LBA {lba}"

    # Verify Zone A (LBAs 8..=104) LUMA-FS1 & LUMA-DSP compatibility is never corrupted.
    for slot, lba in ((0, 8), (1, 56)):
        hdr = data[lba * SECTOR:(lba + 1) * SECTOR]
        if any(hdr):
            assert hdr[:8] == b"LUMA-FS1", f"unexpected Zone A signature at LBA {lba}: {hdr[:8]!r}"
            assert hdr[24] == 1, f"unexpected Zone A format version at LBA {lba}: {hdr[24]}"
            seq = int.from_bytes(hdr[8:16], "little")
            assert seq > 0 and seq % 2 == slot, f"invalid Zone A seq {seq} at slot {slot}"
            body = data[(lba + 1) * SECTOR:(lba + 1) * SECTOR + 23040]
            assert int.from_bytes(hdr[20:24], "little") == zlib.crc32(hdr[:20]), (
                f"Zone A header CRC mismatch at LBA {lba}"
            )
            assert int.from_bytes(hdr[16:20], "little") == zlib.crc32(body), (
                f"Zone A body CRC mismatch at LBA {lba}"
            )
    dsp = data[104 * SECTOR:105 * SECTOR]
    if any(dsp):
        assert dsp[:8] == b"LUMA-DSP", f"unexpected LBA 104 signature: {dsp[:8]!r}"
        assert int.from_bytes(dsp[12:16], "little") == zlib.crc32(dsp[:12]), "LBA 104 CRC mismatch"


def boot_qemu(
    label: str,
    iso_path: Path,
    disk_path: Path,
    required_markers: tuple[str, ...],
    timeout_sec: float,
    *,
    forbidden_markers: tuple[str, ...] = FORBIDDEN_MARKERS,
) -> str:
    qemu_dir = Path(os.getenv("LUMA_QEMU", "C:/Program Files/qemu"))
    qemu_exe = qemu_dir / "qemu-system-x86_64.exe"
    if not qemu_exe.is_file():
        raise FileNotFoundError(f"missing QEMU binary: {qemu_exe}")

    run_id = uuid.uuid4().hex
    log_path = OUT / f"fs-v2-{run_id}.log"
    fw_path = OUT / f"firmware-fs-v2-{run_id}.fd"
    log_path.write_bytes(b"")
    fw_path.write_bytes(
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
        "-bios", fw_path.as_posix(),
        "-cdrom", iso_path.as_posix(),
        "-drive", f"file={disk_path.as_posix()},format=raw,if=none,id=local,cache=writeback",
        "-device", "virtio-blk-pci,drive=local,disable-modern=on,addr=06.0,serial=LUMA_LOCAL_V1",
        "-debugcon", f"file:{log_path.as_posix()}",
        "-monitor", "stdio",
        "-serial", "none",
        "-display", "none",
    ]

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
            for bad in forbidden_markers:
                if bad in txt:
                    raise RuntimeError(f"[{label}] forbidden marker {bad!r} before {mark!r}:\n{txt}")
            if mark in txt:
                return round((time.perf_counter() - start) * 1000)
            if proc.poll() is not None:
                raise RuntimeError(f"[{label}] QEMU exited ({proc.returncode}) before {mark!r}:\n{txt}")
            if time.perf_counter() - start > timeout_sec:
                raise RuntimeError(f"[{label}] timed out after {timeout_sec}s waiting for {mark!r}:\n{txt}")
            time.sleep(0.01)

    try:
        timings = {}
        for marker in required_markers:
            timings[marker] = wait_for(marker)
        time.sleep(0.25)
        trace = read_log()
        for bad in forbidden_markers:
            assert bad not in trace, f"[{label}] forbidden marker {bad!r} in trace:\n{trace}"
        for marker in required_markers:
            assert marker in trace, f"[{label}] missing marker {marker!r}:\n{trace}"
        assert trace.index("ENTRY") < trace.index("FRAME") < trace.index("TIMER"), (
            f"[{label}] unexpected ENTRY/FRAME/TIMER order"
        )
        print(
            f"[{label}] PASS entry={timings['ENTRY']}ms frame={timings['FRAME']}ms timer={timings['TIMER']}ms"
        )
        return trace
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


def inject_torn_primary_superblock(disk: Path) -> None:
    """Simulate power loss wiping primary superblock LBA 128 while mirror LBA 129 stays intact."""
    with disk.open("r+b") as f:
        f.seek(SB_PRIMARY_LBA * SECTOR)
        f.write(b"\xff" * 64 + b"\x00" * (SECTOR - 64))


def inject_torn_tx_begin(disk: Path) -> None:
    """Simulate power loss mid TX_BEGIN in WAL (LBA 136): non-zero partial header without commit."""
    with disk.open("r+b") as f:
        f.seek(WAL_START_LBA * SECTOR)
        payload = bytearray(SECTOR)
        payload[:16] = b"TX_BEGIN_TORN\x00\x01\x00"
        payload[16:32] = b"\xde\xad\xbe\xef" * 4
        f.write(payload)


def inject_torn_tx_commit(disk: Path) -> None:
    """A correct begin and payload with a corrupted commit CRC in the last block."""
    with disk.open("r+b") as f:
        payload = bytes([0x55]) * BLK_SIZE
        begin = bytearray(BLK_SIZE)
        begin[:8] = b"LUMAWALB"
        begin[8:16] = (99).to_bytes(8, "little")
        begin[16:20] = (1).to_bytes(4, "little")
        begin[20:24] = (200).to_bytes(4, "little")
        begin[44:48] = zlib.crc32(payload).to_bytes(4, "little")
        begin[68:72] = zlib.crc32(begin[:68]).to_bytes(4, "little")
        commit = bytearray(BLK_SIZE)
        commit[:8] = b"LUMAWALC"
        commit[8:68] = begin[8:68]
        commit[-4:] = (zlib.crc32(commit[:-4]) ^ 1).to_bytes(4, "little")
        f.seek(WAL_START_LBA * SECTOR)
        f.write(begin)
        f.write(payload)
        f.seek((WAL_START_LBA + WAL_SECTORS - 8) * SECTOR)
        f.write(commit)


def inject_torn_checkpoint(disk: Path) -> None:
    """Simulate power loss mid-checkpoint across WAL tail & final WAL block (LBA 192..199)."""
    with disk.open("r+b") as f:
        f.seek((WAL_START_LBA + WAL_SECTORS - 8) * SECTOR)
        half = bytearray(BLK_SIZE)
        half[:32] = b"TX_CHKPT_PARTIAL\x00\x00\x00\x03" + b"\x55" * 12
        half[512:1024] = b"\x5a" * 512
        f.write(half)


def inject_zone_a_fs2_guard(disk: Path) -> None:
    """Write an unknown LUMA-FS2 header at Zone A LBA 56 while preserving Zone B LUMAV2."""
    raw = bytearray(disk.read_bytes())
    off = 56 * SECTOR
    raw[off:off + 8] = b"LUMA-FS2"
    raw[off + 8:off + 16] = (3).to_bytes(8, "little")
    raw[off + 20:off + 24] = zlib.crc32(raw[off:off + 20]).to_bytes(4, "little")
    disk.write_bytes(raw)


def run_size_and_persistence_suite(iso_path: Path, size_bytes: int, timeout_sec: float) -> Path | None:
    label_mb = f"{size_bytes // 1048576}MiB"
    disk = new_disposable_disk(size_bytes)
    keep_for_torn = False
    try:
        boot_qemu(f"{label_mb}:cold1", iso_path, disk, V2_SUITE_MARKERS, timeout_sec)
        verify_lumav2_on_disk(disk, size_bytes)
        boot_qemu(f"{label_mb}:cold2-reboot", iso_path, disk, REBOOT_MARKERS, timeout_sec)
        verify_lumav2_on_disk(disk, size_bytes)
        if size_bytes == 1048576:
            keep_for_torn = True
            return disk
        return None
    finally:
        if not keep_for_torn and disk.exists():
            disk.unlink()


def run_fs_v2_test(iso_path: Path, luma_iso_path: Path, timeout_sec: float) -> None:
    if not iso_path.is_file():
        raise FileNotFoundError(f"missing ISO image: {iso_path}")

    OUT.mkdir(exist_ok=True)
    session_before = session_snapshot()
    base_1m_disk = None
    extra_disks: list[Path] = []
    try:
        # 1. Verify 1 MiB (1048576 B) disk: cold boot + host LUMAV2 check + cold reboot.
        base_1m_disk = run_size_and_persistence_suite(iso_path, 1048576, timeout_sec)
        assert base_1m_disk is not None

        # 2. Verify torn-write WAL & superblock recovery on disposable copies across cold reboots.
        torn_cases = (
            ("torn-primary-sb", inject_torn_primary_superblock),
            ("torn-tx-begin", inject_torn_tx_begin),
            ("torn-tx-commit", inject_torn_tx_commit),
            ("torn-checkpoint", inject_torn_checkpoint),
        )
        for name, mutator in torn_cases:
            copy_disk = clone_disposable_disk(base_1m_disk)
            extra_disks.append(copy_disk)
            mutator(copy_disk)
            boot_qemu(name, iso_path, copy_disk, REBOOT_MARKERS, timeout_sec)
            verify_lumav2_on_disk(copy_disk, 1048576)
            data_offset = DATA_START_LBA * SECTOR
            assert copy_disk.read_bytes()[data_offset:] == base_1m_disk.read_bytes()[data_offset:], (
                f"{name} damaged committed data or replayed an invalid transaction"
            )

        # 3. Verify Zone A read-only mount & LUMA-FS2 write-guard protects Zone B if Luma-0.3.iso exists.
        if luma_iso_path.is_file():
            ro_disk = clone_disposable_disk(base_1m_disk)
            extra_disks.append(ro_disk)
            ro_before = ro_disk.read_bytes()
            boot_qemu(
                "zone-a-ro-mount",
                luma_iso_path,
                ro_disk,
                ("ENTRY", "FRAME", "TIMER", "VIRTIO_BLK"),
                timeout_sec,
            )
            assert ro_disk.read_bytes() == ro_before, "Storage::mount() mutated disk during read-only boot"

            guard_disk = clone_disposable_disk(base_1m_disk)
            extra_disks.append(guard_disk)
            inject_zone_a_fs2_guard(guard_disk)
            guard_before = guard_disk.read_bytes()
            boot_qemu(
                "zone-a-fs2-guard",
                luma_iso_path,
                guard_disk,
                ("ENTRY", "FRAME", "TIMER", "VIRTIO_BLK", "UNSUPPORTED_VOLUME", "VOLUME_ERROR"),
                timeout_sec,
                forbidden_markers=("PANIC", "PAGE_FAULT", "!", "COMMIT", "DISK_PREF_SAVED"),
            )
            assert guard_disk.read_bytes() == guard_before, (
                "LUMA-FS2 Zone A write-guard failed to prevent disk mutation"
            )
        else:
            print(f"note: skipping Zone A read-only/guard check ({luma_iso_path} not present)")

        # 4. Verify larger disposable disks: 2 MiB and 4 MiB + cold reboots.
        for size_bytes in (2 * 1048576, 4 * 1048576):
            run_size_and_persistence_suite(iso_path, size_bytes, timeout_sec)

        print("PASS: fs_v2_test.py verified LumaFS v2 (1/2/4 MiB, cold reboots, LUMAV2, Zone A compat, 4 torn WAL recoveries)")
    finally:
        for td in extra_disks:
            if td.exists():
                td.unlink()
        if base_1m_disk is not None and base_1m_disk.exists():
            base_1m_disk.unlink()
        assert session_snapshot() == session_before, "out/session.lfs was modified during test"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--iso",
        type=Path,
        default=OUT / "Isolation.iso",
        help="ISO image to boot (default: out/Isolation.iso)",
    )
    parser.add_argument(
        "--luma-iso",
        type=Path,
        default=OUT / "Luma-0.3.iso",
        help="Standard desktop ISO for Zone A read-only/write-guard checks (default: out/Luma-0.3.iso)",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=45.0,
        help="Per-boot timeout in seconds (default: 45)",
    )
    args = parser.parse_args()
    iso_path = args.iso if args.iso.is_absolute() else (ROOT / args.iso)
    luma_iso_path = args.luma_iso if args.luma_iso.is_absolute() else (ROOT / args.luma_iso)
    run_fs_v2_test(iso_path, luma_iso_path, timeout_sec=args.timeout)
    return 0


if __name__ == "__main__":
    sys.exit(main())
