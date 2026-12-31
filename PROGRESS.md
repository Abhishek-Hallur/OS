# Luma checkpoint ledger

| Stage | Evidence | State |
|---|---|---|
| 042007b | Booted EFI, exited firmware, installed page tables and PIT | Passed after correcting GOP identifier and combining EDK II images locally |
| d7fc7f4 | Desktop, shared documents, dock, search, PS/2 | VM input and file readback passed |
| 1b77251 | Frame pool, IRQ stack switch, ICMP loopback | Fixed FXSAVE alignment fault, retested |
| 959dac5 | Page permissions, Y4M, ISO verification, baseline timing | Six launches recorded |
| 6454c7d | FAT12 import, hover labels, shadow optimization, glyph checks, PC and Q35 tests | See reports/RESULTS.md |

The next checkpoint adds a kernel-owned GDT, TSS, exception stack and a test-only ISO that deliberately reads address zero. The handler confirmed IST1 and reported the expected page fault in QEMU. See reports/fault.log.

## Next milestones

1. Harden the kernel boundary. Add a private desktop stack, page reclamation and independent double-fault handling. Verify non-executable and read-only pages in disposable VMs.
2. Add ring-3 tasks, syscall validation, per-process address spaces and resource ownership. Demonstrate that an app fault leaves the desktop usable before loading untrusted programs.
3. Replace the fixed pair with a runnable queue and blocked-task wakeups. Add APIC, ACPI enumeration and multicore startup. Measure fairness and wakeup tails under a bounded two-vCPU workload.
4. Add read-only virtual block support and a writable overlay confined to a disposable VM image. Test remount and interrupted writes. Never use physical drives.
5. Add virtio networking against a private VM-only peer and implement ARP, UDP, DHCP, DNS and TCP. Keep public networking disabled in tests.
6. Expand document and media support, keyboard layouts, accessibility and package handling. Move apps behind the userspace ABI. Test a portable runtime.
7. Validate additional EFI VM implementations where they can run without host changes. Compare against a matched Linux guest using the same firmware, CPU budget, startup workload and measurement boundaries.

Resume with the reproducible commands in README.md. Run one VM at a time. Keep hardware boot, host firmware and physical storage outside the workflow.
