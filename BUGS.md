# Open issues and release gates

| ID | Severity | Reproduction or risk | Acceptance test |
|---|---|---|---|
| K01 | Medium (Reduced) | All 11 built-in desktop GUI apps (`Files`, `Writer`, `Terminal`, `Settings`, `Tasks`, `Software`, `Monitor`, `Alerts`, `Player`, `Network`, `Search`), including **Writer UI**, execute in ring 3 (`out/gui_apps.exe`) over `src/display_proto.rs` with crash containment and recovery (`WRITER_CRASH_SAFE`, `GUI_CRASH_SAFE`), alongside `calc`, `words`, `writer`, `probe`, and `elf_probe.elf`. Remaining: the kernel compositor (`src/desk.rs` wallpaper, top bar, dock, panels, window frames, pointer, storage) still runs in ring 0, and arbitrary third-party/dynamic ELF GUI apps are unsupported. | Isolate compositor shell/panels or arbitrary third-party/dynamic ELF GUI apps over bounded IPC and independently crash/restart each without halting the guest. |
| K02 | Medium | Bounded kernel thread scheduler (`src/sched.rs`, 8 slots, round-robin quantum=2 ticks, affinity, deadlock/timeout/OOM tests) and AP1 execution (`AP1_THREAD_OK`) are verified. Remaining: general multi-CPU load balancing, ring-3 user thread preemption on CPU 1, and scheduling latency measurements under contention. | Verify contention fairness, wakeup latency and simultaneous ring-3 scheduling across both CPUs. |
| K03 | Low | Per-CPU GDT/TSS/IST1/RSP0, per-CPU `CPU_FRAMES`, per-CPU `CPU_TASK` slots, spinlock-protected IPC channels and cross-CPU `PING`/`PONG` (`CROSS_IPC_OK`) are verified. Remaining: concurrent ring-3 user entry scheduled from CPU 1. | Schedule and fault-isolate two independent ring-3 processes running simultaneously on CPU 0 and CPU 1. |
| F01 | Blocker | Fixed snapshots lack authenticated ownership, general directories and a migration protocol. | Validate torn writes and upgrades against a copy of each supported format. |
| F02 | High | Each durable edit rewrites a 23,040-byte body and 512-byte commit sector. Device completion uses bounded polling. | Introduce event-driven completion and explicit durability boundaries without losing acknowledged edits. |
| F03 | High | Commands recompiled with different bytes can appear removed on an older mounted volume. | Version the catalog and implement authenticated package migration. |
| B01 | Blocker | No supported browser backend, transport or secure profile services. | Pass every gate in BROWSER.md with a real sandboxed engine. |
| N01 | High (Reduced) | Legacy `virtio-net` (`src/virtio_net.rs`) + `smoltcp 0.12.0` complete offline DHCPv4, ARP, ICMP, UDP, and TCP against QEMU SLIRP (`-netdev user,restrict=on`, `net_test.py`). External internet routing remains disabled/unsupported (default launcher attaches `-nic none`); IPv6, WAN DNS/TLS transport, malformed-packet/loss stress tests, and network ACL policies remain open. | Add malformed-packet and packet-loss tests plus network policy enforcement before considering external connectivity. |
| U01 | Low | [All 16 matrix rows passed](https://github.com/Abhishek-Hallur/OS/actions/runs/53093250388), including three formerly skipped 200% combinations. 1366×768 remains blocked on the affected QEMU profile. Small screens outside the matrix, per-app clipping, non-ASCII text and live mode switching remain open. | Test each view at high scale before expanding the support claim. |
| U02 | High | No supported shutdown sequence or suspend. | Flush and quiesce services, request VM poweroff and verify data after cold restart. |
| T01 | High | No authorized matched Windows/Linux images, extended stress results or hardware coverage. | Same backend, profile, workloads and readiness criteria before comparative claims. |
| T02 | High | Build identity is verified locally but no signed release infrastructure exists. | Owner-controlled signing, provenance, update verification and rollback behavior. |

## Resolved or reduced in 0.3

- **All 11 built-in GUI apps migrated to ring 3 (M3b):** `out/gui_apps.exe` executes all 11 built-in desktop views (including **Writer UI**) at CPL 3 over `src/display_proto.rs`, isolated from kernel memory and verified by `WRITER_CRASH_SAFE` and `GUI_CRASH_SAFE` fault-containment probes.
- **Offline `virtio-net` + `smoltcp` networking (M3a):** `src/virtio_net.rs` + `smoltcp 0.12.0` verified DHCPv4, ARP, UDP, and TCP against offline QEMU SLIRP (`net_test.py`) with external internet access disabled.
- **Static ELF64 & permissive Cargo crates (M1/M2):** Adopted permissive `no_std` crates (`Cargo.lock`, zero custom crypto) and static ELF64 `SYSCALL`/`SYSRET` with `access_ok` and 46 Linux syscalls (`ELF_LOAD_OK`, `ACCESS_OK`, `LINUX_SYSCALLS_OK`).
- The [first remote run](https://github.com/Abhishek-Hallur/OS/actions/runs/53092955200) passed the scale round-trip, 200% window controls and display save/restart tests. The narrower desktop cases belong to the next revision.
- Unknown LUMA-FS signatures and versions now block saves, including changes to the display preference sector. Failed display changes retain the old selection and raise an alert. This reduces F01. The filesystem still needs a migration protocol and ownership checks.

- Separate the interactive log from headless test output so a running 0.2 session does not block validation.
- Give the Luma wordmark a menu. The desk button has a separate hit target.
- Validate descriptor closure, anonymous mapping exhaustion and wiping across repeated user invocations.
- Limit browser UI to an explicit unsupported status. No substitute viewer.
- Keep the preexisting ISO separate during development. Version 0.3 uses its own filename.
