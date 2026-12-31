# Kernel and application architecture

## Boot and trusted boundary

build.py assembles an ISO9660 and El Torito optical image with a FAT16 EFI boot partition. verify.py follows the directory and cluster chain and compares the full EFI payload. EDK II loads the executable at EFI/BOOT/BOOTX64.EFI. src/hal.rs obtains graphics and the firmware memory map, then exits boot services. The kernel loads CR3, its own GDT, TSS and IDT, and switches from the firmware stack onto a private 256 KiB desktop stack. It uses the 8259 PIC and nominal 100 Hz PIT. Exceptions select IST1 on an independent 16 KiB stack.

The bootstrap allocator claims pages from the largest suitable conventional region below 4 GiB. It does not recycle arbitrary pages. Two package arenas, the block DMA area and desktop buffers have fixed capacities. The kernel uses supervisor identity mappings covering the low 4 GiB, splits selected large pages and enables NX and CR0.WP. Kernel text is read-only executable. Page zero and desktop and worker guards are inaccessible. The optional AP startup page is executable. No general MMIO cache policy, IOMMU, ASLR or hardware security certification.

## Dispatch

src/task.rs saves integer and FXSAVE state. On a single CPU, timer interrupts preempt the desktop for queued loopback requests. The worker yields via interrupt 129. With the two-CPU TCG profile, src/smp.rs selects a conventional low page, builds a real-mode startup trampoline and uses xAPIC INIT and SIPI to start APIC ID 1. The AP installs a private IDT, waits in HLT and handles queued loopback work on IPI wakeup. State publication and counters use atomics. Queue checks happen with interrupts disabled before STI and HLT to avoid a missed wakeup. Only this worker is assigned to CPU 1. No general multicore task migration, balancing, ACPI topology enumeration or evidence of parallel host speedup.

## Native processes

Each of apps/calc.rs and apps/words.rs compiles independently into a fixed-base PE32+ native executable. src/process.rs checks the section layout, machine, subsystem, base, entry and imports of trusted release images. Each has a distinct PML4, protected low mappings, user RX code and read-only constants starting above 4 GiB, a writable NX output page, an unmapped gap and 32 KiB NX stack. Only calc maps a read-only argument page. Word Count reads a bounded snapshot via descriptor 3. The kernel reserves 16 private pages per address space for on-demand NX mappings and enters ring 3 with IRETQ. INT 80h selects a DPL3 gate with TSS RSP0. src/services.rs owns per-task invocation contexts (4 slots, each with a 16-slot generation-checked handle table, access rights and close-on-exit) guarded by an atomic single-caller lock (`ERR_BUSY`). src/ipc.rs provides a fixed pool of 8 bounded IPC channel pairs with FIFO backpressure, handle transfer move semantics, cancellation and peer-close reporting. The [versioned ABI](SDK.md) allows returning calls for clock, memory, descriptor, handle and IPC operations. Call 1 exits, returning a length in RDX. Kernel output is validated and limited to 96 bytes. The application cannot choose a kernel output pointer.

The runner is synchronous and single-caller. A timer budget limits user execution. Page faults, divide errors, invalid opcodes and general protection faults from user mode stop that invocation. Unhandled exceptions can still halt the system. Only bundled images are trusted. Uninstallation unmaps the app from the launcher and wipes its reserved arena. Snapshots store installed binaries. On remount, the kernel compares the bytes with the release catalog and enables matching built-in images. There is no arbitrary executable loader, signing service, dependency resolver or online store. The desktop components still run in kernel mode.

## File durability

src/block.rs recognizes only virtio block at PCI 00:06.0, with the expected legacy device, dedicated serial, 2048-sector capacity, flush feature and sector-zero marker. The launcher supplies the device through a project-local regular file. One request can be outstanding. DMA pages remain reserved after errors. The transport follows the legacy split queue layout of the [OASIS virtio specification](https://docs.oasis-open.org/virtio/virtio/v1.2/virtio-v1.2.html).

src/storage.rs writes the inactive 23,040-byte body, flushes it, then writes and flushes a commit sector. Headers start at LBAs 8 and 56. Recovery checks generation, parity, CRC32, bounded field lengths and encoded document contents. The newest valid generation wins. If neither is valid and metadata is damaged, saving is disabled. This ordering draws on the durability principle in the [Linux ext4 journal documentation](https://www.kernel.org/doc/html/latest/filesystems/ext4/journal.html). Luma uses alternating full snapshots and does not implement ext4. CRC detects accidental damage only. Disk failures, partial sector writes and power loss still require broader testing.

The initial volume imports two user guides from a read-only FAT12 root. There are no seeded user projects or demo clips. Slash-separated names are flat keys. Compression encodes repeated text using an 8-bit backward distance with checked expansion. A compressed payload can be shorter, but file slots and full snapshot transfers remain fixed. The read-only attribute is user-toggleable and is not an access control boundary.

## Desktop

A bounded PS/2 poll loop feeds the native compositor. It draws into a 3 MiB canvas and presents to a 1024 by 768 GOP surface. Pointer and timer updates can use small rectangles. Other changes can repaint the whole scene. The Player parses current document bytes into bounded monochrome PBM frames. Motion uses elapsed PIT ticks. Rendering is software only.

## Compatibility investigation

The [Microsoft PE reference](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format) describes a container used for several platform ABIs. The loader handles only the fixed subset above. Ordinary Windows programs also require imports, relocations, TLS, exception handling, DLL loading and Win32 services. A practical first Linux target would be a static ELF64 command with a tiny tested syscall subset. Dynamic ELF execution adds an interpreter and loader conventions documented by the [Linux userspace API](https://docs.kernel.org/userspace-api/ELF.html). Neither Windows nor Linux applications can run directly today. Keep third-party binaries disabled until sandboxing, resource accounting and exception coverage are established.
