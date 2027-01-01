# Production readiness review · 0.3

**Release decision: do not deploy.** This build is for disposable virtual machines. The custom kernel, drivers, process loader, compositor, and all 11 built-in ring-3 desktop GUI apps (`out/gui_apps.exe`) are native. Missing user identities, lack of a secure update channel, single-CPU ring-3 scheduling, lack of external internet routing or a browser, and unverified physical hardware prevent a general-purpose release. [Browser gates](BROWSER.md) and [tracked issues](BUGS.md) list the blockers.

Status applies only to the scope written in each row. “Tested and working” describes evidence from the specified VM configuration. Device and physical safety claims require separate physical validation, which is outside this project. No feature gains production status because the machine boots.

## Core and compatibility

| Scope | Classification | Evidence or gap |
|---|---|---|
| ISO, boot handoff, independent descriptor tables and IDT | Tested and working | verify.py, fault.log and desktop-96.log |
| Null, privileged and non-executable page rejection | Tested and working | isolation.log and diagnostic probes |
| Anonymous user mappings, close, offset reads, size and ticks | Tested and working | SYSCALL_OK in isolation.log. Restricted ABI v1. |
| General virtual memory and resource reclamation | Partially implemented | Bounded per-app arenas. No demand paging, memory pressure handling or general page return. |
| Preemption and multicore dispatch | Partially implemented | Bounded 8-thread preemptive round-robin kernel scheduler (`src/sched.rs`, `SCHED_OK`, `THREAD_OK`, `AP1_THREAD_OK`, quantum=2 ticks) with affinity, exit codes, deadlock/timeout/OOM failure checks, plus dedicated AP1 worker loop. No general load balancing or ring-3 multi-CPU user scheduling yet. |
| User sandbox and IPC | Partially implemented | Scoped command snapshots, per-CPU GDT/TSS/IST1/RSP0, per-CPU `CPU_FRAMES` and `CPU_TASK` slots, generation-checked handles, rights attenuation, close-on-exit, spinlock-protected bounded IPC channels (`MAX_CHANNELS = 16`, `QUEUE_CAP = 8`) with interruptible waits and cross-CPU `PING`/`PONG` (`IPC_OK`, `CROSS_IPC_OK`, `SYSCALL_OK`), plus static ELF64 `access_ok` and 46 Linux syscalls (`ELF_LOAD_OK`, `ACCESS_OK`, `LINUX_SYSCALLS_OK`). Kernel compositor retains top bar, dock, panels, window frames, pointer, and storage. |
| Accounts, authentication, lock screen, authorization, encryption | Not implemented | No protection for real secrets. File lock is a mutable attribute. |
| Kernel panic diagnosis and process recovery | Tested and working (built-in ring-3 apps) | `calc`, `words`, `writer`, `probe`, `elf_probe.elf`, and all 11 built-in desktop GUI apps (`Files`, `Writer`, `Terminal`, `Settings`, `Tasks`, `Software`, `Monitor`, `Alerts`, `Player`, `Network`, `Search`), including **Writer UI**, execute in isolated ring-3 processes (`out/gui_apps.exe` over `src/display_proto.rs`) with distinct fault codes (`-2`/`-3`/`-4`/`-5`), `AppHealth` tracking, arena/surface wipe, crash alerts, and proven post-crash intact data and recovery (`WRITER_CRASH_SAFE`, `GUI_CRASH_SAFE`). Kernel compositor (`src/desk.rs`) still runs in ring 0 and halts on kernel faults. |
| Driver framework | Partially implemented | Separate modules (`virtio-blk`, `virtio-net`, GOP, PS/2), fixed hardware discovery. No hot-plug bus or ring-3 driver isolation. |
| SDK, documented calls, app framework | Partially implemented | [SDK](SDK.md), built-in ring-3 PE32+ apps (`calc`, `words`, `writer`, `gui_apps` over `src/display_proto.rs`), and static ELF64 probe (`elf_probe.elf`). No public third-party GUI toolkit, dynamic ELF GUI apps, or compatibility guarantees. |
| Native Windows, Linux, macOS or POSIX runtimes | Partially implemented (static ELF64 subset) | PE subset uses Luma ABI only; static ELF64 loader supports 46 `musl`-targeted Linux x86-64 syscalls (`ELF_LOAD_OK`, `ACCESS_OK`, `LINUX_SYSCALLS_OK`). No dynamic ELF interpreter, arbitrary third-party/dynamic ELF GUI apps, Win32 services, or macOS runtime. |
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
| Legacy `virtio-net` and offline IPv4 (`DHCPv4`, `ARP`, `ICMP`, `UDP`, `TCP`) | Tested and working (offline QEMU SLIRP) | `src/virtio_net.rs` + `smoltcp 0.12.0` complete DHCPv4 (`10.0.2.15/24`, gw `10.0.2.2`, dns `10.0.2.3`), ARP resolution, and real virtqueue UDP/TCP exchange against offline QEMU SLIRP (`-netdev user,id=net0,restrict=on` in `net_test.py`: `VIRTIO_NET`, `NET_DHCP_OK`, `NET_ARP_OK`, `NET_UDP_TCP_OK`), plus loopback ICMP/UDP/TCP fallback when no NIC is attached (`SMOLTCP_OK`, `AP1_WORK`). |
| External internet routing, IPv6, WAN TLS/DNS, VPN, proxy and firewall | Not implemented | External internet routing remains disabled/unsupported (`restrict=on` offline peer only; default `vm.py` uses `-nic none`). In-kernel `rustls` TLS 1.2 passes loopback unit verification (`CRYPTO_OK`), with no WAN transport, IPv6, live DNS, VPN, proxy, or firewall. |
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

