# Luma 0.2 validation

**Release SHA-256** `bc2825d336ddfbdf658bfd1f916bdf0b8f9e3a690277a440d531739e9dff9108`. ISO 8,437,760 bytes. EFI image 1,001,472 bytes. Neither size measures runtime memory. The Windows build environment used Rust 1.100.0 and QEMU 11.1.0. All boots used EDK II with TCG software emulation, one emulation thread, below-normal process priority and no external NIC. Storage tests used dedicated regular files in out. No production or hardware readiness claim.

## Evidence

| Test | Observed result |
|---|---|
| ISO verification | Boot catalog, FAT16 chain and EFI bytes verified with verify.py |
| [PC at 96 MiB](desktop-96.log) | Desktop regression passed on one CPU |
| [Q35 at 192 MiB](q35.log) | Desktop regression passed on one CPU |
| [PC at 192 MiB, two vCPUs](smp.log) | Secondary processor started, handled four loopback requests and completed the desktop test |
| [Fault probe](fault.log) | Separate test image reached IST1 on a deliberate kernel null read and halted |
| [Isolated process probe](isolation.log) | CRC, compressed data round trips, malformed stream rejection, file path and snapshot tests passed. Three invalid entry points stopped. Calculator and Word Count ran afterward. |
| [Ring transitions](ring3.log) | Earlier development trace from QEMU debug output shows user CPL 3, fault vectors and INT 80h |
| [Record](record.log), [remount](remount.log), [recover](recover.log) | Wrote a document in a disposable VM. Checked both CRCs independently. A fresh VM rendered the same text. After changing one byte in the newest test snapshot offline, a third VM selected the older generation and rendered the previous content. |

A separate metadata test covered [configure](configure.log), [locked remount](locked.log) and [reinstallation](reinstall.log). It verified compressed content, read-only enforcement, persisted theme and package removal, zero commits during the blocked edit, byte-for-byte restoration of the executable and a successful launch.

The desktop suite drives the i8042 input path, creates text and verifies masks for the expected glyphs in [Terminal](shell.png), [Calculator output](calc.png) and [Word Count output](words.png). It checks the event trace for window changes, search, palette, mouse and package operations. The player test enters two PBM frames into Writer and compares the displayed image before and after a frame step. It never uses a bundled demo movie. This is bounded integration coverage. It does not establish that every control, interrupt, input race or error path is correct.

## Benchmarks

[Raw observations](final.csv). Three samples per profile, alternating memory sizes, default PC, one guest CPU, standard VGA, read-only optical image, no writable disk. Each median is computed independently.

| Guest RAM | Launch to entry | Launch to desktop | Kernel entry to desktop | F3 to presentation |
|---|---:|---:|---:|---:|
| 96 MiB | 4,891 ms | 5,077 ms | 186 ms | 48 ms |
| 192 MiB | 4,999 ms | 5,204 ms | 199 ms | 48 ms |

The host polls an E9 trace at a requested 4 ms interval. Launch timing starts before QEMU process creation. Entry occurs before firmware exit. Desktop timing ends after the first canvas copy. The F3 metric includes monitor command delivery and ends on presentation, before animation completion. Individual F3 times ranged from 45 to 90 ms. Host scheduling and emulation introduce variability. These numbers do not measure physical display latency. 96 MiB is a verified guest allocation, not a resident memory measurement or minimum. CPU energy, GPU throughput, long-run storage latency, load balancing and scheduler tails are unmeasured.

## Unsupported and untested

No equivalent Windows and Linux VM workloads or guest images were supplied in this workspace. A valid comparison would need the same VM backend, CPU topology, RAM, firmware, display path, storage settings, startup policy, workload and equivalent readiness markers. No conclusion about competitive performance follows from these runs. No boot on physical hardware was attempted. VirtualBox, VMware and the interactive SDL launcher are unverified. The [feature matrix](../PROGRESS.md) details unsupported devices, security boundaries and remaining work. Prior release logs in this folder do not certify this build.

