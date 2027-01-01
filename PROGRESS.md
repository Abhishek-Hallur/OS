# Luma engineering ledger

**Release gate remains closed.** The current target is bounded x86-64 virtual machines. The public ABI, storage format and UI are not stable. No automatic installation, machine boot or public service is part of this workflow.

## 0.3 checkpoint

The team merged the display review at `2cc4069`. Storage guards and presented-scale checks followed at `b2143e8`. [94c8dd8](https://github.com/Abhishek-Hallur/OS/actions/runs/53093250388) passed all 16 display profiles and published the verified boot image. The workflow has one serial Windows job, a 30-minute timeout, no guest NIC and a 14-day artifact retention limit.

Read [CONTEXT.md](CONTEXT.md) first. The [current audit](AUDIT.md) supersedes the older matrix below. Returning calls and the memory probe landed in c8352c2. Desktop panels and file previews landed in db1bbf1. Per-task contexts, generation-checked handles, rights attenuation, close-on-exit and bounded IPC channel pairs (ABI ops `10..=15`) landed in `766a43a`. Per-CPU `CPU_FRAMES` and interruptible PIT-bounded IPC waits landed in `00ef55d`. Per-CPU GDT/TSS/IST1/RSP0 (`AP1_TSS`), per-CPU `CPU_TASK` slots, spinlock-protected IPC channels and cross-CPU `PING`/`PONG` (`CROSS_IPC_OK`) are verified by the full [serial suite](reports/RESULTS.md) (ISO SHA-256 `7e122db850bd5fc0573f768491f39f371c177080dd0f3620fec490349b8b312c`).

## Earlier feature completion matrix

| Area | State | Evidence and outstanding work |
|---|---|---|
| Independent UEFI boot | Verified in QEMU | ISO reader plus actual EDK II handoff. No Secure Boot signing. |
| Kernel memory | Partial | NX/WP, guards, private stack and page tables. Missing general reclamation, quotas and exhaustive fault handling. |
| User processes | Partial | calc and wc at CPL3. Separate address spaces, bounded buffers, synchronous exit syscall. Desktop apps still share ring 0. |
| Preemption | Partial | PIT context switch and user budget. No process wait queues, fairness or priority model. |
| Multicore | Partial | Dedicated worker on APIC ID 1 in the QEMU two-vCPU profile. No general SMP scheduling. |
| Drivers | Partial | PS/2, GOP framebuffer, PIT, PIC, xAPIC startup and legacy virtio block. Missing bus framework, USB, wireless, Bluetooth, sound and accelerated GPU drivers. |
| Storage | Partial | Project-only marked disk, flush ordering, CRC, two-generation recovery. Eight document slots. No directory tree, multiple drives or network shares. |
| File operations | Partial | Create, trash, restore, erase, copy, rename/move flat keys, search, compression and an editable read-only attribute. No user ACLs or identity boundary. |
| User accounts and authentication | Missing | No secrets should be entered. |
| Networking | Partial | In-memory IPv4 ICMP exchange only. No NIC driver, Ethernet, ARP, DHCP, DNS, UDP or TCP sockets. |
| Shell and apps | Partial | Native window manager, ten built-ins, search, two protected commands. No independent GUI protocol yet. |
| Software | Partial | Install and unload two release packages. Images checked against the local catalog. No arbitrary third-party loading or signed updates. |
| System update and rollback | Missing | Document snapshot recovery does not roll back an OS image. |
| Recovery and diagnostics | Partial | QEMU E9 trace, fault tests, halt on kernel fault. No crash dump, service restart or safe mode. |
| Display and accessibility | Partial | Three palettes and keyboard shortcuts. Fixed resolution, no assistive APIs, screen reader, scaling or multi-monitor support. |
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

1. Break up the privileged desktop. Define handles and cancellable IPC, allocate a process per GUI component, add process accounting and demonstrate restarting Writer without losing other apps. Test all exception vectors and privileged-state restoration.
2. Replace fixed scheduling with per-CPU queues. Add ACPI topology discovery, interrupt routing and timeouts. Verify missed-wakeup resistance, starvation bounds and interrupt latency with repeated stress runs.
3. Replace fixed storage slots with a versioned directory and extent allocator. Preserve existing volume import. Inject torn writes at each commit phase in disposable VM files. Establish user identities and audited access checks before introducing permissions.
4. Introduce a driver lifecycle and a private VM-only network peer. Test virtio networking, ARP, IPv4, UDP and TCP with malformed packets and loss. Keep external networking disabled until the isolation review.
5. Add display negotiation, accessibility semantics, audio, USB and accelerated graphics in isolated VM configurations. Establish memory and frame latency budgets. Add installation metadata, update authenticity checks and dual-image rollback tests.
6. Build matched reference guest workloads if compatible images and resources are available. Record firmware and user-visible timing separately. Do not benchmark the host as a substitute.

## Resume

Read README.md and reports/RESULTS.md. Use `python -B validate.py` for sequential, bounded VM tests. Review the logs, address the first failing gate, commit the fix and rerun affected tests. Keep existing personal or system disks out of every VM. No background job continues after the session.
