"""Offline interrupted-write fixtures on disposable VM files, never session.lfs."""
from pathlib import Path
import os
import subprocess
import sys
import uuid
import zlib

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "out"
SECTOR = 512
OLD, NEW = 8 * SECTOR, 56 * SECTOR
SIZE = 23040


def boot(phase, image=None):
    tag = uuid.uuid4().hex
    disk = OUT / f"test-{tag}.lfs"
    if disk.resolve() != disk or disk.exists():
        raise RuntimeError("unexpected test disk path")
    if image is not None:
        with disk.open("xb") as stream:
            stream.write(image)
    run = subprocess.run(
        [sys.executable, "-B", "vm.py", "volume", phase],
        cwd=ROOT, env=dict(os.environ, LUMA_TEST_ID=tag),
        capture_output=True, text=True, timeout=45,
    )
    trace = run.stdout.splitlines()
    if run.returncode or "VIRTIO_BLK" not in trace or "SAVE_ERROR" in trace:
        raise RuntimeError(run.stdout + run.stderr)
    return trace, disk.read_bytes()


def check(label, image, expected, edit=False):
    # configure drives the real Software UI. REMOVED proves a mutation was attempted.
    trace, after = boot("configure" if edit else "remount", image)
    print(label, "commits", trace.count("COMMIT"), "unchanged", after == image, flush=True)
    if (not set(expected).issubset(trace) or after != image or "COMMIT" in trace
            or (edit and "REMOVED" not in trace)):
        raise RuntimeError(f"{label}: {trace}")


def main():
    trace, original = boot("record")
    if trace.count("COMMIT") != 3:
        raise RuntimeError(trace)
    for offset, generation in ((OLD, 2), (NEW, 3)):
        header = original[offset:offset + SECTOR]
        if header[:8] != b"LUMA-FS1" or header[24] != 1 or int.from_bytes(header[8:16], "little") != generation:
            raise RuntimeError("unexpected snapshot layout")

    future = bytearray(original)
    future[NEW + 24] = 2
    check("unknown version", future, ["UNSUPPORTED_VOLUME", "VOLUME_ERROR"], edit=True)

    torn = bytearray(original)
    torn[NEW + 12:NEW + SECTOR] = bytes(SECTOR - 12)
    check("torn commit", torn, ["RECOVERED", "SHELL"])

    # A partial body write with the old header still on disk.
    partial = bytearray(original)
    # Locate the changed sector instead of assuming a fixed file slot.
    start = next(i for i in range(SECTOR, SIZE + SECTOR, SECTOR)
                 if original[OLD+i:OLD+i+SECTOR] != original[NEW+i:NEW+i+SECTOR])
    partial[NEW+start:NEW+start+SECTOR] = original[OLD+start:OLD+start+SECTOR]
    check("mixed body", partial, ["RECOVERED", "SHELL"])
    partial[OLD + SECTOR] ^= 1
    check("both damaged", partial, ["VOLUME_ERROR"], edit=True)

    legacy = bytearray(original)
    legacy[OLD:OLD + SECTOR] = bytes(SECTOR)
    legacy[NEW + 24] = 0
    for start, end, target in ((NEW + SECTOR, NEW + SECTOR + 17408, NEW + 16),
                               (NEW, NEW + 20, NEW + 20)):
        legacy[target:target + 4] = zlib.crc32(legacy[start:end]).to_bytes(4, "little")
    check("legacy checksum", legacy, ["RESTORED", "SHELL"])


if __name__ == "__main__":
    main()