## Licensing, zero custom crypto, and reproducibility

### Adopted crates (`Cargo.lock`) and asset licenses

All kernel dependencies are declared in `Cargo.toml`, pinned in `Cargo.lock` (checked with `cargo build --locked` / `cargo rustc --locked`), and built exclusively from permissive OSI-approved open-source crates (`apps/Cargo.toml` / `apps/Cargo.lock` depend on zero external crates):

| Crate / Asset | Exact Version | Verified Permissive License | Purpose in Luma |
|---|---|---|---|
| `fontdue` | `0.9.5` | `MIT OR Apache-2.0 OR Zlib` | Runtime TTF rasterization into the shared glyph atlas |
| `tiny-skia` | `0.11.4` | `BSD-3-Clause` | Anti-aliased 2D vector primitives (`no-std-float`) |
| `libm` | `0.2.16` | `MIT` | `no_std` math support |
| `hashbrown` | `0.15.5` | `MIT OR Apache-2.0` | `no_std` hash maps for font glyph caching and `rustls` |
| `linked_list_allocator` | `0.10.6` | `Apache-2.0/MIT` | Spinlock-guarded kernel `#[global_allocator]` |
| `starry-fatfs` | `0.4.1-preview.2` | `MIT` | `no_std` FAT12/FAT16 seed & in-memory volume access (`src/fat.rs`) |
| `sha2` | `0.10.9` | `MIT OR Apache-2.0` | SHA-256 / SHA-384 hashing and entropy conditioning |
| `hmac` | `0.12.1` | `MIT OR Apache-2.0` | HMAC / TLS 1.2 PRF primitives |
| `aes-gcm` | `0.10.3` | `Apache-2.0 OR MIT` | AES-128-GCM / AES-256-GCM AEAD |
| `chacha20poly1305` | `0.10.1` | `Apache-2.0 OR MIT` | ChaCha20-Poly1305 AEAD |
| `ed25519-dalek` | `2.2.0` | `BSD-3-Clause` | Ed25519 signature verification/signing |
| `x25519-dalek` | `2.0.1` | `BSD-3-Clause` | X25519 key exchange |
| `rustls` | `0.23.49` | `Apache-2.0 OR ISC OR MIT` | `no_std` TLS 1.2 protocol engine (`custom-provider`) |
| `rustls-pki-types` | `1.16.0` | `MIT OR Apache-2.0` | X.509/PKI certificate and key types |
| `rustls-webpki` | `0.103.17` | `ISC` | Certificate chain validation |
| `smoltcp` | `0.12.0` | `0BSD` | `no_std` Ethernet/ARP/IPv4/DHCPv4/ICMP/UDP/TCP stack |
| `zeroize` | `1.9.2` | `Apache-2.0 OR MIT` | Zeroing sensitive key/secret buffers on drop |
| `subtle` | `2.6.1` | `BSD-3-Clause` | Constant-time comparisons |
| `assets/Manrope.ttf` | — | `OFL-1.1` ([OFL.txt](assets/OFL.txt)) | Bundled UI typeface |

### Zero custom cryptography & GitHub publication audit

- **Zero custom cryptography:** `src/crypto.rs` contains zero hand-rolled block ciphers, stream ciphers, hashes, MACs, elliptic-curve arithmetic, AEAD constructions, or TLS state machines. All cryptographic primitives and TLS 1.2 state handling come strictly from the audited `RustCrypto`, `dalek`, and `rustls` crates above; hardware/tick entropy (`RDTSC`, PIT ticks, CPUID-guarded `RDRAND`) is conditioned strictly via `sha2::Sha256`.
- **Zero copyleft / proprietary contamination:** Neither `Cargo.lock` nor `apps/Cargo.lock` contains GPL, AGPL, SSPL, or proprietary crate dependencies. Note: `rustls-webpki` lists `ring 0.17.14` (`ISC`/`OpenSSL`-derived permissive) as a Cargo feature metadata entry in `Cargo.lock`, while Luma builds `rustls` with `custom-provider` (`tls12`, no `ring` backend compiled) and uses zero custom crypto.
- **Reproducibility and GitHub publication:** Safe for public GitHub publication (`assets/OFL.txt` and `rust-std` licenses are archived alongside CI artifacts; `Cargo.lock` and `apps/Cargo.lock` pin all crate versions). Rust target archives and the optional formatter have SHA-256 integrity checks. The configured compiler, Python packages, and QEMU are existing host tools, not vendored copies. No third-party browser or OS image is redistributed. A production end-user release still requires an explicit repository-level distribution license chosen by the owner and release signing.
