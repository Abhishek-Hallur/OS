# Luma OS 0.3 — handoff to the next model

The project is unfinished. The user wants a practical, reliable, lightweight desktop OS with its own kernel, genuine applications and a refined original interface. A boot screen or visual imitation is insufficient. Use the existing repository [Abhishek-Hallur/OS](https://github.com/Abhishek-Hallur/OS), branch `main`. This file is a resumption record. It does not start another model or schedule development automatically.

## Checkpoint policy

Update this file after every completed task and at project completion, before reporting success, regardless of remaining credits. Record deliverables, verification and remaining limitations. Mark the project complete only when no required tasks remain.

Completed the handoff policy update in the user-level Codex instructions and this file. This documentation change does not change the OS release status.

Update this file at meaningful milestones, before long operations, immediately on a low-credit or execution-limit warning, and before handing off unfinished work. Save early even when remaining usage is unknown. Preserve concurrent work and distinguish local changes from the last verified release.

## Low-credit handoff (1% remaining)

Local main matched origin/main at `00ef55d` (per-CPU trap frames and interruptible IPC waits), following `766a43a` (task contexts, handles and IPC). Six files had local changes at the warning: src/hal.rs, src/ipc.rs, src/segments.rs, src/services.rs, src/smp.rs and vm.py. Preserve these edits. They are outside this documentation checkpoint and were not verified by this handoff.

Resume with `git status -sb`, `git log -5 --oneline` and `git diff 00ef55d -- src vm.py`. Check for ongoing VM tests before starting another. Review per-CPU TSS, RSP0 and GDT setup before enabling concurrent ring-3 dispatch. Verify cross-CPU wakeup and isolation in disposable QEMU guests and run `python -B validate.py` sequentially. Earlier test results do not cover these pending edits.

## OS development reading guide

Reviewed these free references at checkpoint `766a43a`. Start with [Writing an OS in Rust](https://os.phil-opp.com/) for kernel basics and QEMU testing. For the current scheduling and IPC work, read [OSTEP](https://pages.cs.wisc.edu/~remzi/OSTEP/) chapters 10, 30 and 32 on multiple CPUs, condition variables and concurrency bugs. Compare sleep and wakeup in [MIT xv6](https://pdos.csail.mit.edu/6.1810/2025/xv6.html). Its RISC-V code needs different trap handling from Luma. This was a reference review only. Inspect pending scheduler edits before changing code.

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

The full sequential validation suite (`python -B validate.py`) completed with exit code 0. Its normal ISO (`out/Luma-0.3.iso`) SHA-256 is `84bdae73c4fa2f1731701eedb7f678b41abad05b1fe96f3d2cc6d1d0d88b246c` (EFI 1,158,144 bytes, ISO 8,437,760 bytes). Median VM launch to desktop was 5,204 ms at 96 MiB (248 ms kernel-to-desktop, 63 ms F3) and 5,072 ms at 192 MiB (257 ms kernel-to-desktop, 65 ms F3). Idle QEMU process averaged 2.187% of one host logical CPU over three 5 s slices. Guest-only idle CPU and resident memory remain unmeasured. No interrupted test at handoff.

Implemented across the latest two checkpoints:
- **Checkpoint `766a43a`:** `src/ipc.rs` (8 bounded IPC channel pairs, 4-message FIFO queue per endpoint, 128-byte payload limit, handle transfer move semantics, cancellation `-125`, peer-close `-32`, bounded timeout `-110`, empty/full `-11`), `src/services.rs` (4 per-task `TaskContext` slots, atomic single-caller guard `ERR_BUSY = -16`, 16-slot generation-checked handle table with rights, attenuation and close-on-exit preserving descriptor 3 for `wc`), `apps/services.rs` & `apps/probe.rs` (ABI ops `10..=15` and 32x ring-3 close-on-exit runs).
- **Current checkpoint:**
  - `src/process.rs`, `src/task.rs`: replaced global `KERNEL_SP`/`BUDGET` with per-CPU 32-byte aligned `CPU_FRAMES: [CpuFrame; 2]` indexed by APIC ID via `cpuid` leaf 1 (`kernel_sp`, `budget`, `task_slot`, `user_active`).
  - `src/ipc.rs`: implemented real interruptible PIT-bounded waits in `ipc::recv` (capped at `MAX_WAIT_TICKS = 50`) using atomic `cli` check + `hal::idle()` (`sti; hlt`), restoring the caller's original `IF` flag on every return path; wakes on message arrival, cancellation, peer-close, or deadline expiration.
  - `apps/probe.rs`: verified real ring-3 blocking timeout (`ticks() - t0 >= 2`) on every one of the 32 repeated runs.
  - Updated `SDK.md`, `ARCHITECTURE.md`, `BUGS.md`, `PROGRESS.md`, `reports/RESULTS.md`, and `CONTEXT.md`.

Note: [releases/Luma-0.3-iso.zip](releases/Luma-0.3-iso.zip) still contains the previous `f95edb9` release ISO (`e585fd34...`). Do not confuse it with the newly validated `out/Luma-0.3.iso`.

## Next work package — browser prerequisites (continued)

1. Per-CPU `CPU_FRAMES` and interruptible PIT-bounded IPC waits are now verified in QEMU. `services::ACTIVE_SLOT` still enforces a single-caller invariant.
2. Next: add per-CPU TSS/RSP0 and GDT slots (so CPU 1 can safely enter ring 3) and enable concurrent multi-task ring-3 dispatch with cross-CPU IPC wakeup and isolation tests.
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
