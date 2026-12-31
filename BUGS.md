# Open issues and release gates

| ID | Severity | Reproduction or risk | Acceptance test |
|---|---|---|---|
| K01 | Blocker | Window manager and most programs share supervisor privileges. An unexpected kernel fault halts the guest. | Independently crash and restart each GUI process with protected IPC. |
| K02 | Blocker | CPU 1 handles one worker only. No general thread lifecycle or scheduler fairness. | Verify cancellation, wakeup and scheduling latency under controlled contention. |
| K03 | Medium | Trap frames are now per-CPU (`CPU_FRAMES`) and IPC supports interruptible bounded waits, but `services::ACTIVE_SLOT` keeps a single-caller invariant until concurrent multi-CPU user dispatch has isolated per-CPU TSS/RSP0 and cross-CPU wakeup tests. | Run two independent ring-3 tasks concurrently across CPUs with cross-CPU IPC wakeup and fault isolation. |
| F01 | Blocker | Fixed snapshots lack authenticated ownership, general directories and a migration protocol. | Validate torn writes and upgrades against a copy of each supported format. |
| F02 | High | Each durable edit rewrites a 23,040-byte body and 512-byte commit sector. Device completion uses bounded polling. | Introduce event-driven completion and explicit durability boundaries without losing acknowledged edits. |
| F03 | High | Commands recompiled with different bytes can appear removed on an older mounted volume. | Version the catalog and implement authenticated package migration. |
| B01 | Blocker | No supported browser backend, transport or secure profile services. | Pass every gate in BROWSER.md with a real sandboxed engine. |
| N01 | Blocker | Only local ICMP exists. | Isolated VM peer with network policy and protocol correctness tests. |
| U01 | High | The desktop has a fixed resolution and ASCII-only text. Some wide labels and long commands can be clipped. | Fit tests on all supported surfaces and text settings. |
| U02 | High | No supported shutdown sequence or suspend. | Flush and quiesce services, request VM poweroff and verify data after cold restart. |
| T01 | High | No authorized matched Windows/Linux images, extended stress results or hardware coverage. | Same backend, profile, workloads and readiness criteria before comparative claims. |
| T02 | High | Build identity is verified locally but no signed release infrastructure exists. | Owner-controlled signing, provenance, update verification and rollback behavior. |

## Resolved or reduced in 0.3

- Separate the interactive log from headless test output so a running 0.2 session does not block validation.
- Give the Luma wordmark a menu. The desk button has a separate hit target.
- Validate descriptor closure, anonymous mapping exhaustion and wiping across repeated user invocations.
- Limit browser UI to an explicit unsupported status. No substitute viewer.
- Keep the preexisting ISO separate during development. Version 0.3 uses its own filename.
