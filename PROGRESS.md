# Luma engineering ledger

**Release gate remains closed.** The current target is bounded x86-64 virtual machines. The public ABI, storage format and UI are not stable. No automatic installation, machine boot or public service is part of this workflow.

## 0.3 checkpoint

The team merged the display review at `2cc4069`. Storage guards and presented-scale checks followed at `b2143e8`. [94c8dd8](https://github.com/Abhishek-Hallur/OS/actions/runs/53093250388) passed all 16 display profiles and published the verified boot image. Subsequent Milestones 1–4 migrated the build to Cargo (`Cargo.lock`, `apps/Cargo.lock`, RustCrypto and rustls dependencies), added static ELF64 + `SYSCALL`/`SYSRET` + a partial Linux syscall layer, added legacy `virtio-net` + `smoltcp` offline DHCPv4/ARP/UDP/TCP (`net_test.py`), migrated all 11 built-in desktop GUI apps—including **Writer UI**—into ring 3 (`out/gui_apps.exe`) over `src/display_proto.rs` (`WRITER_CRASH_SAFE`, `GUI_CRASH_SAFE`), and wired `net_test.py` + `writer_e2e_test.py` into `validate.py` and `.github/workflows/guest.yml`.

Read [CONTEXT.md](CONTEXT.md) first. The [current audit](AUDIT.md) supersedes the older matrix below. Returning calls and the memory probe landed in c8352c2. Desktop panels and file previews landed in db1bbf1. Per-task contexts, generation-checked handles, rights attenuation, close-on-exit and bounded IPC channel pairs (ABI ops `10..=15`) landed in `766a43a`. Per-CPU `CPU_FRAMES` and interruptible PIT-bounded IPC waits landed in `00ef55d`. Per-CPU GDT/TSS/IST1/RSP0 (`AP1_TSS`), per-CPU `CPU_TASK` slots, spinlock-protected IPC channels and cross-CPU `PING`/`PONG` (`CROSS_IPC_OK`) are verified by the full [serial suite](reports/RESULTS.md).

## Earlier feature completion matrix

| Area | State | Evidence and outstanding work |
|---|---|---|
| Independent UEFI boot | Verified in QEMU | ISO reader plus actual EDK II handoff. No Secure Boot signing. |
| Kernel memory | Partial | NX/WP, guards, private stack and page tables. Missing general reclamation, quotas and exhaustive fault handling. |
| User processes | Partial | `calc`, `words`, `writer`, `probe`, static ELF64 `elf_probe.elf`, and all 11 built-in GUI apps including **Writer UI** (`out/gui_apps.exe`) run at CPL3 over `src/display_proto.rs` (`WRITER_CRASH_SAFE`, `GUI_CRASH_SAFE`). Remaining: compositor shell/panels stay in ring 0, general multi-CPU ring-3 scheduling (`K02`/`K03`), and arbitrary third-party/dynamic ELF GUI apps. |
| Preemption | Partial | PIT context switch, bounded 8-thread kernel scheduler (`src/sched.rs`), and user budget. No general multi-CPU ring-3 scheduling or contention latency bounds yet. |
| Multicore | Partial | Dedicated worker + `AP1_TSS` + `CROSS_IPC_OK` + `AP1_THREAD_OK` on APIC ID 1 in the QEMU two-vCPU profile. No general multi-CPU ring-3 user dispatch (`K02`/`K03`). |
| Drivers | Partial | PS/2, GOP framebuffer, PIT, PIC, xAPIC startup, legacy `virtio-blk`, and legacy `virtio-net`. Missing bus framework, USB, wireless, Bluetooth, sound and accelerated GPU drivers. |
| Storage | Partial | Project-only marked disk, flush ordering, CRC, two-generation recovery. Eight document slots. No directory tree, multiple drives or network shares. |
| File operations | Partial | Create, trash, restore, erase, copy, rename/move flat keys, search, compression and an editable read-only attribute. No user ACLs or identity boundary. |
| User accounts and authentication | Missing | No secrets should be entered. |
| Networking | Partial | Legacy `virtio-net` + `smoltcp 0.12.0` offline DHCPv4, ARP, ICMP, UDP, and TCP verified against QEMU SLIRP (`restrict=on`, `net_test.py`), with loopback fallback under `-nic none`. External internet routing, IPv6, live WAN DNS/TLS, and browser remain disabled/unsupported (`N01`, `B01`). |
| Shell and apps | Partial | Native compositor (ring-0 chrome/dock/panels/window frames) + all 11 built-in ring-3 desktop GUI apps (including **Writer UI**) over `src/display_proto.rs`, plus `calc`, `words`, `writer`, and `elf_probe.elf`. No arbitrary third-party/dynamic ELF GUI apps or browser yet. |
| Software | Partial | Install and unload two release packages. Images checked against the local catalog. No arbitrary third-party loading or signed updates. |
| System update and rollback | Missing | Document snapshot recovery does not roll back an OS image. |
| Recovery and diagnostics | Partial | QEMU E9 trace, fault tests, halt on kernel fault. No crash dump, service restart or safe mode. |
| Display and accessibility | Partial | Three palettes, keyboard shortcuts, UEFI GOP mode selection & persisted scaling (`100%`–`200%`), reduce motion, and enlarged pointer. `1366×768` blocked on affected QEMU TCG stride; no assistive APIs, screen reader, or multi-monitor support. |
| Power | Partial | Idle halt, bounded input polls and small pointer/timer transfers. No suspend, battery or thermal policies. |
| Compatibility | Investigation | Native PE subset only. No Win32, Linux, macOS or broad document support. VirtualBox and VMware untested. |
| Performance | Measurement only | QEMU timing harness. No matched Windows or Linux baselines or production workload results. |

## Checkpoint history

| Git revision | Change |
|---|---|
| 042007b | Independent boot and timer |
| d7fc7f4 | Desktop, shared documents and input |
| 1b77251 | Kernel stack switch, loopback worker |
| 959dac5 | Page protection and ISO validator |
| 6454c7d | FAT12 import and PC/Q35 runs |
| 0dcb9fc | GDT, TSS and emergency fault handler |
| 91ba1d0 | Version 0.1 reproducible ISO |
| ccb5442 | Two restricted native programs, ring transitions and isolation probes |
| 2a1be9c | Virtio disk and transaction recovery |
| 94e04ac | Native PBM playback from documents, saved preferences |
| b16d2fd | Guarded desktop stack and release package management |
| b7b0629 | Text compression and codec and storage unit checks |
| 4dc1a33 | TCG secondary CPU and interprocessor work delivery |

## Next acceptance gates

1. Built-in ring-3 GUI isolation is complete for all 11 desktop apps (including **Writer UI**) over `src/display_proto.rs`. Remaining: isolate compositor panels/shell or arbitrary third-party/dynamic ELF GUI apps with resource accounting and full exception coverage.
2. Replace fixed scheduling with per-CPU ring-3 queues (`K02`/`K03`). Add ACPI topology discovery, interrupt routing and timeouts. Verify missed-wakeup resistance, starvation bounds and interrupt latency with repeated stress runs.
3. Replace fixed storage slots with a versioned directory and extent allocator. Preserve existing volume import. Inject torn writes at each commit phase in disposable VM files. Establish user identities and audited access checks before introducing permissions.
4. Offline `virtio-net` + `smoltcp` (DHCPv4/ARP/UDP/TCP) is verified (`net_test.py`). Next: add driver lifecycle, malformed-packet/loss tests, and network policy enforcement (`N01`) while keeping external internet disabled until isolation and browser (`B01`) gates pass.
5. Add display negotiation, accessibility semantics, audio, USB and accelerated graphics in isolated VM configurations. Establish memory and frame latency budgets. Add installation metadata, update authenticity checks and dual-image rollback tests.
6. Build matched reference guest workloads if compatible images and resources are available. Record firmware and user-visible timing separately. Do not benchmark the host as a substitute.

## Resume

Read README.md and reports/RESULTS.md. Use `python -B validate.py` for sequential, bounded VM tests. Review the logs, address the first failing gate, commit the fix and rerun affected tests. Keep existing personal or system disks out of every VM. No background job continues after the session.
