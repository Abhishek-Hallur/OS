# Luma OS 0.3 — handoff to the next model

The project is unfinished. The user wants a practical, reliable, lightweight desktop OS with its own kernel, genuine applications and a refined original interface. A boot screen or visual imitation is insufficient. Use the existing repository [Abhishek-Hallur/OS](https://github.com/Abhishek-Hallur/OS), branch `main`. This file is a resumption record. It does not start another model or schedule development automatically.

## Checkpoint policy

Update this file after every completed task and at project completion, before reporting success, regardless of remaining credits. Record deliverables, verification and remaining limitations. Mark the project complete only when no required tasks remain.

Completed the handoff policy update in the user-level Codex instructions and this file. This documentation change does not change the OS release status.

Update this file at meaningful milestones, before long operations, immediately on a low-credit or execution-limit warning, and before handing off unfinished work. Save early even when remaining usage is unknown. Preserve concurrent work and distinguish local changes from the last verified release.

At this checkpoint the last verified release is `f95edb9`. Local work on IPC, service handles, the probe and VM checks was in progress. Inspect `git status -sb`, `git log -5 --oneline`, `src/ipc.rs` and the latest test results before resuming. Avoid starting a duplicate VM suite. The 0.3 results below cover the release only.

## Resume in five minutes

1. Check `git status --short --branch` and `git log -8 --oneline`. Preserve any new user edits. Inspect changes since this handoff before assuming the state below is current.
2. Read [AUDIT.md](AUDIT.md), [BUGS.md](BUGS.md), [BROWSER.md](BROWSER.md) and [SDK.md](SDK.md). [PROGRESS.md](PROGRESS.md) records checkpoints. [ARCHITECTURE.md](ARCHITECTURE.md) explains ownership boundaries.
3. Compare [the validated image hash](reports/validated.sha256) with the current build. Read [the VM report](reports/RESULTS.md) and [hardware matrix](reports/hardware.csv). Earlier 0.1 and 0.2 logs are historical. If interrupted during a test, reproduce that failure first.
4. If the suite is green, begin the next work package below. Continue the cycle of audit, design, implementation, build, VM boot, tests, measurement, fixes, documentation and checkpointing. Show the user real diffs, screenshots, measurements and commit links.

## Safety and user intent

- Work exclusively inside the project. Use the existing free toolchain and keep downloads and generated files local. No administrator privileges or system-wide installations.
- VM boot tests only. Never modify the user's OS, personal files, physical disks, partitions, bootloader or firmware. No physical device access, host-folder sharing, hardware passthrough or externally connected test network. Do not boot this on the laptop.
- Use one build or VM at a time. Current tests use below-normal priority, 96 or 192 MiB guest RAM and single-threaded TCG. The explicit SMP test uses two guest CPUs on that single emulation thread. Keep test workloads and disk growth bounded.
- Automated tests use disposable image files. Preserve the user's interactive volume in out/session.lfs. Leave any existing user VM alone. It retains the image it originally booted. Avoid overwriting mounted media. The 0.3 launcher uses a separate ISO and log from 0.2.
- Keep the original Rust and x86-64 kernel. Do not silently replace it with Linux. No web-based desktop, dummy buttons, fake device state, demo documents or placeholder browser. Show unsupported status when necessary. Avoid unsupported claims about speed, security or hardware.
- The user specifically requested Chromium as the default browser, with alternatives only where technically and legally supported. If it cannot run yet, prioritize the required system interfaces. Do not substitute a host browser or unsupported viewer.

## Current technical state

- The previous 0.2 checkpoint was `9f67b39`. See `c8352c2` for returning syscalls and `db1bbf1` for the new desktop controls and file previews. The latest full revision is available in Git history.
- The normal image is **out/Luma-0.3.iso**. A local out/Luma.iso can be an older release. Do not confuse the diagnostic Fault.iso and Isolation.iso images with the normal boot image.
- UEFI exits before the native desktop starts. The kernel owns its stacks, page tables, interrupts and PS/2 input. There are fixed desktop and worker slots. The dedicated second-CPU worker handles queued loopback requests. There is no general multicore scheduling.
- Only calc and wc run as protected ring-3 programs. Most GUI applications are still privileged. The PE32+ loader only accepts the trusted local catalog. The versioned INT 0x80 ABI supports exit, ticks, descriptor reads, close, size, anonymous mapping, protection and unmap. See src/process.rs, src/services.rs, src/task.rs and apps/services.rs.
- The marked virtio volume uses alternating flushed, CRC-checked snapshots. The filesystem has eight flat ASCII slots of 2048 bytes. Compression does not increase capacity. The read-only attribute is not user authorization. There is no authentication or encrypted profile.
- The Luma menu opens with Ctrl+G, controls with Ctrl+K and window overview with Ctrl+O. F1–F10 open apps, F11 changes desks and F12 searches. File previews, reduced motion, enlarged pointer and notifications are implemented. The default browser is explicitly unsupported.
- There is no external network driver, TCP, DNS, TLS, arbitrary executable runtime, hardware-accelerated compositor, production sandbox, signed package channel or automatic OS update. The detailed audit covers the remaining requirements and test gaps.

## Last verified checkpoint

- Previous released 0.3 checkpoint (`f95edb9`): ISO SHA-256 `e585fd349bbc0dd2d8dfcf08be40f6593c3e5a62d8e5a6005daecf843a539b42`, median launch to desktop 4.521 s (96 MiB) / 5.447 s (192 MiB), idle host CPU 3.432%.
- **In-progress checkpoint (not yet committed/pushed):** Added `src/ipc.rs` (8 bounded IPC channel pairs, 4-message FIFO queue, 128-byte payload limit, handle transfer move semantics, cancellation `-125`, peer-close `-32`, bounded timeout `-110`, empty/full `-11`), refactored `src/services.rs` into 4 per-task `TaskContext` slots with an atomic single-caller guard (`ERR_BUSY = -16`), 16-slot generation-checked handle table with access rights, attenuation and close-on-exit (preserving descriptor 3 for `wc`), updated `src/process.rs`, `src/main.rs`, `apps/services.rs`, `apps/probe.rs`, `vm.py` (`wait('IPC_OK')`), `SDK.md`, `ARCHITECTURE.md`, `BUGS.md`, and `AUDIT.md`.
- Focused test run passed with exit code 0: `build.py`, `verify.py` (EFI verified `b30c7a391834b3d1e1fff67b6d2bb822a801a9e78930184f09ff22eaaef32a71`), `build.py isolation`, `vm.py isolation` (`IPC_OK`, 32x `PROBE_EXIT`, `SYSCALL_OK`, `FAULTS_CONTAINED`, `CALC_EXIT`, `WORDS_EXIT`, `USER_OK`), and `vm.py small test`.
- Full sequential `python -B validate.py` is currently running; once it exits 0, update `reports/RESULTS.md`, this hash/benchmark section, commit, and push.

## Next work package — browser prerequisites (continued)

1. The synchronous runner now has per-task `TaskContext` slots with an atomic single-caller guard (`ERR_BUSY = -16`), generation-checked handles, access rights, close-on-exit, and bounded IPC channel pairs (ABI ops `10..=15`).
2. Next: add per-CPU trap frames (`KERNEL_SP` / `BUDGET`) and interruptible wait queues so two ring-3 callers can run concurrently across tasks/CPUs with real blocking IPC waits (instead of returning `-110` immediately with `IF=0`).
3. Continue toward user-mode window services, event waits, filesystem growth (beyond 8 flat 2048-byte ASCII slots), and an isolated VM network peer. Follow the browser gates in BROWSER.md. Respect the resource cap. A full Chromium source checkout and build exceeds the present VM and storage budget.
4. Maintain all other open requirements in the audit, including real device drivers, accounts, accessibility, secure updates, recovery, office/media tools and comparable workload tests. No matching Windows or Linux comparison has been run.

## Verification and handoff

Use PowerShell in the project root. README.md describes the existing Windows GNU Rust toolchain, Python, NumPy, Pillow and QEMU requirements. A fresh clone does not include the out directory. The build script verifies the Rust target archive locally.

```powershell
python -B build.py
python -B verify.py
python -B vm.py small test
python -B build.py isolation
python -B vm.py isolation
python -B vm.py panels
```

For a release, run `python -B validate.py` sequentially instead of starting several test processes. It takes several minutes. It runs the build, ISO validation, kernel fault and process isolation probes, panel tests, idle CPU sample, PC/Q35/SMP profiles, storage recovery, package lifecycle and benchmarks. A deliberate kernel page fault is expected only in the dedicated fault test. VM captures and E9 traces are in reports. A zero exit is required before treating an updated report as a passing suite.

Before handing off, update this file, feature classifications, issue list, hardware matrix and measurements. Record exact failures and the next reproducible step if a run was interrupted. Keep session volumes, private data, firmware, caches and credentials out of Git. Commit reviewed changes in bounded checkpoints and verify the remote revision. No background worker automatically continues this task after the conversation ends.
