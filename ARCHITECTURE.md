# Kernel and application architecture

## Boot and trusted boundary

build.py assembles an ISO9660 and El Torito optical image with a FAT16 EFI boot partition. verify.py follows the directory and cluster chain and compares the full EFI payload. EDK II loads the executable at EFI/BOOT/BOOTX64.EFI. src/hal.rs obtains graphics and the firmware memory map, then exits boot services. The kernel loads CR3, its own GDT, TSS and IDT, and switches from the firmware stack onto a private 256 KiB desktop stack. It uses the 8259 PIC and nominal 100 Hz PIT. Exceptions select IST1 on an independent 16 KiB stack.

The bootstrap allocator claims pages from the largest suitable conventional region below 4 GiB. It does not recycle arbitrary pages. Two package arenas, the block DMA area and desktop buffers have fixed capacities. The kernel uses supervisor identity mappings covering the low 4 GiB, splits selected large pages and enables NX and CR0.WP. Kernel text is read-only executable. Page zero and desktop and worker guards are inaccessible. The optional AP startup page is executable. No general MMIO cache policy, IOMMU, ASLR or hardware security certification.

## Dispatch

src/task.rs saves integer and FXSAVE state. On a single CPU, timer interrupts preempt the desktop for queued loopback requests. The worker yields via interrupt 129. With the two-CPU TCG profile, src/smp.rs selects a conventional low page, builds a real-mode startup trampoline and uses xAPIC INIT and SIPI to start APIC ID 1. The AP installs its own private GDT, TSS (dedicated `RSP0` and `IST1` stacks) via `src/segments.rs` and a private IDT, verifies cross-CPU bounded IPC (`PING`/`PONG` -> `CROSS_IPC_OK`), waits in HLT and handles queued loopback work on IPI wakeup. State publication and counters use atomics. Queue checks happen with interrupts disabled before STI and HLT to avoid a missed wakeup. Only this worker and cross-CPU IPC test run on CPU 1. No general multicore task migration, balancing, ACPI topology enumeration or evidence of parallel host speedup.

## Native processes and ring-3 GUI isolation

The three utility images in `apps/` and 11 clients in `apps/gui_apps/` compile separately through `apps/Cargo.toml`. The kernel checks the PE32+ machine, entry, base, subsystem, section permissions and imports of bundled images.

Each GUI invocation uses its own VMM-backed page tables, NX stack and private I/O and heap pages. The compositor invokes one client synchronously per event. State lives in the kernel between calls. A process owner releases frames on return, including partial load failures.
- The SDK in `apps/gui_sdk/` reads a bounded snapshot on descriptor 3. Clients draw to mapped surfaces and send damage and intents over IPC. The kernel checks the allowed intent kinds for each client. Clipboard staging pages are mapped for copy-capable events. Direct clipboard reads are limited to Terminal and Search paste keystrokes. Files and Writer use kernel paste operations.
- The kernel compositor (`src/desk.rs`) exclusively owns the GOP framebuffer, `SurfacePool` (bounded LRU surface cache with on-demand `Paint` fallback), wallpaper, top bar (`chrome`), floating dock, panels (`Menu`, `Quick Controls`, `Window Overview`), window frames/shadows/titlebars/controls/snapping, pointer, and `virtio-blk` storage.
- If any ring-3 app or GUI view faults (`#DE`/`#UD`, `#GP`, `#PF`, or budget timeout), all pending `OP_APP_INTENT` messages and surface updates from that invocation are discarded, its arena/scratch buffers are wiped, handles are closed, `AppHealth` / `GUI_HEALTH` records the fault, Alerts notifies the user, and saved documents plus all other windows remain intact (`WRITER_CRASH_SAFE`, `GUI_CRASH_SAFE`).

The kernel reserves 16 private pages per PE address space for on-demand NX mappings and enters ring 3 with `IRETQ`. Trap return state (`kernel_sp`, `budget`, `task_slot`, `user_active`, and `SYSCALL` scratch fields) lives in per-CPU 64-byte `CpuFrame` slots (`CPU_FRAMES`) indexed by APIC ID (`cpuid` leaf 1). `INT 80h` selects a DPL3 gate with TSS `RSP0`. `src/services.rs` owns per-task invocation contexts (`MAX_TASKS = 16`, each with a 16-slot generation-checked handle table, access rights and close-on-exit) guarded by an atomic single-caller lock (`ERR_BUSY`). `src/ipc.rs` provides a fixed pool of `MAX_CHANNELS = 16` bounded IPC channel pairs (`QUEUE_CAP = 8`) with FIFO backpressure, handle transfer move semantics, cancellation, peer-close reporting and interruptible PIT-bounded waits (capped at 50 ticks). The [versioned ABI](SDK.md) allows returning calls for clock, memory, descriptor, handle and IPC operations. Call 1 exits, returning a length in `RDX`.

Static ELF64 diagnostic programs use `src/elf.rs`, `src/linux.rs` and the preemptive scheduler. The isolation build exercises thread creation, futex waits, pipes, polling, child execution and wait status. PE clients still run synchronously. No dynamic linker, general POSIX compatibility, signed package installation or public ELF launcher is available.

## File durability

