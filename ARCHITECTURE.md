# Luma architecture

## Boot and ownership

The ISO contains a UEFI El Torito catalog pointing to a FAT16 image and EFI/BOOT/BOOTX64.EFI. build.py writes those structures directly. verify.py follows the path and allocation chain, compares every payload byte and checks the PE architecture and subsystem. EDK II loads the relocatable image. Luma has no Linux, BSD or third-party kernel beneath it.

src/hal.rs locates GOP, queries supported modes and requests 1024 by 768. It captures the memory map and retries ExitBootServices after a stale key. No firmware calls follow successful exit. It retains the boot stack, installs its own CR3, GDT, TSS and IDT, remaps the PIC, unmasks only IRQ0 and programs a nominal 100 Hz PIT. Exceptions select IST1, a separate 16 KiB emergency stack. Page faults report the fault address, error code and instruction pointer before halting. Other unexpected interrupts print an exclamation mark to QEMU port E9 and halt. A Rust panic prints PANIC and halts.

## Memory and isolation

The largest suitable conventional extent below 4 GiB supplies a zeroing bump allocator. There is no free operation. It allocates the worker stack, guard, split page tables and 3 MiB canvas. The address space is supervisor-only and identity mapped over the low 4 GiB. src/vm.rs splits selected 2 MiB mappings into 4 KiB pages, unmaps page zero and the worker guard, enables NX and CR0.WP, and derives section access from the trusted linked PE image. Other mappings default to writable and non-executable. These checks do not isolate apps from each other. The loader, MMIO mapping, interrupt frames and port I/O are trusted unsafe boundaries.

## Scheduling and networking

src/task.rs saves 15 general registers and FXSAVE state around a Win64 ABI scheduler call. The timer can preempt the desktop to dispatch a pending loopback job. The worker uses a 64 KiB stack and yields via software interrupt 129. The desktop executes HLT while waiting. Two fixed slots share an address space. Atomics carry request, completion and reply counts. src/net.rs builds fixed-size IPv4 ICMP requests and checks header and payload checksums before replying. Startup exercises a corrupt packet and a valid round trip. No packet ever leaves the VM.

## Desktop and storage

src/input.rs drains a bounded number of i8042 bytes per pass. Key events and relative three-byte mouse packets drive src/desk.rs. A z-order array and two desks control visibility. src/gfx.rs rasterizes text masks, icons and rounded regions into a software canvas, then copies visible rows to GOP memory. Pointer-only movement restores a small rectangle. The elapsed time display has its own update region. Other changes can redraw the full scene. Window shadows skip covered pixels. Playback uses elapsed timer ticks to select a frame and can drop frames under load.

seed.py creates a 64 KiB FAT12 volume with fragmented file chains. src/fat.rs imports root text entries through checked slices into eight fixed document slots. Each holds 24 ASCII name bytes and 2048 content bytes. The boot FAT16 volume is read by firmware. There is no kernel disk writer. Terminal output has a 512-byte cap and a smaller visible viewport. The player supports one specific header and fixed monochrome Y4M frames at 144 by 80, 20 fps. The image is tinted and scaled to 3x.

## Compatibility direction

The current native interface consists of statically linked Rust modules. The next useful boundary is a small userspace ABI for handles, events, storage and shared display surfaces. A constrained WebAssembly interpreter could then host portable tools without native binary translation. A POSIX subset would require descriptors, process lifecycle, signals and a stable executable loader. Win32 and macOS application support would additionally require extensive API and UI compatibility work. None of these runtimes ship today.
