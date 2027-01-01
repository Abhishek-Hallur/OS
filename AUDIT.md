# Production readiness review · 0.3

**Release decision: do not deploy.** This build is for disposable virtual machines. The custom kernel, drivers, process loader and desktop are native. The privileged desktop, missing user identities, lack of a secure update channel and minimal networking prevent a general-purpose release. [Browser gates](BROWSER.md) and [tracked issues](BUGS.md) list the blockers.

Status applies only to the scope written in each row. “Tested and working” describes evidence from the specified VM configuration. Device and physical safety claims require separate physical validation, which is outside this project. No feature gains production status because the machine boots.

## Core and compatibility

| Scope | Classification | Evidence or gap |
|---|---|---|
| ISO, boot handoff, independent descriptor tables and IDT | Tested and working | verify.py, fault.log and desktop-96.log |
| Null, privileged and non-executable page rejection | Tested and working | isolation.log and diagnostic probes |
| Anonymous user mappings, close, offset reads, size and ticks | Tested and working | SYSCALL_OK in isolation.log. Restricted ABI v1. |
| General virtual memory and resource reclamation | Partially implemented | Bounded per-app arenas. No demand paging, memory pressure handling or general page return. |
| Preemption and multicore dispatch | Partially implemented | Bounded 8-thread preemptive round-robin kernel scheduler (`src/sched.rs`, `SCHED_OK`, `THREAD_OK`, `AP1_THREAD_OK`, quantum=2 ticks) with affinity, exit codes, deadlock/timeout/OOM failure checks, plus dedicated AP1 worker loop. No general load balancing or ring-3 multi-CPU user scheduling yet. |
| User sandbox and IPC | Partially implemented | Scoped command snapshots, per-CPU GDT/TSS/IST1/RSP0, per-CPU `CPU_FRAMES` and `CPU_TASK` slots, generation-checked handles, rights attenuation, close-on-exit, spinlock-protected bounded IPC channels with interruptible waits and cross-CPU `PING`/`PONG` (`IPC_OK`, `CROSS_IPC_OK`, `SYSCALL_OK`). Desktop remains privileged. |
| Accounts, authentication, lock screen, authorization, encryption | Not implemented | No protection for real secrets. File lock is a mutable attribute. |
| Kernel panic diagnosis and process recovery | **PARTIAL** | `calc`, `wc`, `probe`, and Writer (**edit engine isolated, UI still in kernel**) run in isolated ring-3 processes with distinct fault codes (`-2`/`-3`/`-4`/`-5`), `AppHealth` tracking, arena wipe, crash alerts, and proven post-crash intact data (`WRITER_CRASH_SAFE`). Remaining 9 built-in desktop GUI views still share kernel privileges; kernel faults halt. |
| Driver framework | Partially implemented | Separate modules, fixed hardware discovery. No hot-plug bus or driver isolation. |
| SDK, documented calls, app framework | Partially implemented | [SDK](SDK.md), two commands and diagnostic PE. No public GUI toolkit or compatibility guarantees. |
| Native Windows, Linux, macOS or POSIX runtimes | Not implemented | PE subset uses Luma ABI only. No Linux ELF runtime or Win32 services. |
| Package installation, removal and reload for calc and wc | Tested and working | Software actions, execution and lifecycle_test.py |
| Store catalog, dependency resolver, signature verification and upgrades | Not implemented | No third-party distribution. Only trusted built-ins match release bytes. |
| System update, rollback, safe mode and recovery OS | Not implemented | Snapshot fallback only covers the volume. |

## Daily use

