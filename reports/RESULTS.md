# VM validation and measured limits

Tested build SHA-256 `f0dc1981fef244d5724ff3867903de407a62e2a04891a2e1697ca4ec9ef99686`. ISO size 8,437,760 bytes. EFI payload 1,887,232 bytes. These file sizes do not measure working memory.

## Compatibility matrix

| Configuration | Result |
|---|---|
| QEMU 11.1.0 Windows TCG, default PC, EDK II, 96 MiB | Passed [desktop regression](desktop-96.log) and three timing runs |
| Same, 192 MiB | Passed three timing runs including Terminal presentation |
| QEMU Q35, EDK II, 192 MiB | Passed [desktop regression](q35.log) |
| VirtualBox, VMware | Untested. The image targets x64 EFI, legacy PIC/PIT, PS/2 and GOP. No compatibility claim. |
| Bare metal, host boot settings | Never tested or modified. Outside this project's test scope. |

All VMs had one emulated CPU and standard VGA. They booted from read-only optical media with no network adapter, hard drive, shared folder or host device passthrough. Validation was headless. The interactive display backend was listed by QEMU but not exercised.

The automated sequence creates a RAM file, edits it, checks the rendered text in Writer and Terminal against font masks, switches palette and desk, searches, injects a mouse click, exercises the separately scheduled ICMP worker and checks for motion within the player. It does not verify every control. The FAT12 import must traverse a noncontiguous chain for Controls.txt before the first desktop frame. The separate ISO reader checks the boot catalog, mirrored FAT16 tables, directory entries, cluster chain and embedded PE payload. These are smoke and integration tests, not a security audit.

## Timing

[Raw samples](final.csv) and [earlier build](baseline.csv). Each row below shows medians of three independent QEMU launches, alternating memory profiles, using one TCG CPU, below-normal priority and a headless display.

| RAM | Launch to EFI entry | Launch to desktop | EFI entry to desktop | F3 to first presentation | Earlier F3 |
|---|---:|---:|---:|---:|---:|
| 96 MiB | 5,202 ms | 5,393 ms | 199 ms | 43 ms | 61 ms |
| 192 MiB | 4,792 ms | 4,985 ms | 183 ms | 41 ms | 56 ms |

vm.py timestamps the host process launch and polls the guest E9 log every requested 4 ms. The desktop marker follows the first canvas transfer. The input timer starts immediately before a monitor sendkey command and stops after kernel presentation, before animation completion. Column medians are independent. Host scheduling, cache state, firmware and emulation dominate some measures. One 96 MiB input sample took 123 ms. The later build skips interior shadow blending, changes the embedded assets and adds FAT12 import. These small samples do not isolate causal effects. An experimental hand-coded SIMD copy was discarded after an inconclusive timing run.

The canvas consumes 3 MiB, the worker uses a 64 KiB stack and only one guest CPU runs. 96 MiB is a tested configuration, not a minimum or measured resident set. No matched Linux experiment, wattage measurement, GPU benchmark, storage throughput measurement or standalone scheduler latency benchmark was performed. No claim of outperforming another OS is supported.

## Current boundaries

- x86-64 with NX, UEFI and low-address resources only. The desktop expects a 1024 by 768 linear RGB or BGR display. No legacy BIOS path, signed Secure Boot image, ARM, SMP, ACPI power management, USB, hardware GPU acceleration, touchpad gestures or audio driver.
- No ring-3 processes, user accounts, permissions, sandboxed package installation, persistence, TCP/IP connectivity to other machines or driver recovery. Unsupported firmware can panic, fault or fail to boot.
- Only the embedded FAT12 root text subset is imported by the kernel. There is no general FAT16, FAT32, NTFS, ext4, APFS or ISO filesystem driver. No PDF, office document, arbitrary video or music decoding.
- Two fixed kernel tasks, shared app state, tiny bounded buffers, ASCII input and a US keyboard map. Alerts shows one notice. Software toggles linked components. Tasks manages windows. The terminal is a built-in command interpreter. No external app runtime.
- Every session starts from the same documents. Avoid sensitive data. All VM-only examples assume trusted inputs.

[Terminal capture](shell.png) · [Player capture](movie.png)
