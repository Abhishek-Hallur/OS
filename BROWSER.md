# Browser readiness review

**Decision for 0.3 — no default browser is installed.** Settings reports Unsupported. There is no substitute viewer, fabricated network state, fake download path, disabled-sandbox launch or redirect to a host browser. Do not enter real credentials into this OS.

## Why the executable cannot ship

Luma launches synchronous, fixed-base PE32+ programs with no imports, no writable sections and no general runtime. Each has a 64 KiB anonymous mapping window and a 32 KiB stack. The local catalog permits two command packages. Chromium requires services far beyond the current interface.

The upstream [Linux build instructions](https://chromium.googlesource.com/chromium/src/+/main/docs/linux/build_instructions.md) specify at least 8 GB of RAM and 100 GB of free space for a development build. These are build requirements, not a measurement of Chromium's runtime footprint. No checkout, build or third-party browser redistribution was attempted. The normal VM budget remains 96 or 192 MiB. The native kernel cannot execute a stock Linux or Windows browser binary.

| Gate | Current evidence | Acceptance condition |
|---|---|---|
| Address spaces and memory | New versioned trap ABI and bounded non-executable map, protect and unmap operations | Scalable allocator, reclamation, reservations, file mapping, guard tests and W^X policy for generated code |
| Files and clocks | One read-only document snapshot, length, offset reads, close and monotonic ticks | Directory handles, open and write, locking, atomic rename, quotas, wall time and time zones |
| Multiprocess browser | Two known native tools run sequentially; 4 per-task `TaskContext` slots and 8-slot preemptive kernel scheduler (`src/sched.rs`) exist | User process launch, exit status, threads, synchronization, rights-bearing handles, shared buffers and waitable events |
| IPC | 8 spinlock-protected bounded IPC channel pairs with FIFO backpressure, handle transfer move semantics, cancellation, peer-close and interruptible PIT-bounded waits (`src/ipc.rs`, `IPC_OK`, `CROSS_IPC_OK`) | Full brokered message channels, service supervision and user-mode window protocol. See [Chromium Mojo and services](https://chromium.googlesource.com/chromium/src/+/main/docs/mojo_and_services.md). |
| Isolation | Restricted CPL3 entry, supervisor-only kernel and bounded syscalls | Separate renderer and broker policies, resource budgets, untrusted input isolation and independent security review. The [Chromium Linux sandbox design](https://chromium.googlesource.com/chromium/src/+/main/sandbox/linux/README.md) describes Linux-specific isolation mechanisms. |
| Network and HTTPS | Virtual NIC absent. IPv4 ICMP loopback only. | Private test link, Ethernet, DHCP, DNS, TCP, IPv6, verified time, OS entropy, maintained TLS and a trust store. Verify certificate errors in offline fixtures first. |
| Graphics | Dynamic widescreen GOP software surface (verified at `1920x1080`), frosted glass chrome, anti-aliased rounded rects; no public window ABI | GUI surfaces, input events, fonts, clipboard mediation, shared textures, GPU process, driver isolation and WebGL validation |
| Profile and downloads | Eight ASCII document slots | Authenticated profiles, secure secret storage, binary files and user-selected download destinations |
| Maintenance | Two allowlisted commands. No browser package. | Signed manifests, dependency and license review, atomic updates, rollback protection, patched browser engine and sandbox regression tests |

## Options that preserve the custom kernel

1. Port an actual Chromium platform backend after establishing the services above. Maintain a native process broker, OS integration and graphics layer. This avoids pretending the OS already implements a Linux ABI, but imposes a large maintenance cost.
2. Introduce a compatibility subsystem. Start with static ELF64, then implement documented files, threads, signals, synchronization and virtual memory semantics. See [Linux ELF behavior](https://docs.kernel.org/userspace-api/ELF.html) and [mmap](https://man7.org/linux/man-pages/man2/mmap.2.html). Dynamic loading and the browser sandbox are separate gates. Passing small ELF programs would not establish Chromium support.
3. A Windows compatibility path needs a loader, imports, API services and a userspace runtime. [PE container support](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format) alone does not supply Win32. Replacing the kernel, embedding a Linux VM as the product, or delegating browsing to the host is outside this design.

## Release criteria

Only register an actual browser after HTTPS validation, JavaScript, WebGL, extensions, profile separation, bookmarks, cookies, password storage, downloads, notification permissions, competing browser registration and automatic update recovery all pass. Conduct legal and licensing review for the exact distribution, branding, codecs and components before redistributing a third-party build. All of those browser-facing features are **Not implemented**.
