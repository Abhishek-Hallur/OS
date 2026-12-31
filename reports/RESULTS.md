# VM validation and measured limits

Release SHA-256 `9976afd734cbb79ca15ff198774ffa0a0d267912d3ad5dea19ac10b70b6367a3`. Benchmark build SHA-256 `8e940d464acfafcd1a5f0ac221ac8ec1d9bd67bda177984005ec219d980f255a`. The only change after timing was clearing eight checkout-dependent CodeView identifier bytes. Executable code and data were unchanged. ISO size 8,437,760 bytes. EFI payload 1,888,768 bytes. These file sizes do not measure working memory.

## Compatibility matrix

| Configuration | Result |
|---|---|
| QEMU 11.1.0 Windows TCG, default PC, EDK II, 96 MiB | Passed [desktop regression](desktop-96.log) and three timing runs |
| Same, 192 MiB | Passed [expanded regression](desktop-192.log) opening all ten apps and three timing runs |
| QEMU Q35, EDK II, 192 MiB | Passed [desktop regression](q35.log) |
| VirtualBox, VMware | Untested. The image targets x64 EFI, legacy PIC/PIT, PS/2 and GOP. No compatibility claim. |
| Bare metal, host boot settings | Never tested or modified. Outside this project's test scope. |

All VMs had one emulated CPU and standard VGA. They booted from read-only optical media with no network adapter, hard drive, shared folder or host device passthrough. Validation was headless. The interactive display backend was listed by QEMU but not exercised.

A separate [negative boot test](fault.log) deliberately accessed page zero. The guest identified the IST1 emergency stack and reported a non-present supervisor read at address zero. This build is separate from the normal ISO.

The automated sequence creates a RAM file, edits it, checks the rendered text in Writer and Terminal against font masks, switches palette and desk, searches, injects a mouse click, exercises the separately scheduled ICMP worker and checks for motion within the player. It does not verify every control. The FAT12 import must traverse a noncontiguous chain for Controls.txt before the first desktop frame. The separate ISO reader checks the boot catalog, mirrored FAT16 tables, directory entries, cluster chain and embedded PE payload. These are smoke and integration tests, not a security audit.

## Timing

[Raw samples](final.csv) and [earlier build](baseline.csv). Each row below shows medians of three independent QEMU launches, alternating memory profiles, using one TCG CPU, below-normal priority and a headless display.

| RAM | Launch to EFI entry | Launch to desktop | EFI entry to desktop | F3 to first presentation | Earlier F3 |
|---|---:|---:|---:|---:|---:|
| 96 MiB | 4,877 ms | 5,056 ms | 179 ms | 43 ms | 61 ms |
| 192 MiB | 5,009 ms | 5,190 ms | 188 ms | 47 ms | 56 ms |

vm.py timestamps the host process launch and polls the guest E9 log every requested 4 ms. The desktop marker follows the first canvas transfer. The input timer starts immediately before a monitor sendkey command and stops after kernel presentation, before animation completion. Column medians are independent. Host scheduling, cache state, firmware and emulation dominate some measures. Individual input times ranged from 41 to 49 ms. The later build skips interior shadow blending, changes the embedded assets and adds FAT12 import. These small samples do not isolate causal effects. An experimental hand-coded SIMD copy was discarded after an inconclusive timing run.

The canvas consumes 3 MiB, the worker uses a 64 KiB stack and only one guest CPU runs. 96 MiB is a tested configuration, not a minimum or measured resident set. No matched Linux experiment, wattage measurement, GPU benchmark, storage throughput measurement or standalone scheduler latency benchmark was performed. No claim of outperforming another OS is supported.

## Current boundaries

- x86-64 with NX, UEFI and low-address resources only. The desktop expects a 1024 by 768 linear RGB or BGR display. No legacy BIOS path, signed Secure Boot image, ARM, SMP, ACPI power management, USB, hardware GPU acceleration, touchpad gestures or audio driver.
- No ring-3 processes, user accounts, permissions, sandboxed package installation, persistence, TCP/IP connectivity to other machines or driver recovery. Unsupported firmware can panic, fault or fail to boot.
- Only the embedded FAT12 root text subset is imported by the kernel. There is no general FAT16, FAT32, NTFS, ext4, APFS or ISO filesystem driver. No PDF, office document, arbitrary video or music decoding.
- Two fixed kernel tasks, shared app state, tiny bounded buffers, ASCII input and a US keyboard map. Alerts shows one notice. Software toggles linked components. Tasks manages windows. The terminal is a built-in command interpreter. No external app runtime.
- Every session starts from the same documents. Avoid sensitive data. All VM-only examples assume trusted inputs.

[Terminal capture](shell.png) · [Player capture](movie.png)

