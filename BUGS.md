# Open issues and release gates

| ID | Severity | Reproduction or risk | Acceptance test |
|---|---|---|---|
| K01 | Blocker (PARTIAL) | `calc`, `wc`, and Writer (**edit engine isolated, UI still in kernel**) run in isolated ring-3 processes (`WRITER_CRASH_SAFE`). The remaining 9 desktop GUI views and compositor still share supervisor privileges; an unexpected kernel fault halts the guest. | Move remaining GUI apps and Writer UI to ring-3 processes over bounded IPC and independently crash/restart each without losing other apps. |
| K02 | Medium | Bounded kernel thread scheduler (`src/sched.rs`, 8 slots, round-robin quantum=2 ticks, affinity, deadlock/timeout/OOM tests) and AP1 execution (`AP1_THREAD_OK`) are verified. Remaining: general multi-CPU load balancing, ring-3 user thread preemption on CPU 1, and scheduling latency measurements under contention. | Verify contention fairness, wakeup latency and simultaneous ring-3 scheduling across both CPUs. |
| K03 | Low | Per-CPU GDT/TSS/IST1/RSP0, per-CPU `CPU_FRAMES`, per-CPU `CPU_TASK` slots, spinlock-protected IPC channels and cross-CPU `PING`/`PONG` (`CROSS_IPC_OK`) are verified. Remaining: concurrent ring-3 user entry scheduled from CPU 1. | Schedule and fault-isolate two independent ring-3 processes running simultaneously on CPU 0 and CPU 1. |
| F01 | Blocker | Fixed snapshots lack authenticated ownership, general directories and a migration protocol. | Validate torn writes and upgrades against a copy of each supported format. |
| F02 | High | Each durable edit rewrites a 23,040-byte body and 512-byte commit sector. Device completion uses bounded polling. | Introduce event-driven completion and explicit durability boundaries without losing acknowledged edits. |
| F03 | High | Commands recompiled with different bytes can appear removed on an older mounted volume. | Version the catalog and implement authenticated package migration. |
| B01 | Blocker | No supported browser backend, transport or secure profile services. | Pass every gate in BROWSER.md with a real sandboxed engine. |
| N01 | Blocker | Only local ICMP exists. | Isolated VM peer with network policy and protocol correctness tests. |
| U01 | Low | [All 16 matrix rows passed](https://github.com/Abhishek-Hallur/OS/actions/runs/53093250388), including three formerly skipped 200% combinations. 1366×768 remains blocked on the affected QEMU profile. Small screens outside the matrix, per-app clipping, non-ASCII text and live mode switching remain open. | Test each view at high scale before expanding the support claim. |
| U02 | High | No supported shutdown sequence or suspend. | Flush and quiesce services, request VM poweroff and verify data after cold restart. |
| T01 | High | No authorized matched Windows/Linux images, extended stress results or hardware coverage. | Same backend, profile, workloads and readiness criteria before comparative claims. |
| T02 | High | Build identity is verified locally but no signed release infrastructure exists. | Owner-controlled signing, provenance, update verification and rollback behavior. |

## Resolved or reduced in 0.3

- The [first remote run](https://github.com/Abhishek-Hallur/OS/actions/runs/53092955200) passed the scale round-trip, 200% window controls and display save/restart tests. The narrower desktop cases belong to the next revision.
- Unknown LUMA-FS signatures and versions now block saves, including changes to the display preference sector. Failed display changes retain the old selection and raise an alert. This reduces F01. The filesystem still needs a migration protocol and ownership checks.

- Separate the interactive log from headless test output so a running 0.2 session does not block validation.
- Give the Luma wordmark a menu. The desk button has a separate hit target.
- Validate descriptor closure, anonymous mapping exhaustion and wiping across repeated user invocations.
- Limit browser UI to an explicit unsupported status. No substitute viewer.
- Keep the preexisting ISO separate during development. Version 0.3 uses its own filename.
