# Luma 0.3 validation history

## Local development records preserved at 97f71fa

The 28 logs, captures and measurements submitted alongside the new code came from multiple local sessions. The recorded image hash starts with `6f31f7ad`. The local ISO available at review started with `3c2c3644`. Neither the logs nor these medians certify the integration build. Use its own hosted run.

| Allocation | Median launch to desktop | Median entry to desktop | Median F3 to presentation |
|---|---:|---:|---:|
| 96 MiB | 6,975 ms | 449 ms | 208 ms |
| 192 MiB | 6,970 ms | 438 ms | 168 ms |

The [six samples](final.csv) include three per profile. The [idle sample](idle.json) measured the QEMU process at 3.02% of one host logical CPU. No equivalent Linux or Windows baseline was measured.

## Hosted build 94c8dd8

[Verified ISO and reports for 94c8dd8](https://github.com/Abhishek-Hallur/OS/actions/runs/53093250388/artifacts/18383815877) · [Successful remote run](https://github.com/Abhishek-Hallur/OS/actions/runs/53093250388). GitHub sign-in required. Retention is 14 days. The Windows runner compared the final rebuilt ISO with the accepted image before packaging.

- ISO SHA-256 `400b2b71a84e386a30a35dcd8eea48f7297033df844543794d7b56aecacff8d7`
- Artifact ZIP SHA-256 `b7d14c771d78574d389c43c542aadb101fdde96479406bac23783b60b00afac1`
- Boot verification, diagnostic images, Q35, 96 MiB, SMP, package lifecycle, snapshots, fallback and rejected writes passed.
- Four display sizes ran at four scales each. Tests covered menu clicks, persisted Reduce motion changes, scale switching, 200% maximize and restore, preferences after reboot and invalid-mode fallback.
- The artifact includes final.csv and idle.json. See the job summary for timing and CPU data. Earlier local figures below are separate. No matched OS comparison or extreme-load testing was performed.

## Earlier local measurements at 4612651

For later commits, see [hosted VM checks](https://github.com/Abhishek-Hallur/OS/actions/workflows/guest.yml). The measurements below describe a previous development build. They do not certify current main or the original ZIP. The original archive contains its own checksum beginning with `e585fd34`. Compare downloaded images only with their matching digest.

**Historical build 4612651 SHA-256** `7e122db850bd5fc0573f768491f39f371c177080dd0f3620fec490349b8b312c`. ISO 8,437,760 bytes. EFI image 1,160,704 bytes. Neither size measures runtime memory. The Windows build environment used Rust 1.100.0 and QEMU 11.1.0. All boots used EDK II with TCG software emulation, one emulation thread, below-normal process priority and no external NIC. Storage tests used dedicated regular files in out. No production or hardware readiness claim.

The complete serial validation command returned zero. See the [configuration matrix](hardware.csv), [panel test](panels.log), [quick controls](controls.png) and [overview](overview.png). The isolation image completed `IPC_OK` (with real PIT-tick bounded wait), 32 probe exits (each verifying `ticks() - t0 >= 2` on timeout) and reported `SYSCALL_OK`, `FAULTS_CONTAINED` and `USER_OK`.

## Evidence

| Test | Observed result |
|---|---|
| ISO verification | Boot catalog, FAT16 chain and EFI bytes verified with verify.py |
| [PC at 96 MiB](desktop-96.log) | Desktop regression passed on one CPU |
| [Q35 at 192 MiB](q35.log) | Desktop regression passed on one CPU |
| [PC at 192 MiB, two vCPUs](smp.log) | Secondary processor installed its own GDT/TSS/IST1/RSP0 (`AP1_TSS`), completed cross-CPU bounded IPC (`CROSS_IPC_OK`), handled four loopback requests (`AP1_WORK`) and completed the desktop test |
| [Fault probe](fault.log) | Separate test image reached IST1 on a deliberate kernel null read and halted |
| [Isolated process probe](isolation.log) | CRC, compressed data round trips, malformed stream rejection, file path and snapshot tests passed. Per-task handle/IPC unit tests (`IPC_OK`) and 32 ring-3 probe exits covering handles, rights, backpressure, transfer, cancellation, peer-close and close-on-exit passed. Three invalid entry points stopped. Calculator and Word Count ran afterward. |
| [Ring transitions](ring3.log) | Earlier development trace from QEMU debug output shows user CPL 3, fault vectors and INT 80h |
| [Record](record.log), [remount](remount.log), [recover](recover.log) | Wrote a document in a disposable VM. Checked both CRCs independently. A fresh VM rendered the same text. After changing one byte in the newest test snapshot offline, a third VM selected the older generation and rendered the previous content. |

A separate metadata test covered [configure](configure.log), [locked remount](locked.log) and [reinstallation](reinstall.log). It verified compressed content, read-only enforcement, persisted theme and package removal, zero commits during the blocked edit, byte-for-byte restoration of the executable and a successful launch.

The desktop suite drives the i8042 input path, creates text and verifies masks for the expected glyphs in [Terminal](shell.png), [Calculator output](calc.png) and [Word Count output](words.png). It checks the event trace for window changes, search, palette, mouse and package operations. The player test enters two PBM frames into Writer and compares the displayed image before and after a frame step. It never uses a bundled demo movie. This is bounded integration coverage. It does not establish that every control, interrupt, input race or error path is correct.

## Benchmarks

[Raw observations](https://github.com/Abhishek-Hallur/OS/blob/4612651/reports/final.csv). Three samples per profile, alternating memory sizes, default PC, one guest CPU, standard VGA, read-only optical image, no writable disk. Each median is computed independently.

| Guest RAM | Launch to entry | Launch to desktop | Kernel entry to desktop | F3 to presentation |
|---|---:|---:|---:|---:|
| 96 MiB | 4,225 ms | 4,419 ms | 189 ms | 47 ms |
| 192 MiB | 4,286 ms | 4,477 ms | 190 ms | 42 ms |

The host polls an E9 trace at a requested 4 ms interval. Launch timing starts before QEMU process creation. Entry occurs before firmware exit. Desktop timing ends after the first canvas copy. The F3 metric includes monitor command delivery and ends on presentation, before animation completion. Individual F3 times ranged from 40 to 52 ms. Host scheduling and emulation introduce variability. These numbers do not measure physical display latency. 96 MiB is a verified guest allocation, not a resident memory measurement or minimum. CPU energy, GPU throughput, long-run storage latency, load balancing and scheduler tails are unmeasured.

Launch to desktop ranged from 4.351 to 4.520 s at 96 MiB and 4.408 to 4.576 s at 192 MiB. These are fresh VM processes. Host caches were not reset.

[Idle sampling](https://github.com/Abhishek-Hallur/OS/blob/4612651/reports/idle.json) measured 4.374% of one host logical processor over three consecutive five-second intervals using the QEMU process CPU time. Emulator overhead is included. This exceeds 1% on that metric. Guest-only CPU usage, sustained 60 FPS and idle resident RAM remain unverified.

## Unsupported and untested

No equivalent Windows and Linux VM workloads or guest images were supplied in this workspace. A valid comparison would need the same VM backend, CPU topology, RAM, firmware, display path, storage settings, startup policy, workload and equivalent readiness markers. No conclusion about competitive performance follows from these runs. No boot on physical hardware was attempted. VirtualBox, VMware and the interactive SDL launcher are unverified. The [feature matrix](../AUDIT.md) details unsupported devices, security boundaries and remaining work. Prior release logs in this folder do not certify this build.

