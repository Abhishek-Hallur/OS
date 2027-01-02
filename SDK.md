# Luma native SDK 0.3

This is a restricted development interface. The native process ABI is version 1. It is specific to Luma. There is no promise of binary compatibility with later versions. Applications are compiled for x86-64 using the Rust UEFI toolchain solely to obtain the freestanding Win64 calling convention, COFF and rust-lld. Programs do not invoke firmware, Windows or Linux APIs.

## Bundled desktop clients

The eleven executables in [apps/gui_apps](apps/gui_apps) implement [GuiApp](apps/gui_sdk/mod.rs). Each event gets a fresh process and a bounded snapshot. Persistent state belongs to the kernel between invocations. Clients send intents over the display protocol. The kernel validates the client and intent before updating desktop state.

The Files snapshot keeps the physical file slot as its identity. The former padding field `display_row` is one-based on the visible page and zero for hidden entries. The snapshot also uses three former padding bytes for `file_sort` (column 1–3 and descending flag 4), `file_page` and `file_pages`. These fields do not change the on-disk layout. A Files client must use slot indices when dispatching selection and drag operations.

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
| 10 | Create IPC channel pair | Rights A (0=default) | Rights B (0=default) | 0 | Packed `(handle_b << 24) \| handle_a` |
| 11 | IPC send | Channel handle | Payload length (<=128) | Transfer handle (0=none) | Bytes sent |
| 12 | IPC receive | Channel handle | Max bytes (<=128) | Timeout ticks | Packed `(xfer_handle << 16) \| bytes` |
| 13 | IPC cancel | Channel handle | — | — | 0 (marks next wait `-125`) |
| 14 | Handle rights | Handle | — | — | Current rights bitmask |
| 15 | Handle attenuate | Handle | New rights mask | 0 | 0 (must be subset of current rights) |

Protection 0 means inaccessible, 1 means read-only and 2 means read/write. All anonymous pages remain non-executable. Lengths are in 4 KiB pages, from 1 to 16. No caller-chosen kernel pointer is accepted. Unmap invalidates the local translation and wipes backing data. Invocation teardown clears outstanding allocations and closes all close-on-exit handles (notifying IPC peers) after switching back to the kernel root. Reserved backing pages remain in the application's fixed arena.

Handles use generation-checked slots inside a per-task bounded table (16 slots per task, 4 task slots). Descriptor 3 remains the pre-opened read-only document snapshot for `wc`. Rights bits are `RIGHT_READ` (`1`), `RIGHT_WRITE` (`2`), `RIGHT_STAT` (`4`), `RIGHT_CLOSE` (`8`), `RIGHT_IPC_SEND` (`16`), `RIGHT_IPC_RECV` (`32`), and `RIGHT_TRANSFER` (`64`). Attenuation can only narrow rights. Moving a handle via `ipc_send` removes it from the sender's table (invalidating the old generation) and installs it on the receiver side upon `ipc_recv`.

The bounded IPC pool supports up to 8 channel pairs, 4 queued messages per endpoint, and up to 128 bytes per message copied via the reply/IO page at `0x100101000`. An empty non-blocking `ipc_recv` (`timeout_ticks == 0`) returns `-11`. A non-zero `timeout_ticks` (capped at 50 ticks / nominal 500 ms) performs an interruptible bounded wait (`sti; hlt`) that wakes on PIT ticks, message arrival, cancellation or peer close, restores the caller's interrupt flag on return, and returns `-110` if the deadline expires.

Returned errors include `-1` for no active context, `-9` for an invalid, closed or stale handle, `-11` for a full send queue or empty non-blocking receive, `-12` for an exhausted mapping window or channel pool, `-13` for missing rights or attempted escalation, `-16` for a busy single-caller runner, `-22` for invalid parameters, `-32` for a closed IPC peer, `-38` for unknown operations, `-110` for a timed-out bounded wait, and `-125` for a cancelled wait. Call 1 with an excessive length terminates the invocation with an error.

## Scope of the tests

The diagnostic build runs kernel IPC unit checks (`IPC_OK`) covering two independent task contexts, handle generation, rights attenuation, FIFO backpressure, transfer move semantics, cancellation, peer-close reporting, bounded wait timeout, fault/exit cleanup and the single-caller re-entry guard. It then repeats the ring-3 ABI probe 32 times, reusing the same reserved process arena. It checks partial reads, end of file, duplicate close, read after close, unknown calls, mapping exhaustion, alignment, page protection transitions, zeroing, reallocation, IPC channels, handle transfer and close-on-exit. Later tests stop invalid instruction fetches and execute both normal commands. This exercises ordinary success and failure paths. It does not certify safe execution of arbitrary applications or all processor exception vectors. A public GUI toolkit, processes with children, concurrent user dispatch, file writes, sockets and a general event loop are missing.
