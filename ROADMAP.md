# Luma OS — Acceleration Roadmap

This roadmap records the concrete 7-point strategy for closing the gap with desktop Linux while preserving the original Rust/x86-64 Luma kernel.

## 1. CI-First Testing (No Heavy Laptop Workloads)
- Heavy builds, full `validate.py`, SMP, storage recovery, and 16-profile display matrix suites run on GitHub Actions (`.github/workflows/guest.yml`) on `push` to `main` / `review` and `pull_request`.
- Local work stays limited to focused editing and quick single checks (`build.py`, `verify.py`, `isolation`).

## 2. Adopt Battle-Tested MIT/BSD/Apache Crates
Current builds invoke `rustc.exe` directly via `build.py` (zero external Rust crates). As each subsystem moves to a `Cargo.toml` workspace:
- **Networking:** `smoltcp` (Ethernet, ARP, IPv4/IPv6, UDP, TCP, DHCP, DNS) over `virtio-net`.
- **Filesystem:** `fatfs` or an extent-based journaled FS crate replacing fixed flat 8-slot snapshots.
- **Cryptography:** `ed25519-dalek`, `sha2`, and `rustls` for signed updates and TLS (never custom crypto).
- **Text & 2D graphics:** `fontdue` / `tiny-skia` to replace multi-MB pre-baked bitmap font atlases (cuts EFI size from ~5 MB back toward ~1.5 MB and reduces boot time).

## 3. Linux Static ELF64 + `musl` First
- **Foundation implemented:** `src/elf.rs` (strict static ELF64 x86-64 validator enforcing bounds, alignment, non-overlap, entry containment, and W^X) and `src/linux.rs` (canonical Linux x86-64 syscall table returning `-ENOSYS` for unimplemented calls).
- Next: wire `src/elf.rs` into a ring-3 loader with `access_ok` user-pointer checks and implement the core ~40 syscalls (`read`, `write`, `openat`, `close`, `mmap`, `munmap`, `brk`, `clone`, `futex`, `exit_group`, `getpid`, `clock_gettime`, `ioctl`, `socket`, ...).

## 4. Virtio-Only Drivers First
Target standardized paravirtual devices before any vendor-specific hardware drivers:
- `virtio-blk` (implemented, legacy split queue with flush)
- `virtio-net` (next — feeds `smoltcp`)
- `virtio-gpu`
- `virtio-sound`
- `virtio-input`

## 5. Windows Apps Later (Via Wine)
- Do **not** reimplement Win32 in the kernel. Once static ELF64 + dynamic linking + POSIX/Linux syscalls are stable, port Wine in userspace on top of that layer.

## 6. Userspace Display Protocol & Ring-3 Apps
- **Foundation implemented:** `src/display_proto.rs` defines the bounded 128-byte wire format (`CreateSurface`, `CommitDamage`, `InputKey`, `InputPointer`, `WinControl`, `CloseSurface`) for migrating GUI apps out of ring 0 over `src/ipc.rs`.
- Move built-in apps out of ring 0 one by one with automated crash-and-restart tests.

## 7. Automated Headless Regression Gates
- Every CI run boots disposable virtual disks only, checks `isolation` (`VMM_OK`, `ELF_OK`, `LINUX_ABI_OK`, `DISP_PROTO_OK`, `THREAD_OK`, `IPC_OK`, `WRITER_CRASH_SAFE`), storage rollback/recovery (`storage_test.py`, `recovery_test.py`), package lifecycle, and all display profiles without manual clicking.