src/block.rs recognizes only virtio block at PCI 00:06.0, with the expected legacy device, dedicated serial, 2048-sector capacity, flush feature and sector-zero marker. The launcher supplies the device through a project-local regular file. One request can be outstanding. DMA pages remain reserved after errors. The transport follows the legacy split queue layout of the [OASIS virtio specification](https://docs.oasis-open.org/virtio/virtio/v1.2/virtio-v1.2.html).

src/storage.rs writes the inactive 23,040-byte body, flushes it, then writes and flushes a commit sector. Headers start at LBAs 8 and 56. Recovery checks generation, parity, CRC32, bounded field lengths and encoded document contents. The newest valid generation wins. If neither is valid and metadata is damaged, saving is disabled. This ordering draws on the durability principle in the [Linux ext4 journal documentation](https://www.kernel.org/doc/html/latest/filesystems/ext4/journal.html). Luma uses alternating full snapshots and does not implement ext4. CRC detects accidental damage only. Disk failures, partial sector writes and power loss still require broader testing.

The initial volume imports two user guides from a read-only FAT12 root. There are no seeded user projects or demo clips. Slash-separated names are flat keys. Compression encodes repeated text using an 8-bit backward distance with checked expansion. A compressed payload can be shorter, but file slots and full snapshot transfers remain fixed. The read-only attribute is user-toggleable and is not an access control boundary.

## Desktop

A bounded PS/2 poll loop feeds the native compositor. UEFI selects a GOP mode before exiting boot services. The kernel allocates one 32-bit software canvas at the selected width and height, rounded up to whole pages. At 1920 by 1080 this requires 2,025 pages or about 7.91 MiB for the canvas alone. Pointer and timer updates can use small rectangles. Other changes can repaint the whole scene. Client areas of all 11 built-in apps are rendered in ring 3 (`gui_apps.exe`) using the shared `fontdue` glyph atlas (`src/gfx.rs::export_glyph_atlas`) and composited with rounded corners via `Canvas::blit_client_surface`. The Player ring-3 view parses current document bytes into bounded monochrome PBM frames; motion uses elapsed PIT ticks. Rendering is software only (`tiny-skia` + `fontdue`).

The desktop chooses a font and icon atlas for the effective scale. Compact headers use shorter labels for overview and search in both drawing and click detection. Window placement accounts for the scaled bar and dock. The UI_SCALE trace records the first frame at each new scale after copying it to the GOP surface. It does not measure physical monitor refresh.

The marked virtual volume's display preference occupies sector 104. Settings updates its selected mode only when the disk accepts and flushes that sector. An unknown LUMA-FS signature or version disables writes to the entire volume, including that separate preference sector. The guest can still show an older readable snapshot. Edits made in that state are volatile. This protection does not supply a format migration or backup mechanism.

## Networking and cryptography

`src/virtio_net.rs` scans PCI bus 0 for legacy `virtio-net` (`0x1AF4:0x1000`, `addr=07.0`), configures RX/TX virtqueues on the BSP, and integrates with `smoltcp 0.12.0` (`src/net.rs`). When attached to offline QEMU SLIRP (`-netdev user,id=net0,restrict=on`), it completes DHCPv4, ARP, UDP, and TCP (`net_test.py`). When booted with `-nic none` (the default), `src/net.rs` falls back cleanly to in-memory loopback (`SMOLTCP_OK`, `AP1_WORK` on AP1). External internet routing remains disabled/unsupported.

`src/crypto.rs` provides SHA-256/384, HMAC, AES-GCM, ChaCha20-Poly1305, Ed25519, X25519, and `rustls` TLS 1.2 (`custom-provider`, `CRYPTO_OK`) via third-party crates and a Luma-specific provider. The entropy fallback uses timing and counters. This is unsuitable for real credentials or production TLS.

## Compatibility investigation

The [Microsoft PE reference](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format) describes a container used for several platform ABIs. The PE loader handles only the fixed subset above. Ordinary Windows programs also require imports, relocations, TLS, exception handling, DLL loading and Win32 services. For Linux compatibility, `src/elf.rs` and `src/linux.rs` now execute static ELF64 binaries using `SYSCALL`/`SYSRET` and a restricted syscall subset (`out/elf_probe.elf`). Dynamic ELF execution adds an interpreter and loader conventions documented by the [Linux userspace API](https://docs.kernel.org/userspace-api/ELF.html), which are not yet implemented. Arbitrary third-party Windows or dynamic ELF GUI applications cannot run today; keep untrusted third-party binaries disabled until full sandboxing, multi-CPU user scheduling, resource accounting and exception coverage are established.

## Integration boundaries

The kernel filters application actions by the dispatching view ID. Writer and Player receive only the current active file. Files can browse all slots including Trash. Search can inspect non-trashed contents. Terminal commands and notices go to their own views. These restrictions limit unintended sharing, but no user identities or per-user permissions exist.

The static ELF diagnostic is a bundled Rust program built without a standard library. It tests the register ABI directly. Arbitrary ELF loading stays disabled. Wall-clock requests return ENOSYS. The diagnostic suite checks futex wake, mismatch and timeout. The guest supports monotonic ticks. Requests for inaccessible or execute-only anonymous mappings are rejected because the current page-table implementation cannot enforce them. The diagnostic socket fixture is separate from the offline VirtIO stack.
