# Luma native SDK 0.3

This is a restricted development interface. The native process ABI is version 1. It is specific to Luma. There is no promise of binary compatibility with later versions. Applications are compiled for x86-64 using the Rust UEFI toolchain solely to obtain the freestanding Win64 calling convention, COFF and rust-lld. Programs do not invoke firmware, Windows or Linux APIs.

## Build a command

The complete small example is [Word Count](apps/words.rs). The [SDK return calls](apps/services.rs) and [ABI helpers](apps/abi.rs) contain all of its runtime dependencies. Use `python -B build.py isolation` and `python -B vm.py isolation` for a separate disposable test ISO. Changes to [the probe](apps/probe.rs) only affect that image. Preserve its existing checks and final OK reply for the harness. Do not launch the generated PE files on the host.

The PE builder in build.py passes a native subsystem, a fixed image base, no default imports and an explicit app_entry. The loader checks section alignment, section bounds, executable entry point and import table. User-writable sections are rejected. Packages are capped at 3,072 bytes each by the current snapshot layout. Adding third-party programs requires an expanded catalog, authentication, ABI negotiation and a redesigned loader. Only in-tree binaries should run.

## Entry and address space

- The kernel calls a nonreturning app_entry at CPL 3 with a separate page-table root. No process receives firmware services or direct device handles.
- Code and constants begin above 0x100000000. The calculator has a read-only argument page at 0x100100000. Word Count and the syscall probe do not map that page.
- The writable, non-executable 4 KiB reply page lives at 0x100101000. The kernel copies a selected document snapshot to an internal input buffer before launch. Descriptor 3 grants read access to that snapshot only. There is no path lookup in userspace.
- The mapping window occupies 16 pages beginning at 0x100120000. The stack occupies the final 32 KiB below 0x100200000. Separate program invocations do not share private mappings.
- RIP, CS, flags, RSP and SS transition via IRETQ. The kernel uses a per-boot-CPU trap stack. The calling thread is synchronous. The second CPU never enters the process runner.

## Calling convention

Use INT 0x80. RAX selects the operation. RDX, R8 and R9 are arguments A, B and C. RAX contains the signed result. This convention is unrelated to the Linux i386 INT 0x80 ABI. Returning calls preserve the general registers other than RAX. The interrupt path saves and restores the FXSAVE area. No AVX state support is promised.

| RAX | Operation | A | B | C | Successful result |
|---|---|---|---|---|---|
| 1 | Exit and reply | Reply byte count | — | — | Does not return. Up to 96 ASCII bytes displayed. |
| 2 | ABI version | — | — | — | 1 |
| 3 | Monotonic ticks | — | — | — | Tick count at nominal 100 Hz |
| 4 | Read at offset | 3 | Byte offset | Count up to 4096 | Bytes copied to reply page, 0 at EOF |
| 5 | Close | 3 | — | — | 0. Future reads fail. |
| 6 | Map anonymous pages | Ignored | Page count | Protection | First available aligned address |
| 7 | Protect | Base address | Page count | Protection | 0 |
| 8 | Unmap | Base address | Page count | 0 | 0 |
| 9 | Input length | 3 | — | — | Byte count |

Protection 0 means inaccessible, 1 means read-only and 2 means read/write. All anonymous pages remain non-executable. Lengths are in 4 KiB pages, from 1 to 16. No caller-chosen kernel pointer is accepted. Unmap invalidates the local translation and wipes backing data. Invocation teardown clears outstanding allocations after switching back to the kernel root. Reserved backing pages remain in the application's fixed arena.

Returned errors include -1 for no active context, -9 for an invalid or closed descriptor, -12 for an exhausted mapping window, -22 for invalid parameters and -38 for unknown operations. Call 1 with an excessive length terminates the invocation with an error.

## Scope of the tests

The diagnostic build repeats the ABI probe 32 times, reusing the same reserved process arena. It checks partial reads, end of file, duplicate close, read after close, unknown calls, mapping exhaustion, alignment, page protection transitions, zeroing and reallocation. Later tests stop invalid instruction fetches and execute both normal commands. This exercises ordinary success and failure paths. It does not certify safe execution of arbitrary applications or all processor exception vectors. A public GUI toolkit, processes with children, file writes, sockets and a general event loop are missing.
