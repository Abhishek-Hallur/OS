"""Offline QEMU verification of virtio-net + smoltcp (DHCPv4, ARP, UDP/TCP)."""
from pathlib import Path
import os
import subprocess as sp
import sys
import time
import uuid

os.chdir(Path(__file__).resolve().parent)

q = Path(os.getenv("LUMA_QEMU", "C:/Program Files/qemu"))
log = Path("out/net-test.log")
log.write_bytes(b"")

Path("out/firmware-net.fd").write_bytes(
    (q / "share/edk2-i386-vars.fd").read_bytes()
    + (q / "share/edk2-x86_64-code.fd").read_bytes()
)

tag = uuid.uuid4().hex
disk = Path("out") / f"test-{tag}.lfs"
assert not disk.exists()
marker = b"LUMA-VM-VOLUME-01\0"
with disk.open("xb") as f:
    f.write(marker)
    f.truncate(1048576)

args = [
    str(q / "qemu-system-x86_64.exe"),
    "-accel",
    "tcg,thread=single",
    "-m",
    "192",
    "-smp",
    "1",
    "-netdev",
    "user,id=net0,restrict=on",
    "-device",
    "virtio-net-pci,netdev=net0,disable-modern=on,addr=07.0,mac=52:54:00:12:34:56",
    "-no-reboot",
    "-boot",
    "d",
    "-vga",
    "std",
    "-bios",
    "out/firmware-net.fd",
    "-cdrom",
    "out/Luma-0.3.iso",
    "-drive",
    f"file={disk.as_posix()},format=raw,if=none,id=local,cache=writeback",
    "-device",
    "virtio-blk-pci,drive=local,disable-modern=on,addr=06.0,serial=LUMA_LOCAL_V1",
    "-debugcon",
    "file:" + log.as_posix(),
    "-monitor",
    "stdio",
    "-serial",
    "none",
    "-display",
    "none",
]

start = time.perf_counter()
p = sp.Popen(
    args,
    stdin=sp.PIPE,
    stdout=sp.DEVNULL,
    creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS,
)


def wait(mark: str) -> int:
    while mark not in log.read_text():
        txt = log.read_text()
        if "PANIC" in txt or "PAGE_FAULT" in txt or "!" in txt or p.poll() is not None or time.perf_counter() - start > 25:
            raise RuntimeError(f"missing {mark!r}\n{txt}")
        time.sleep(0.01)
    return round((time.perf_counter() - start) * 1000)


try:
    for marker_name in (
        "ENTRY",
        "VIRTIO_NET",
        "52:54:00:12:34:56",
        "NET_DHCP_OK",
        "NET_ARP_OK",
        "NET_UDP_TCP_OK",
        "FRAME",
        "TIMER",
    ):
        ms = wait(marker_name)
        print(f"{marker_name} ({ms} ms)")

    trace = log.read_text()
    for bad in ("PANIC", "PAGE_FAULT", "!"):
        assert bad not in trace, (bad, trace)
    print("PASS: virtio-net + smoltcp offline test")
finally:
    if p.poll() is None:
        try:
            p.stdin.write(b"quit\n")
            p.stdin.flush()
            p.wait(2)
        except (BrokenPipeError, sp.TimeoutExpired):
            p.kill()
            p.wait()
    print(log.read_text())
    if disk.exists():
        disk.unlink()
    fw = Path("out/firmware-net.fd")
    if fw.exists():
        fw.unlink()