| Scope | Classification | Evidence or gap |
|---|---|---|
| Document creation, editing, readback and reboot | Tested and working | storage_test.py, glyph checks and two generations |
| Corrupt newest snapshot fallback | Tested and working | Independent CRC calculation and remount after test image mutation |
| Refuse writes to unknown snapshot versions and signatures | Tested and working | [Hosted run b2143e8](https://github.com/Abhishek-Hallur/OS/actions/runs/53092955200) used disposable virtual volumes, attempted edits, checked byte-for-byte preservation and verified a rejected display change raised Alerts. |
| Interrupted writes and legacy reads | Partially implemented | The same run passed torn-header, changed-body, dual-corruption and legacy checksum fixtures. These are offline mutations. In-flight device failures and format migration remain open. |
| Compression, read-only toggle and persisted appearance | Tested and working | VM unit checks and lifecycle_test.py |
| Copy, move, trash, restore, permanent deletion | Implemented but untested | Individual UI paths require dedicated end-to-end tests |
| File previews and search | Partially implemented | Text and PBM previews, linear name/content search. No persistent index. |
| Mounted volumes, hierarchical directories, archives, associations, network shares | Partially implemented | Single marked virtual block volume and flat path keys. No directories, standard archive format, registry or network drives. |
| Browser, alternative browser installation and all requested web features | Not implemented | Settings reports unsupported. No host delegation. |
| Office suite, PDF reader, native editor toolchain and debugger | Not implemented | Plain text writer only. Development tools run on build host. |
| Media | Partially implemented | User-authored P1 stills and frame sequences. No audio, standard video codecs or synchronization. |
| Menu, overview, theme selection, quick controls | Tested and working | Keyboard navigation and VM captures in panel_test.py |
| Dock, drag, snapping, virtual desks, search, notifications | Partially implemented | Native compositor and event handlers. No exhaustive hit-test or usability verification. |
| Notification history, individual dismissal and search result scrolling | Implemented but untested | Needs boundary coverage |
| Keyboard shortcuts, reduce motion and enlarged pointer | Partially implemented | Control toggles tested. No assistive API, screen reader or complete focus navigation. |
| Additional layouts, localization, Unicode, trackpad gestures | Not implemented | US set-1 keymap and bounded ASCII documents |
| Display modes, scaling, GPU acceleration, refresh rates and external monitors | Partially implemented | [94c8dd8 hosted checks](https://github.com/Abhishek-Hallur/OS/actions/runs/53093250388) passed 16 QEMU combinations. Each of 1024×768, 1280×720, 1280×800 and 1920×1080 ran at 100%, 125%, 150% and 200%. Each checked mode, presented scale, menu input and a persisted Settings change. 1366×768 remains excluded on TCG with the affected stride. No physical or GPU acceleration claim. |

## Connectivity and devices

| Scope | Classification | Evidence or gap |
|---|---|---|
| Local IPv4 ICMP request/reply | Tested and working | Checksums, queued ECHO operations and AP1_WORK traces |
| Ethernet, external IPv4 and IPv6, TCP, UDP, DNS, DHCP, VPN, proxy and firewall | Not implemented | QEMU NIC disabled. No external route. |
| Wi-Fi discovery, WPA2/3, credentials and reconnect | Not implemented | No wireless transport or secret store |
| Bluetooth discovery, pairing, audio, HID or reconnect | Not implemented | No stack |
| USB hot-plug, printer, webcam, microphone and sound | Not implemented | PS/2 input only |
| Emulated keyboard and mouse | Partially implemented | VM keystroke and mouse click tests. No gesture or pointer acceleration support. |
| Sleep, wake, shutdown, hibernation and battery management | Not implemented | Closing the VM is a host action. HLT idling is not system sleep. |
| Thermal behavior, physical power, real display timings and laptop compatibility | Requires physical hardware validation | Outside VM-only authorization. No drivers or physical safety claims. |

## Coverage of requested tests

| ID | Domain | Current evidence and missing tests |
|---|---|---|
| 1–2 | Kernel, memory, process isolation, scheduling | Fault image, syscall lifetime, mapping checks, desktop and SMP boots. No arbitrary workload campaign. |
| 3–4 | Persistence, packages | CRC, rollback, package lifecycle, blocked edit. Updates unsupported. |
| 5–7 | Wireless, Bluetooth and USB failures | Blocked by absent implementations. No passing placeholder tests. |
| 8 | Network security and permissions | Invalid local checksum and closed descriptor. No network policy or authenticated ACL testing. |
| 9 | Audio, video and display | PBM frame checks, text masks, compositor captures. No audio or GPU. |
| 10 | CPU and memory stress | 96 MiB boot, bounded mapping exhaustion. No sustained CPU saturation. |
| 11–12 | Shutdown recovery and updates | Offline corruption on a dedicated test disk. No interrupted write matrix or OS rollback. |
| 13 | UI and accessibility | App and panel scripts, toggles and window focus. No assistive technology validation. |
| 14–16 | Soak, leaks, concurrency, fuzzing | 32 ABI runs, 512 deterministic codec round trips, malformed inputs. No long-duration soak, race detector, leak proof or general fuzz campaign. |
| 17–18 | VM matrix, suspend/resume | See hardware.csv. Resume unavailable. |

## Licensing and reproducibility

The bundled Manrope font has its [OFL](assets/OFL.txt). Rust target archives and the optional formatter have integrity checks. The configured compiler, Python packages and QEMU are existing host tools, not vendored copies. Dependency versions are documented but the host toolchain is not hermetically pinned. No third-party browser or OS image is redistributed. A complete release requires dependency provenance, license review, signing and a project distribution license chosen by the owner.
