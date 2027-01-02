# Luma OS 0.3 — handoff to the next model

The project is unfinished. The user wants a practical, reliable, lightweight desktop OS with its own kernel, genuine applications and a refined original interface. A boot screen or visual imitation is insufficient. Use the existing repository [Abhishek-Hallur/OS](https://github.com/Abhishek-Hallur/OS), branch `main`. This file is a resumption record. It does not start another model or schedule development automatically.

## Checkpoint policy

Update this file after every completed task and at project completion, before reporting success, regardless of remaining credits. Record deliverables, verification and remaining limitations. Mark the project complete only when no required tasks remain.

Completed the handoff policy update in the user-level Codex instructions and this file. This documentation change does not change the OS release status.

Update this file at meaningful milestones, before long operations, immediately on a low-credit or execution-limit warning, and before handing off unfinished work. Save early even when remaining usage is unknown. Preserve concurrent work and distinguish local changes from the last verified release.

## Shell continuation after app restart

Low-credit checkpoint. Code through 82dbe83 pushed to review. Local python -B scale_test.py --local passed UI_SCALE 100,200,100 on QEMU. python -B verify.py passed ISO SHA256 9f929228e892c3ca5ca961f866f90f828805bbe4b53f2c4dd6a9f0ea34670e84. Local file_preview_test.py passed sorting, paging, CSV, PSV, Markdown and PBM. No code edits outstanding. Main remains at 347e042 pending hosted validation of 82dbe83. Check newest review run and fix any failures before fast-forwarding main. Runs 11/12 used obsolete scale coordinates. Preserve the saved VirtualBox session.

[Hosted run 13](https://github.com/Abhishek-Hallur/OS/actions/runs/53248378578) was pending at handoff. Confirm success, verify git diff 82dbe83 HEAD only changes CONTEXT.md and confirm remote ancestry before git push origin main. Local ISO is out/Luma-0.3.iso. The scale test now clicks (597,762) at 200%. See out/shell-scale-result.log. Earlier progress notes below are historical.

Low budget at 13%. Hosted run 53246407711 failed scale_test.py after validate.py passed. Investigate the scale check before main. Changes on review preserved.

Run 53246407711 passed the hosted build and full validate.py at 85863c7. Display and pointer checks remain in progress. Run 53247057695 covers the later sorting commit. The saved VM still uses its earlier ISO and must not be reset.

Budget checkpoint at 25% primary remaining. 44f0b35 is pushed on review, local main ahead of origin/main by two source commits. Only this handoff is pending locally. Check GitHub Actions run 53247057695 for the latest build, then normal fast-forward push if green. Current local ISO has passed the file preview and paging test. Hosted tests take several minutes.

Latest review head 44f0b35. [Run 53247057695](https://github.com/Abhishek-Hallur/OS/actions/runs/53247057695) queued behind [shell checks](https://github.com/Abhishek-Hallur/OS/actions/runs/53246407711). Verify both results before updating main. The previous main run passed. No local stress tests or changes to the saved VirtualBox VM.

Files sorting and paging built locally. SHA256 `9f929228e892c3ca5ca961f866f90f828805bbe4b53f2c4dd6a9f0ea34670e84`. python -B file_preview_test.py passed on a disposable QEMU guest. The test sorts by header and keys, opens the correct PBM in Player after reordering, resizes to three rows, wraps to the last file and checks the selection stripe. No change to disk format. Hosted results pending.

85863c7 pushed to review, hosted workflow 53246407711. All 13 pointer checks also passed on the second local build. Next address the Files ordering and inaccessible rows in short windows. Preserve document indices, drag targets and storage format.

Second local build verified, SHA256 `565243c7a8185333dabd5c84ab36bec9e55e3c8ef7dcdbca62dec3aa9cc20804`. palette_test.py passed default Night, launcher typing into Search, opening Writer and switching themes in QEMU. Captured reports/launcher.png and reports/night-desktop.png. Hosted acceptance pending. The previous checksum belongs to the older Night build.

First local shell build verified with verify.py and 13/13 pointer checks via python -B click_suite.py --local, including right-side caption buttons and active taskbar minimize/restore. Files uses an adaptive command bar and details columns. Still local. Next correct high-DPI icon bounds, add keyboard access to the launcher, rebuild and run hosted acceptance.

Resumed clean main 347e042. No running local VM. Continue the Windows-inspired shell with functional window controls, taskbar and synchronized input tests. Keep the saved VirtualBox session untouched. Validate with bounded offline QEMU and hosted checks before merging.

## Verified Night desktop and kernel integration

Completed the review and color update. Verified GitHub main fast-forwarded from e535859 to 3e8fa2b, identical to the tested review head. No pending source changes. The overall OS project remains unfinished.

All resumed work through 3e8fa2b passed [hosted VM checks](https://github.com/Abhishek-Hallur/OS/actions/runs/53183357421). [Artifact](https://github.com/Abhishek-Hallur/OS/actions/runs/53183357421/artifacts/18419927105). Local out/Luma-0.3.iso and hosted ISO both SHA256 `515718e6c2164167a028cf1bd19b2123c623dc1531b91ef25dd7c299ebe2bcee`. Verified fresh dark default, theme switching, file previews and PBM routing, keyboard and button paste, all 11 GUI clients, SMP, ELF, storage and display gates. Screenshot in reports/night-desktop.png. The public handoff and README change only documentation after this revision.

Keep the saved VirtualBox VM on its original image. The new build was tested in QEMU only. The desktop uses synchronous per-event GUI programs, eight 2048-byte documents, and the original dock, top bar and window controls. No Windows app compatibility, Chromium or production release. Before further development check git status and the newest main run. See BUGS.md and AUDIT.md for open items. Do not infer a request to replace the shell from a question about its appearance.

## Earlier notes from the Antigravity integration (superseded)

Hosted validation passed at 0a7e1a2 (run 53181408731). Dark palette candidate 3e8fa2b is running in 53183357421. The user requested a color change and an explanation of remaining visual differences. No shell layout redesign yet.

Latest checkpoint at 3e8fa2b on review, with 21% primary usage remaining at last check. [Run 53183357421](https://github.com/Abhishek-Hallur/OS/actions/runs/53183357421) superseded pending run 53183197345. Main still at e535859. The user asked why the new colors still feel unlike Windows. Inspect the actual screenshot, distinguish layout and interaction from palette, and keep existing controls functional.

Click suite now finds the three focused window controls instead of assuming a white background. All 12 QEMU pointer checks passed locally on the Night image, including 200% maximize and restore. This is a test-only change after e030afa. Check the newest review run, since a newer push can supersede a pending workflow.

Latest review push e030afa includes all Night work and regression tests. Track [hosted run 53183197345](https://github.com/Abhishek-Hallur/OS/actions/runs/53183197345). Validate the exact head before fast-forwarding main. The older notes below describe intermediate states.

Night desktop parity passed locally on the regular ISO. All 11 apps raised, keyboard and Terminal toolbar paste matched typed text, and snap, resize, drag-and-drop and damage assertions passed. The full hosted workflow is the remaining gate for main. An initial constant typo in Alerts was fixed, and build.py no longer misdiagnoses arbitrary compilation errors as offline cache misses.

Night build passed UEFI verification. Local out/Luma-0.3.iso SHA256 `515718e6c2164167a028cf1bd19b2123c623dc1531b91ef25dd7c299ebe2bcee`. palette_test.py booted QEMU, confirmed default charcoal Files, switched to Daylight and restored Night. Inspected out/night-desktop.png and out/night-settings.png. The saved VirtualBox VM is still on its original image. Next run desktop parity on the new build and publish the review checkpoint.

Priority change per user. Windows-inspired charcoal and blue Night is now the default for new volumes. Existing saved preferences remain intact. Shared palette in apps/gui_sdk/palette.rs, shared clipboard button geometry in toolbar.rs. Uncommitted and awaiting new build. Earlier candidate 4cb678a fully passed run 53180342169. Preview regression commit ebb5c42 is local.

Extended file_preview_test.py passed again on the same ISO. Equivalent PSV and CSV tables were pixel-identical inside the preview, and a Markdown heading differed from the same source renamed to plain text. Added this regression to validate.py. No new guest code since 0a7e1a2.

Local build at 0a7e1a2 verified by verify.py, ISO SHA256 `49d88d9758dc2984c83ccf36a76f71da74bf7f5857087f137dc52e8c4e8fa94f`. New file_preview_test.py passed on a single-CPU, 192 MiB offline QEMU VM with disposable disk. CSV and plain previews differed by 25.58% of the inspected pixels. Player opened a valid PBM and Writer opened an incomplete one. Capture in ignored out/preview-csv.png. No physical hardware tests.

Run 53180342169 on 4cb678a passed hosted build and validate.py (including SMP, ELF, FsV2, desktop parity, storage, networking and Writer). Separate display checks still pending. 0a7e1a2 queued. Do not transfer passing results to later revisions.

0a7e1a2 pushed to review. The follow-up passed an offline single-job Cargo check with user_probe using the existing Cargo cache. New GUI loader rollback probe, clipboard checks, PBM default opening and Files previews await run 53181408731. GitHub main remains e535859 until acceptance. No host installation or changes to saved VM.

Candidate 4cb678a pushed to review. Hosted run 53180342169 built the media and started acceptance. Local follow-up adds CSV and pipe-delimited table previews, Markdown headings (tabs unsupported by current text storage), GUI allocation rollback and clipboard checks. All three preview unit tests passed and app_files compiled. The follow-up kernel needs a new build. Keep the saved VirtualBox session untouched.

First checkpoint after repairs. Earlier out/check-03.log ended at child wait assertion 77. Fixed premature reaping, separated PID and status checks, forced a real child fault load. Single-job isolation build succeeded. elf_posix_test.py --smp 1 and --smp 2 passed on that intermediate binary (out/resume-elf.log, out/resume-smp.log). This is a freestanding Rust ELF probe, not a linked musl program. Remaining edits to SMP, FsV2, GUI and probes require a clean CI build and VM acceptance.

Uncommitted work over e535859 includes new GUI SDK and 11 app files replacing shared GUI sources, compositor, process/SMP, ELF/Linux ABI, storage and four Python tests. Preserve all changes. Build, VM boot and new tests unverified. Audit build wiring first, use hosted VM checks, no stress testing or disturbance of saved VirtualBox VM.

## VirtualBox boot request

Stop request complete. VirtualBox reported Luma-20270101-185715 already saved and no running VMs. Resume the existing VM to recover the saved session.

Boot completed in VirtualBox 7.2.24. VM Luma-20270101-185715 registered with the open Manager under out/vbox-luma, left running with 1 vCPU capped at 35%, 256 MiB RAM, no network or writable guest disk. EFI loaded luma_kernel.efi around 19 seconds. Verified 1920x1080 desktop and Files in out/vbox-luma/desktop.png after the early capture. RAM-only changes are volatile. Input and persistence untested. Reuse existing VM. Earlier installer notes below are historical.

At e535859 VirtualBox was absent. User authorized official installer and required driver only. Oracle 7.2.24 Windows installer under ignored out/vbox-luma passed Oracle SHA256 and Windows signature verification. Local out/Luma-0.3.iso passed python -B verify.py with SHA256 `3c2c3644293bfa99d5d25560725ed6da46dd9bcccd869ef7fc62b838bee52de5`, distinct from CI. Pending isolated EFI VM boot with limited resources and no networking, passthrough or shared folders.

Automatic policy blocked launching the elevated installer before execution. VirtualBox still absent. No VM booted. User must install Oracle VirtualBox core manually. Then run `pwsh -NoProfile -File out/vbox-luma/Boot-Luma.ps1` and inspect the captured PNG for the desktop. The local launcher passed syntax parsing only. It uses a hash-checked ISO copy, 1 vCPU capped at 35%, 256 MiB and no writable guest disk. All preparation files are ignored and local only.

## Integration completed on main

GitHub main advanced from 34cd1e0 to 13e05ea by fast-forward. Verified both remote heads at that revision before this documentation update. All eight incoming commits through 5288f24 and 28 archived reports in 97f71fa are preserved. The review fixes cover GUI permissions, Writer history, Cargo setup and partial Linux ABI behavior.

[Hosted VM checks](https://github.com/Abhishek-Hallur/OS/actions/runs/53140239459) passed on 13e05ea including boot media, isolation, storage, desktop, SMP, networking, Writer, benchmarks, display and pointer input. [Build archive](https://github.com/Abhishek-Hallur/OS/actions/runs/53140239459/artifacts/18401439429) contains the ISO with SHA256 `6be45e59e4e7f98d40a8545aba7572f4e5f9399d7918f1ddbea178dd268ddc9d`. Older checked-in reports describe earlier runs.

Review and merge are complete. The OS remains VM-only. No local stress tests, physical hardware or VirtualBox validation in this review. Next check the main workflow for the same source revision before relying on its separate package. See AUDIT.md for remaining production gaps.

## Earlier integration review after 5288f24

The first candidate failed vm.py isolation. Its new intent mapping assumed adjacent app IDs, overlooking the read-only Monitor slot. Explicit per-view entries now cover Alerts, Player, Network and Search. Additional assertions cover this boundary. Desktop test input waits for presentation before issuing another key. Failed acceptance blocks packaging.

The remote [review build](https://github.com/Abhishek-Hallur/OS/actions/runs/53139214332) compiles 7ae101c from a clean checkout. An additional change resets Writer history on implicit document switches after trashing the current file. The end-to-end test attempts an undo on the replacement document. Check the final main run for this additional regression. The sections below record earlier milestones in chronological context.

Preserved eight local commits including the latest ring-3 GUI and Writer updates. The 28 report changes found alongside this tree are earlier local observations. Their digest 6f31f7ad does not match the later local ISO 3c2c3644. Use commit-specific hosted results for acceptance. Review changes pin Cargo to the selected compiler, isolate downloads, restrict GUI snapshots and intent dispatch, reject unsupported ELF protection modes and avoid synthetic time and futex results. Writer verification checks two generations after undo and redo. Keep testing on the remote runner. Do not run heavy jobs on the laptop.

## Team integration after 2cc4069

### Latest verified local checkpoint (Milestone 4 — CI, Docs, Dead-Code Cleanliness & Licensing Audit, unpushed on `main` over M3b)
- **Dead-code warning cleanup (`src/media.rs`):** Added `#[allow(dead_code)]` on unused `Bitmaps::draw` and `Bitmaps::paint` (since ring-3 `apps/gui_apps` now renders `Player` and `Files` previews), achieving **0 compiler warnings** across kernel and app builds.
- **Validation & CI coverage (`validate.py`, `.github/workflows/guest.yml`):**
  - Wired bounded `net_test.py` (`90s`) and `writer_e2e_test.py` (`120s`) runs into `validate.py`.
  - Added `'Cargo.toml'`, `'Cargo.lock'`, `'.cargo/**'`, `'apps/**/Cargo.toml'`, and `'apps/**/Cargo.lock'` to `on.push.paths` and `on.pull_request.paths` in `.github/workflows/guest.yml` (which runs `validate.py`), and archived `Cargo.lock` and `apps/Cargo.lock` alongside `assets/OFL.txt` and `rust-std` licenses in `out/verified/`.
- **Documentation & licensing/crypto audit (`AUDIT.md`, `BUGS.md`, `ARCHITECTURE.md`, `PROGRESS.md`, `CONTEXT.md`):**
  - Replaced outdated pre-M3b descriptions of in-kernel Writer/GUI views with the verified M3b architecture: all 11 built-in desktop GUI apps (`Files`, `Writer`, `Terminal`, `Settings`, `Tasks`, `Software`, `Monitor`, `Alerts`, `Player`, `Network`, `Search`), including **Writer UI**, execute in ring 3 (`out/gui_apps.exe`) over `src/display_proto.rs` (`GUI_CRASH_SAFE`, `WRITER_CRASH_SAFE`), while `K02`/`K03` general multi-CPU ring-3 scheduling, arbitrary third-party/dynamic ELF GUI apps, external internet routing, and browser (`B01`) remain open.
  - Updated `N01` / networking status to reflect `virtio-net` + `smoltcp` offline DHCPv4/ARP/UDP/TCP (`net_test.py`) with external internet routing disabled/unsupported.
  - **Adopted Cargo crates (`Cargo.lock`, all verified permissive OSI-approved licenses) & zero custom crypto:**
    - `fontdue 0.9.5` (`MIT OR Apache-2.0 OR Zlib`), `tiny-skia 0.11.4` (`BSD-3-Clause`), `libm 0.2.16` (`MIT`), `hashbrown 0.15.5` (`MIT OR Apache-2.0`), `linked_list_allocator 0.10.6` (`Apache-2.0/MIT`), `starry-fatfs 0.4.1-preview.2` (`MIT`), `sha2 0.10.9` (`MIT OR Apache-2.0`), `hmac 0.12.1` (`MIT OR Apache-2.0`), `aes-gcm 0.10.3` (`Apache-2.0 OR MIT`), `chacha20poly1305 0.10.1` (`Apache-2.0 OR MIT`), `ed25519-dalek 2.2.0` (`BSD-3-Clause`), `x25519-dalek 2.0.1` (`BSD-3-Clause`), `rustls 0.23.49` (`Apache-2.0 OR ISC OR MIT`), `rustls-pki-types 1.16.0` (`MIT OR Apache-2.0`), `rustls-webpki 0.103.17` (`ISC`), `smoltcp 0.12.0` (`0BSD`), `zeroize 1.9.2` (`Apache-2.0 OR MIT`), `subtle 2.6.1` (`BSD-3-Clause`), plus `assets/Manrope.ttf` (`OFL-1.1`).
    - Confirmed zero custom cryptographic implementations (`src/crypto.rs` relies strictly on the `RustCrypto`, `dalek`, and `rustls` crates above, conditioning `RDTSC`/PIT/CPUID-guarded `RDRAND` entropy via `sha2::Sha256`), zero GPL/AGPL/proprietary dependencies (`apps/Cargo.lock` has zero external crates), and safe GitHub publication.

### Latest verified local checkpoint (Milestone 3b — Full Ring-3 GUI App Migration over `src/display_proto.rs` including Writer UI, unpushed on `main` over M3a)
- **Ring-3 GUI applications (`apps/gui_apps/{main.rs, proto.rs, gfx.rs, apps.rs}`, `apps/Cargo.toml`, `build.py`):**
  - Migrated all 11 built-in desktop GUI apps (`0=Files`, `1=Writer`, `2=Terminal`, `3=Settings`, `4=Tasks`, `5=Software`, `6=Monitor`, `7=Alerts`, `8=Player`, `9=Network`, `10=Search`)—including **Writer UI**—out of the kernel into a standalone CPL-3 PE32+ binary `out/gui_apps.exe` (`51,712` bytes, `13` section pages `<= 93`, zero writable `.data`/`.bss` sections; `calc.exe` = `3,072` B, `words.exe` = `3,072` B).
  - `gui_apps.exe` allocates `GuiSnapshot` (`~18 KiB <= 32 KiB`) on its ring-3 user heap (`op 6`), reads it via capability descriptor 3 (`services::read_at`), reads the kernel-populated read-only `fontdue` glyph atlas (`GlyphEntry` + packed alpha) mapped at `0x1_00A0_0000` (`pd[5]`), renders the client area `(0..win_w, 0..win_h - TITLE_H)` into its RW NX surface mapped at `0x1_0020_0000..0x1_00A0_0000` (`pd[1..5]`), emits `CreateSurface`, `CommitDamage`, and `OP_APP_INTENT` (`1..=18`) over `src/display_proto.rs` / `INT 0x80` `ipc_send`, and exits `0`.
  - Ring-3 `Network` UI displays both Loopback toggle/echo replies AND `virtio-net`/`smoltcp` status, MAC, IP, gateway, DNS, and TX/RX packet counters when attached.
- **Kernel compositor boundary, `SurfacePool`, IPC & shared glyph atlas (`src/desk.rs`, `src/desk/files.rs`, `src/desk/panels.rs`, `src/gfx.rs`, `src/ipc.rs`, `src/services.rs`, `src/process.rs`, `src/main.rs`, `src/display_proto.rs`):**
  - Kernel retains ONLY wallpaper, top bar (`chrome`), floating dock, panels (`Menu`, `Quick Controls`, `Window Overview`), window frames/shadows/titlebars/traffic-light controls/snapping/dragging, pointer, `Storage` durability, and validated `OP_APP_INTENT` application (keeping `Esc` closing `Files` only when `mode == 0`, locked-file `Alerts` enforcement without `EDIT`/`COMMIT`, and `writer.exe` CPL-3 edit engine).
  - Added `src/gfx.rs` `export_glyph_atlas` / `glyph_atlas` (`128`-page `fontdue` atlas for active `scale_pct` bucket) and `Canvas::blit_client_surface` using `aa_cov` for `r = 18` rounded bottom corners.
  - Expanded `src/ipc.rs` (`MAX_CHANNELS = 16`, `QUEUE_CAP = 8`, matched in `apps/probe.rs`) and `src/services.rs` (`MAX_TASKS = 16`, single shared `32 KiB` `GUI_SNAP` buffer + `begin_gui` pre-opened `(kernel_ep, app_ep)` pair).
  - Added `ARENA[3]` (`144` pages), `enter_gui_user` (`100` ticks = `1000 ms`), bounded `SurfacePool` (`1800` pages `< 128 MiB` / `3600` pages `>= 128 MiB`, 4-slot LRU eviction with on-demand `Paint` fallback for `> 4` open/maximized windows), and independent `GUI_HEALTH: [AppHealth; 11]`.
  - Enforced strict crash containment: any ring-3 GUI fault/non-zero exit discards all pending `OP_APP_INTENT` messages and surface updates, wipes IO/surface scratch, closes handles, increments `GUI_HEALTH[app_id]`, pushes a plain-English notice to `Alerts`, leaves saved files & other windows intact, and recovers on the next interaction.
- **`isolation` crash probes (`src/process.rs`, `vm.py`):**
  - Kept `writer.exe` crash test and added deliberate `#PF` (`EVENT_FAULT_PROBE` emitting an intent before faulting) crash-containment & recovery probes for both **Writer UI** (`app_id=1`) -> **`WRITER_CRASH_SAFE`** and **`Files`** (`app_id=0`) -> **`GUI_CRASH_SAFE`**.
- **Verified M3b gates (all exit `0`, sequential on final build, `out/session.lfs` preserved):**
  - `build.py` (`EFI 4,078,080`, `ISO 8,437,760`) & `verify.py` (`3c2c3644293bfa99d5d25560725ed6da46dd9bcccd869ef7fc62b838bee52de5`)
  - `build.py isolation` (`EFI 5,142,016`) & `vm.py isolation` (`DISP_PROTO_OK`, `WRITER_CRASH_SAFE`, `GUI_CRASH_SAFE`, `ELF_LOAD_OK`, `ACCESS_OK`, `LINUX_SYSCALLS_OK`, `USER_OK`)
  - `vm.py small test` (`96 MiB`, all 11 windows & glyph ink checks), `vm.py panels`, `click_suite.py --local` (`12/12` PASS including `200%`), `storage_test.py`, `lifecycle_test.py`, `recovery_test.py` (`6/6`), `nvram_test.py`, and `net_test.py`.
- **Remaining scope:** M4 (Writer `Ctrl+Z`/`Ctrl+Y`/`Ctrl+S` keystroke E2E test `writer_e2e_test.py`, `validate.py` + `.github/workflows/guest.yml` CI coverage, and licensing/docs audit).

### Earlier verified local checkpoint (Milestone 3a — Legacy `virtio-net` PCI/Virtqueue Driver + `smoltcp` Offline Networking, unpushed on `main` over M2)
- **`virtio-net` legacy PCI/virtqueue driver (`src/virtio_net.rs`, `src/main.rs`):**
  - Implemented bus-0 PCI scan (`dev 0..32`, `fn 0`) for `0x1AF4:0x1000` (compatible with both `pc` and `q35`), enabling bus master + I/O space (`cmd | 5`), resetting device, setting `ACKNOWLEDGE | DRIVER`, negotiating `VIRTIO_NET_F_MAC` (bit 5) and `VIRTIO_NET_F_STATUS` (bit 16) only (explicitly clearing `MRG_RXBUF` and `VERSION_1` for fixed 10-byte legacy `VirtioNetHdr`), setting up RX queue `0` and TX queue `1` with bounded `16` × 2048-byte DMA buffers (`88 KiB <= 128 KiB` total DMA for `-m 96`), setting `DRIVER_OK`, reading 6-byte MAC (`VIRTIO_NET mac=...`), and enforcing BSP-only PIO (`(__cpuid(1).ebx >> 24) == 0`).
  - Implemented `smoltcp::phy::Device` (`VirtioRxToken` / `VirtioTxToken`, `Medium::Ethernet`, `max_transmission_unit = 1500`) with zero-alias field splitting, immediate RX descriptor re-posting, and ARP-reply tracking.
- **`smoltcp` integration & `-nic none` fallback (`src/net.rs`, `Cargo.toml`):**
  - Added `"socket-dhcpv4"` feature to `smoltcp` in `Cargo.toml` (preserving `Cargo.lock`).
  - Wired `net::init(&mut screen.pool)` on BSP: gracefully falls back to `Loopback` mode under `-nic none` (preserving `CHECKSUM`, `ECHO`, `SMOLTCP_OK`, and `AP1_WORK` on `AP1` with zero `VirtioNet` PIO access from `AP1`).
  - When `VirtioNet` is attached against offline QEMU SLIRP (`-netdev user,id=net0,restrict=on`): completes DHCPv4 (`10.0.2.15/24`, gw `10.0.2.2`, dns `10.0.2.3` -> `NET_DHCP_OK`), resolves ARP neighbor for `10.0.2.2` over real virtqueues (`NET_ARP_OK`), executes real `virtio-net` TCP + UDP wire exchange plus `smoltcp` loopback exchange (`NET_UDP_TCP_OK`), and exposes clean status/MAC/IP/gateway/DNS/packet getters for M3b's `Network` UI (while preserving existing `net` APIs for `src/desk.rs`).
- **Offline QEMU verification (`net_test.py`):**
  - Created `net_test.py` booting `out/Luma-0.3.iso` with disposable `out/test-<uuid>.lfs` volume and `-netdev user,id=net0,restrict=on -device virtio-net-pci,netdev=net0,disable-modern=on,addr=07.0,mac=52:54:00:12:34:56` (zero external network access).
  - Verified **`VIRTIO_NET`**, **`52:54:00:12:34:56`**, **`NET_DHCP_OK`**, **`NET_ARP_OK`**, **`NET_UDP_TCP_OK`**, **`FRAME`**, **`TIMER`**, and zero `PANIC`/`PAGE_FAULT`/`!`.
- **Verified M3a gates (exit `0`):** `build.py` (`EFI 4,016,128`, `ISO 8,437,760`), `verify.py` (`c4f3d7196c4bd8b087b0350506e58603b50f812933b076b1d00859b92f20307f`), `net_test.py`, `vm.py small test` (`96 MiB`), `vm.py smp test` (`2 CPUs`, `AP1_WORK` × 4), `build.py isolation` (`EFI 5,075,968`), `vm.py isolation`.
- **Remaining scope:** M3b (full ring-3 GUI migration over `src/display_proto.rs`; Writer remains **edit engine isolated, UI still in kernel**), and M4 (Writer `Ctrl+Z`/`Ctrl+Y`/`Ctrl+S` keystroke E2E test + CI).

### Earlier verified local checkpoint (Milestone 2 — Ring-3 Static ELF64 Loader, `SYSCALL`/`SYSRET`, `access_ok`, & ~46 `musl` Syscalls, unpushed on `main` over M1)
- **`vmm` expansion (`src/vmm.rs`, `src/main.rs`):** Expanded physical frame allocator capacity dynamically (`2048` frames = 8 MiB on `< 128 MiB` RAM / `-m 96`, `4096` frames = 16 MiB on `>= 128 MiB` RAM), preserving `VMM_INIT`, `VMM_OK`, zero-on-alloc/wipe-on-free, and zero-leak guarantees across full exhaustion.
- **Static ELF64 loader & page-table cloning (`src/elf.rs`, `src/process.rs`):**
  - Retained `elf::parse` (`ELF_OK`) and added `ElfProcess` + `load_elf(data, argv, envp)` cloning shared kernel `TABLES` (`PDPT[0..4]`, `PD`, and kernel-split `PT`) into private `vmm` frames before splitting 2 MiB pages (never mutating `TABLES` in place).
  - Enforced `< 0x2000_0000` overlap checks against `[__ImageBase..image_end]`, `TABLES` + split PTs, `guard`, `IDT`, `GDT`/`TSS`/`EMERGENCY`, `vmm`, `ARENA`, and `trampoline` (rejecting collisions with `Err("kernel overlap")` and zero frame leaks).
  - Mapped strict W^X `PT_LOAD` segments, 32 KiB NX user stack (`0x7fff_ff00_0000..0x7fff_ff00_8000`) with 16-byte-aligned SysV x86-64 `argc`/`argv`/`envp`/`auxv` (`AT_PHDR`, `AT_PHENT`, `AT_PHNUM`, `AT_PAGESZ`, `AT_ENTRY`, `AT_UID`, `AT_EUID`, `AT_GID`, `AT_EGID`, `AT_RANDOM`, `AT_NULL`), and `brk`/`mmap` arenas backed by `vmm::alloc_frame()` with 100% frame reclamation on exit/fault.
- **`SYSCALL`/`SYSRET`, `CpuFrame` stride, & `SWAPGS` safety (`src/segments.rs`, `src/process.rs`, `src/task.rs`):**
  - Expanded `CpuFrame` to `#[repr(C, align(64))]` (64 bytes, adding `syscall_exit`, `user_rsp_scratch`, `fs_base`, `kernel_gs_base`, `syscall_rsp`) and updated all `CPU_FRAMES` indexing in `src/process.rs` (`enter_ring3`, `user_resume`) and `src/task.rs` (`tick`) to `shl rbx, 6`.
  - Initialized `IA32_EFER` (`SCE | NXE`), `IA32_STAR`, `IA32_LSTAR` (`syscall_entry`), and `IA32_FMASK` (`0x4700`), setting `IA32_FS_BASE = 0`, `IA32_GS_BASE = 0`, and `IA32_KERNEL_GS_BASE = &CPU_FRAMES[cpu]` unconditionally on every ring-3 entry and `user_resume`, validating canonical user `RCX` before `sysretq`, and preserving `INT 0x80` PE32+ apps (`calc`, `words`, `writer`, `probe`) and 2-CPU SMP.
- **`access_ok` & ~46 `musl`-targeted Linux syscalls (`src/linux.rs`, `apps/elf_probe/*`, `build.py`, `vm.py`):**
  - Implemented 4-level page-table `access_ok(cr3, ptr, len, write)` (checking `PS` bit 7 before descending at `PDPTE`/`PDE`, requiring `P | U` and `W` when `write == true`, rejecting null/overflow/kernel/non-canonical/unmapped pointers with `-EFAULT`) and page-by-page `read_user_cstr` (`-EFAULT` / `-ENAMETOOLONG`).
  - Implemented 46 Linux x86-64 syscalls (`0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 14, 16, 19, 20, 22, 24, 32, 33, 35, 39, 41, 42, 44, 45, 56, 60, 63, 72, 79, 80, 102, 104, 107, 108, 158, 186, 202, 218, 228, 231, 257, 262, 273, 318`), using `crypto::fill_random` for `getrandom`/`/dev/urandom`, loopback responder on `127.0.0.1:7` for `socket`/`connect`/`sendto`/`recvfrom`, non-deadlocking `futex`, and `-ENOSYS` for unimplemented syscalls.
  - Built genuine static ELF64 `out/elf_probe.elf` (`apps/elf_probe/main.rs` + `linker.ld` compiled offline with `rustc --target x86_64-unknown-none` + `rust-lld -flavor gnu`) and verified **`ELF_LOAD_OK`**, **`ACCESS_OK`**, **`LINUX_SYSCALLS_OK`**, ring-3 `#PF` containment (`-4`), `SYS_EXIT` (`7`), and zero `vmm` frame leaks in `isolation`.
- **Verified M2 gates (exit `0`):** `build.py` (`EFI 3,938,816`, `ISO 8,437,760`), `verify.py` (`87b059704f3a9c34aecd491dcb94902253e67309b2692af73cfdf8670085b26c`), `vm.py small test` (`96 MiB`), `vm.py panels`, `vm.py smp test` (`2 CPUs`), `build.py isolation` (`EFI 5,038,592`), `vm.py isolation`.
- **Remaining scope:** M3a (`virtio-net` + `smoltcp` offline QEMU test), M3b (full ring-3 GUI migration over `src/display_proto.rs`; Writer remains **edit engine isolated, UI still in kernel**), and M4 (Writer `Ctrl+Z`/`Ctrl+Y`/`Ctrl+S` keystroke E2E test + CI).

### Earlier verified local checkpoint (Milestone 1 — Cargo migration & permissive `no_std` crates, unpushed on `main` over `98ae8a3`)
- **Cargo build migration (stable `rustc 1.100.0`, no `-Z build-std`):**
  - Root `Cargo.toml` + `Cargo.lock`, `.cargo/config.toml` (`target = "x86_64-unknown-uefi"`), and separate `apps/Cargo.toml` + `apps/Cargo.lock` (isolating ring-3 PE32+ `/entry:app_entry /subsystem:native /base:0x100000000 /fixed /debug:none` flags from kernel `efi_main`).
  - `build.py` invokes `cargo build --locked` and `cargo rustc --locked` with target-scoped `CARGO_TARGET_X86_64_UNKNOWN_UEFI_RUSTFLAGS` (`--sysroot <abs out/sys>`, `-C link-arg=/timestamp:0`, plus `--cfg user_probe` / `--cfg fault_probe` for `isolation`/`fault`) and `CARGO_TARGET_X86_64_UNKNOWN_UEFI_LINKER`, preserving RSDS GUID scrubbing and binary size limits: `BOOTX64.EFI` = `3,937,792` bytes, `USERTEST.EFI` = `4,978,688` bytes, `FAULT.EFI` = `3,937,792` bytes (all `< 8.29 MiB`), `calc.exe` = `3,072` bytes, `words.exe` = `3,072` bytes, `writer.exe` = `1,536` bytes, `probe.exe` = `3,072` bytes.
- **Kernel heap (`src/alloc.rs`) & crate integrations (all permissive licenses, zero custom cryptography, zero `ring`/`getrandom` OS pull-in):**
  - `src/alloc.rs`: spinlock-guarded (`AtomicBool`) `#[global_allocator]` using `linked_list_allocator 0.10.6` (`Apache-2.0/MIT`), initialized right after `vmm::init` (`1024` pages = 4 MiB on `< 128 MiB` RAM, `2048` pages = 8 MiB on `>= 128 MiB` RAM) with `ALLOC_OOM\n` reporting.
  - `src/gfx.rs`: `fontdue 0.9.5` (`MIT OR Apache-2.0 OR Zlib`, `hashbrown 0.15.5`, `libm 0.2.16` `MIT`) + `tiny-skia 0.11.4` (`BSD-3-Clause`, `no-std-float`), embedding `assets/Manrope.ttf` with a bounded glyph cache (removing pre-baked `out/font*` binary bloat from `BOOTX64.EFI`) and aligning `checks.py::ink()` + `build.py` host `out/font*` axis (`400`) to `fontdue` unhinted rasterization. Verified **`GFX_CRATES_OK`**.
  - `src/fat.rs`: `fatfs` (`starry-fatfs 0.4.1-preview.2`, `MIT`, stable `no_std` + `alloc` fork of `rust-fatfs 0.4`) reading `out/seed.img` (`Welcome.txt`, `Controls.txt`, `FAT12`) and formatting/mounting/verifying an in-memory FAT volume. Verified **`FATFS_OK`**.
  - `src/crypto.rs`: `sha2 0.10.9` (`MIT OR Apache-2.0`), `hmac 0.12.1` (`MIT OR Apache-2.0`), `aes-gcm 0.10.3` (`Apache-2.0 OR MIT`), `chacha20poly1305 0.10.1` (`Apache-2.0 OR MIT`), `ed25519-dalek 2.2.0` (`BSD-3-Clause`), `x25519-dalek 2.0.1` (`BSD-3-Clause`), `rustls 0.23.49` (`Apache-2.0 OR ISC OR MIT`, `tls12` + `custom-provider`), `rustls-pki-types 1.16.0` (`MIT OR Apache-2.0`), `rustls-webpki 0.103.17` (`ISC`) via `UnbufferedClientConnection`/`UnbufferedServerConnection` + explicit `no_std` `CryptoProvider` + hardware/tick-seeded `SecureRandom` (`RDTSC` + PIT + CPUID-guarded `RDRAND` + `sha2`). Verified **`CRYPTO_OK`** (NIST SHA-256 `"abc"`, Ed25519 sign/verify + tamper rejection, full TLS 1.2 handshake + encrypted roundtrip + tamper rejection).
  - `src/net.rs`: `smoltcp 0.12.0` (`0BSD`) over `Loopback` `Device` with TCP + UDP roundtrip, preserving `CHECKSUM`, `ECHO`, and `AP1_WORK`. Verified **`SMOLTCP_OK`**.
- **Verified M1 gates (exit `0`):** `build.py`, `verify.py` (`0d43f9830720d896189383bb8721deba01adaca20313861e32b7049a8c41e076`), `build.py isolation`, `vm.py isolation` (`GFX_CRATES_OK`, `FATFS_OK`, `CRYPTO_OK`, `SMOLTCP_OK` + all existing markers), `vm.py small test` (`96 MiB`), `vm.py panels`, `res_1366_block_test.py` (`1366x768` blocked), `build.py fault` + `vm.py fault`.
- **Remaining scope:** M2 (static ELF64 loader + `access_ok` + `SYSCALL`/`SYSRET` + ~45 `musl` syscalls), M3a (`virtio-net` + `smoltcp` offline QEMU test), M3b (full ring-3 GUI migration over `src/display_proto.rs`; Writer remains **edit engine isolated, UI still in kernel**), and M4 (Writer `Ctrl+Z`/`Ctrl+Y`/`Ctrl+S` keystroke E2E test + CI).

### Earlier verified local checkpoint (`98ae8a3`, unpushed on `main` over `1c437c4`)
- 7-point acceleration roadmap foundations wired and verified in QEMU `isolation` (exit `0`, `EFI 5109760 ISO 8437760`):
  - **`src/elf.rs`:** Static ELF64 x86-64 validator & segment parser (W^X, bounds, alignment, non-overlap, entry check, `#[derive(Clone, Copy, PartialEq, Eq)]` on `Segment` and `#[derive(PartialEq, Eq)]` on `ElfImage`). Verified **`ELF_OK`**.
  - **`src/linux.rs`:** Canonical Linux x86-64 syscall subset foundation (`SYS_GETPID`, `SYS_CLOCK_GETTIME`; unimplemented syscalls return `-ENOSYS`). Verified **`LINUX_ABI_OK`**.
  - **`src/display_proto.rs`:** Bounded 128-byte userspace window/display IPC wire protocol (`CreateSurface`, `CommitDamage`, `InputKey`, `InputPointer`, `WinControl`, `CloseSurface`). Verified **`DISP_PROTO_OK`**.
  - **`src/main.rs` & `vm.py`:** Wired `elf::tests()`, `linux::tests()`, and `display_proto::tests()` under `#[cfg(user_probe)]` and asserted their markers in `vm.py isolation`.
  - **`ROADMAP.md` & `.github/workflows/guest.yml`:** Documented the 7-point strategy (CI-first, crate adoption, static ELF64+`musl`, virtio-only, Wine later, display IPC protocol, headless CI gates) and expanded workflow triggers to `push` on `[main, review]` and `pull_request` on `[main]`.
- Verified `isolation` markers: `POOL_OK`, `POOL_REGIONS 9`, `SCHED_OK`, `VMM_INIT`, `VMM_OK`, `ROUNDTRIPS_512`, `CODEC_OK`, `VOLUME_UNIT_OK`, `FILE_COMMANDS_OK`, `IPC_OK`, `THREAD_REUSE_OK`, `THREAD_OK`, `ELF_OK`, `LINUX_ABI_OK`, `DISP_PROTO_OK`, 32× `PROBE_EXIT`, `SYSCALL_OK`, 3× `APP_STOP`, `FAULTS_CONTAINED`, `WRITER_STOP`, `WRITER_CRASH_SAFE`, 2× `CALC_EXIT`, 2× `WORDS_EXIT`, `USER_OK`.
- Note: interactive `Ctrl+Z`/`Ctrl+Y`/`Ctrl+S` Writer keystroke E2E test is still pending. Not run in this short local check: normal `build.py`/`verify.py` (new modules are wired into `isolation`), `small test`, `smp test`, `q35`, `panels`, `storage_test.py`, `lifecycle_test.py`, `bench.py`, and full `validate.py`.

### Earlier verified local checkpoint (`1c437c4`, unpushed, on `main` over `e81c71d`)
- Built in parallel by two subagents with zero overlapping files; **0 compiler warnings**, **0 errors**.
- **`src/vmm.rs` (Milestone 2 foundation):** Bounded zero-heap 4 MiB / 1024-frame physical allocator with `AtomicBool` spinlock (`LockGuard`), zero-on-alloc and zero-on-free wiping, contiguous allocation (`alloc_contiguous`), alignment/range/double-free rejection, and `stats()`. Verified in QEMU `isolation`: `VMM_INIT`, **`VMM_OK`** (zero leaks after full exhaustion and reclamation).
- **`src/gfx.rs`:** Removed all 4 unused dead-code items (`Canvas::mask`, `Canvas::icon`, `Canvas::text_width`, `advance`), eliminating the remaining rustc warnings.
- **`src/desk.rs` (Writer reliability):** Bounded zero-heap 4-level Undo/Redo stacks (`Ctrl+Z` = `UNDO`, `Ctrl+Y` = `REDO`), explicit Save (`Ctrl+S` = `SAVE_KEY`), and clear `Saved`/`Unsaved` indicator in Writer's width-clamped footer (preserving ring-3 `process::run_writer` calls and `EDIT` markers). Note: interactive `Ctrl+Z`/`Ctrl+Y`/`Ctrl+S` key paths have not yet been driven end-to-end in a dedicated QEMU keystroke test.
- **Branch & VirtualBox status:** `review` has 0 unmerged commits relative to `main` (no subtrees). VirtualBox (`VBoxManage`) is **not installed** on this machine; per project safety rules (no admin / system-wide installs), testing remains on QEMU.
- Routine checks passed (exit `0`): `build.py` (`EFI 5073408 ISO 8437760`), `verify.py` (`6f31f7ad8889726eae4c9cccb4df4aec4436c705436db9f275d46f3a6e4e3958`), `build.py isolation` + `vm.py isolation` (including `VMM_OK`, `FILE_COMMANDS_OK`, `THREAD_REUSE_OK`, `WRITER_CRASH_SAFE`), and `vm.py panels`.
- Not run in this short routine pass: `small test`, `smp test`, `q35`, `storage_test.py`, `lifecycle_test.py`, `bench.py`, and full `validate.py`.

### Earlier verified local checkpoint (`e81c71d`, unpushed, on `main` over `34cd1e0`)
- Preserved and verified the 8 pending local edits (`panel_test.py`, `src/desk.rs`, `src/desk/panels.rs`, `src/fs.rs`, `src/hal.rs`, `src/main.rs`, `src/sched.rs`, `vm.py`):
  - `src/fs.rs` & `src/desk.rs`: Terminal file commands (`cp`, `mv`, `trash`, `restore`, `stat`, `find`), wider 64-byte command buffer, and `command_tests()` (`FILE_COMMANDS_OK`).
  - `src/sched.rs`: thread reuse & pool checks (`THREAD_REUSE_OK`, `POOL_OK`, `POOL_REGIONS 9`).
  - `src/desk/panels.rs` & `panel_test.py`: quick-control panel actions verified for `Monitor` and `Network`.
- Routine sequential checks (exit `0`, bounded QEMU, no heavy workloads):
  - `python -B build.py`: `EFI 5071872 ISO 8437760`.
  - `python -B verify.py`: `00f3f29275ddeab3f843209299eac3dc068b0a08bbe95ef0bb59b56afa5c5083`.
  - `python -B build.py isolation` + `python -B vm.py isolation`: `POOL_OK`, `SCHED_OK`, `ROUNDTRIPS_512`, `CODEC_OK`, `VOLUME_UNIT_OK`, `FILE_COMMANDS_OK`, `IPC_OK`, `THREAD_REUSE_OK`, `THREAD_OK`, 32× `PROBE_EXIT`, `SYSCALL_OK`, `FAULTS_CONTAINED`, `WRITER_STOP`, `WRITER_CRASH_SAFE`, `CALC_EXIT`, `WORDS_EXIT`, `USER_OK`.
  - `python -B vm.py panels`: `MENU`, `QUICK`, `MOTION`, `POINTER`, `PALETTE`, `Settings`, `OVERVIEW`, `Files`, `Monitor`, `Network`.
- Not run in this short routine pass: `small test`, `smp test`, `q35`, `storage_test.py`, `lifecycle_test.py`, `bench.py`, and full `validate.py`. Two dead-code warnings remain in `src/gfx.rs` (`mask`/`icon`/`text_width` and `advance`).

Latest user constraint: routine checks only. No extreme workloads, thermal tests or endurance runs. Keep heavy jobs off the laptop. Both hosted runs completed successfully. The latest tested code is 94c8dd8. Documentation-only commits do not rebuild the ISO.

[Verified ISO and reports for 94c8dd8](https://github.com/Abhishek-Hallur/OS/actions/runs/53093250388/artifacts/18383815877) · [Successful remote run](https://github.com/Abhishek-Hallur/OS/actions/runs/53093250388). GitHub sign-in required. Retention is 14 days. ISO SHA-256 `400b2b71a84e386a30a35dcd8eea48f7297033df844543794d7b56aecacff8d7`. See [results](reports/RESULTS.md). Original releases ZIP and local benchmark files predate this build. No release signing or physical validation. GitHub warned about Node 20 action metadata and ran the pinned actions on Node 24. Review action upgrades before the next workflow revision.

Next engineering work remains user-mode isolation of desktop components and concurrent ring-3 dispatch. Review BUGS.md K01–K03 and keep VM-only safety. Earlier branch notes are historical.

Remote validation links for [b2143e8](https://github.com/Abhishek-Hallur/OS/actions/runs/53092955200) and [94c8dd8](https://github.com/Abhishek-Hallur/OS/actions/runs/53093250388). The first run passed the core serial acceptance step including isolation, recovery and SMP. Keep verification per revision. The local documentation update corrects the historical benchmark ranges against reports/final.csv, identifies the matching commit 4612651 and documents the actual framebuffer allocation. No heavy tests were started on the laptop.

The final run passed all 16 display combinations and 200% control tests. No layout rows were skipped.

The latest work protects newer LUMA-FS signatures, reports failed display saves, adjusts scaled window placement and tests displayed scale rather than the requested setting. New recovery checks exercise denied writes. Python syntax and whitespace checks passed. See .github/workflows/guest.yml for serial remote Windows builds and headless VM checks. Check the matching Actions run before assuming any runtime test passed. Do not restart heavy laptop workloads. The historical results below do not certify the new revision.

## Storage review on branch review

Review completed for integration into main. Local main (1149304) and origin/main (4612651) were both ancestors of review. Keep branch history intact. Python syntax and diff checks passed. No build or VM was restarted after the heat warning. Keep heavy tests paused pending cooling. No Colab job was launched. The Windows build and QEMU TCG tests use CPU resources.

The revised recovery test passed five cases, storage persistence and rollback passed, and 1366 fallback passed. The final display matrix tested 13 supported combinations with actual persisted scale and Reduce motion clicks. Three 200% combinations were skipped as unsupported. See out/review-final-matrix.txt. The scale round-trip was interrupted. Click suite changes, small/SMP regressions, isolation and full validation remain unverified on the final tree. Resume with git status and diff review. Use short individual tests with breaks only after cooling.

Base `d09e820`. The original build wrote four commits after mounting a disposable LUMA-FS1 image with version byte 2. Added a write guard and `python -B recovery_test.py` for unknown formats, interrupted writes and legacy reads. Run after a normal build. Verify all cases before claiming recovery support. Earlier main-branch handoffs below are historical.

## Historical low-credit handoff

Local main matched origin/main at `00ef55d` (per-CPU trap frames and interruptible IPC waits), following `766a43a` (task contexts, handles and IPC). Six files had local changes at the warning: src/hal.rs, src/ipc.rs, src/segments.rs, src/services.rs, src/smp.rs and vm.py. Preserve these edits. They are outside this documentation checkpoint and were not verified by this handoff.

Resume with `git status -sb`, `git log -5 --oneline` and `git diff 00ef55d -- src vm.py`. Check for ongoing VM tests before starting another. Review per-CPU TSS, RSP0 and GDT setup before enabling concurrent ring-3 dispatch. Verify cross-CPU wakeup and isolation in disposable QEMU guests and run `python -B validate.py` sequentially. Earlier test results do not cover these pending edits.

## OS development reading guide

Reviewed these free references at checkpoint `766a43a`. Start with [Writing an OS in Rust](https://os.phil-opp.com/) for kernel basics and QEMU testing. For the current scheduling and IPC work, read [OSTEP](https://pages.cs.wisc.edu/~remzi/OSTEP/) chapters 10, 30 and 32 on multiple CPUs, condition variables and concurrency bugs. Compare sleep and wakeup in [MIT xv6](https://pdos.csail.mit.edu/6.1810/2025/xv6.html). Its RISC-V code needs different trap handling from Luma. This was a reference review only. Inspect pending scheduler edits before changing code.

## Resume in five minutes

1. Check `git status --short --branch` and `git log -8 --oneline`. Preserve any new user edits. Inspect changes since this handoff before assuming the state below is current.
2. Read [AUDIT.md](AUDIT.md), [BUGS.md](BUGS.md), [BROWSER.md](BROWSER.md) and [SDK.md](SDK.md). [PROGRESS.md](PROGRESS.md) records checkpoints. [ARCHITECTURE.md](ARCHITECTURE.md) explains ownership boundaries.
3. Compare [the validated image hash](reports/validated.sha256) with the current build. Read [the VM report](reports/RESULTS.md) and [hardware matrix](reports/hardware.csv). Earlier 0.1 and 0.2 logs are historical. If interrupted during a test, reproduce that failure first.
4. If the suite is green, begin the next work package below. Continue the cycle of audit, design, implementation, build, VM boot, tests, measurement, fixes, documentation and checkpointing. Show the user real diffs, screenshots, measurements and commit links.

## Safety and user intent

- Work exclusively inside the project. Use the existing free toolchain and keep downloads and generated files local. No administrator privileges or system-wide installations.
- VM boot tests only. Never modify the user's OS, personal files, physical disks, partitions, bootloader or firmware. No physical device access, host-folder sharing, hardware passthrough or externally connected test network. Do not boot this on the laptop.
- Use one build or VM at a time. Current tests use below-normal priority, 96 or 192 MiB guest RAM and single-threaded TCG. The explicit SMP test uses two guest CPUs on that single emulation thread. Keep test workloads and disk growth bounded.
- Automated tests use disposable image files. Preserve the user's interactive volume in out/session.lfs. Leave any existing user VM alone. It retains the image it originally booted. Avoid overwriting mounted media. The 0.3 launcher uses a separate ISO and log from 0.2.
- Keep the original Rust and x86-64 kernel. Do not silently replace it with Linux. No web-based desktop, dummy buttons, fake device state, demo documents or placeholder browser. Show unsupported status when necessary. Avoid unsupported claims about speed, security or hardware.
- The user specifically requested Chromium as the default browser, with alternatives only where technically and legally supported. If it cannot run yet, prioritize the required system interfaces. Do not substitute a host browser or unsupported viewer.

## Current technical state

- The previous 0.2 checkpoint was `9f67b39`. See `c8352c2` for returning syscalls and `db1bbf1` for the new desktop controls and file previews. The latest full revision is available in Git history.
- The normal image is **out/Luma-0.3.iso**. A local out/Luma.iso can be an older release. Do not confuse the diagnostic Fault.iso and Isolation.iso images with the normal boot image.
- UEFI exits before the native desktop starts. The kernel owns its stacks, page tables, interrupts, PS/2 input, and the ring-0 compositor shell (wallpaper, top bar, dock, panels, window frames/input, and `SurfacePool`). A bounded 8-thread kernel scheduler (`src/sched.rs`) and dedicated AP1 worker handle queued kernel work and cross-CPU IPC (`CROSS_IPC_OK`, `AP1_THREAD_OK`); `K02`/`K03` general multi-CPU ring-3 scheduling remains open.
- All 11 built-in desktop GUI apps (`Files`, `Writer`, `Terminal`, `Settings`, `Tasks`, `Software`, `Monitor`, `Alerts`, `Player`, `Network`, `Search`), including **Writer UI**, execute in ring 3 (`out/gui_apps.exe`) over `src/display_proto.rs` (`GUI_CRASH_SAFE`, `WRITER_CRASH_SAFE`), alongside `calc.exe`, `words.exe`, `writer.exe`, `probe.exe`, and static ELF64 `elf_probe.elf` (46 `musl`-targeted Linux syscalls via `SYSCALL`/`SYSRET` and `access_ok`). The PE32+ loader only accepts the trusted local catalog. The versioned INT 0x80 ABI supports exit, ticks, descriptor reads, close, size, anonymous mapping, protection, unmap, and bounded IPC channels (`MAX_CHANNELS = 16`, `QUEUE_CAP = 8`). See `src/process.rs`, `src/services.rs`, `src/ipc.rs`, `src/display_proto.rs`, `src/elf.rs`, `src/linux.rs`, `src/task.rs`, and `apps/`.
- The marked virtio volume uses alternating flushed, CRC-checked snapshots. The filesystem has eight flat ASCII slots of 2048 bytes. Compression does not increase capacity. The read-only attribute is not user authorization. There is no authentication or encrypted profile.
- The Luma menu opens with Ctrl+G, controls with Ctrl+K and window overview with Ctrl+O. F1–F10 open apps, F11 changes desks and F12 searches. File previews, reduced motion, enlarged pointer and notifications are implemented. The default browser is explicitly unsupported (`B01`).
- `src/virtio_net.rs` + `smoltcp 0.12.0` provide offline DHCPv4, ARP, ICMP, UDP, and TCP against isolated QEMU SLIRP (`restrict=on`, `net_test.py`) with loopback fallback when `-nic none` is used; external internet routing, IPv6, live WAN DNS/TLS, arbitrary third-party/dynamic ELF GUI apps, hardware-accelerated compositor, production sandbox, signed package channel, and automatic OS updates remain disabled/unimplemented. `src/crypto.rs` uses permissive `RustCrypto`/`dalek`/`rustls` crates (`CRYPTO_OK`, zero custom crypto). The detailed audit covers the remaining requirements and test gaps.

## Last verified checkpoint

### Verified `review` branch hardening (not merged into `main`)
- **`2e338a8` — `1366x768` blocked on QEMU TCG std VGA:** Failing test `res_1366_block_test.py` confirmed both saved LBA 104 pref and forced `LUMA_MODE=1366x768` previously passed through (`GOP 1366x768`). After adding `qemu_std_vga_skew()` in `src/hal.rs` (skipping `1366x768` when `stride == mw` on QEMU TCG), `res_1366_block_test.py` passed (`GOP_FALLBACK` to `GOP 1920x1080`, excluded from Settings list).
- **`f2057a4` — Resolution × UI scale click & overlap matrix (`matrix_test.py`):** **13 PASS, 3 UNSUPPORTED, 0 FAIL** (`1024x768`, `1280x720`, `1280x800` pass at `100%`/`125%`/`150%`; `1920x1080` passes at `100%`/`125%`/`150%`/`200%`). Unsupported: `1024x768 @ 200%` (`header_overlap(513>=417)`), `1280x720 @ 200%` (`dock_overflow(1280>1280)`), `1280x800 @ 200%` (`dock_overflow(1280>1280)`). Note: `2560x1440` and `3840x2160` were booted earlier but were not run inside `matrix_test.py`.
- **`2f0e96a` — Extended click suite (`click_suite.py`):** **10/10 PASS** at `1920x1080` (top bar menu, menu item click, maximize/restore/minimize/close dots, dock restore/focus, Files `Trash` button, Settings `200%` button).
- **`2683faa` & `43ff2b7`:** Pre-rasterized native Manrope fonts and supersampled vector icons at `100%`/`125%`/`150%`/`200%` (zero bitmap stretching); scaled `Files`, `Writer`, `Luma Menu`, titlebars, and `header_click()` hit targets (`reports/scale-200-v2.png` inspected).

### Verified Pre-Item-2 Hardening (4 commits, local, unpushed)
- **Commit `f695014` — Saved resolution applied on restart with fallback:** `src/storage.rs` writes CRC-checked `LUMA-DSP` to LBA `104` (inside `block.rs` `8..=128` guard, past Snapshot B); `src/hal.rs` reads LBA `104` via UEFI `EFI_BLOCK_IO_PROTOCOL` before `ExitBootServices`. End-to-end verified in `nvram_test.py` on the exact same `Luma-0.3.iso`: clicked `1280x800` -> `DISK_PREF_SAVED` -> reboot -> `DISK_PREF 1280x800` -> `GOP 1280x800` `(1280, 800)`; invalid `9999x9999` -> `GOP_FALLBACK` -> `GOP 1920x1080`.
- **Commit `dcd4841` — Full UI scaling (fonts, icons, spacing, click targets):** Added `Canvas::scale_pct`, 16.16 bilinear `mask_scaled()` / `icon_scaled()`, `text_width_scaled()`, scaled `dock_metrics()`, scaled `chrome()` top bar, scaled `Settings` rows/buttons/toggles, and scaled `ui.rs` `badge()`/`button()`. Verified real side-by-side captures at `1920x1080`: `reports/scale-100.png` and `reports/scale-200.png`.
- **Commit `b0cfd04` — Multi-resolution click & clipping audit:** `click_audit.py` tested PS/2 menu clicks + `F4` Settings across 7 resolutions. `1024x768`, `1280x720`, `1280x800`, `1920x1080`, `2560x1440`, `3840x2160` passed exact dimensions + clicks. **`1366x768` FAILED visual integrity (`reports/audit-1366x768.png`):** EDK2 reports `width=1366 stride=1366` while QEMU Bochs VBE (`-vga std`) scans out `1360` px/row (`1366 & !7`), causing diagonal row skew. `src/hal.rs` auto-ranker now skips non-mod-8 widths. At `3840x2160` (200% Auto), top bar/dock/Settings are crisp, while `Files` and `Luma Menu` internal layouts still need `sc()` scaling (`reports/audit-3840x2160.png`).
- **Commit `c6616bc` — Crash safety marked PARTIAL + Writer (edit engine isolated, UI still in kernel):** Added `apps/writer.rs` (`writer.exe`, `ARENA[2]`, snapshot fd 3 + read-only arg page), `process::run_writer()`, `services::begin_writer()`, and `Desk` Writer routing. Proved in QEMU `isolation`: normal insert (`"hello"` -> `"hello!"`), deliberate ring-3 `#PF` crash (`0xff` -> `WRITER_STOP`, `Err(4)`, `crashes == before + 1`), original buffer intact (`"hello!"`), and immediate recovery (`"hello!?"` -> `WRITER_CRASH_SAFE`). Passed `small test` and `smp test` with every Writer edit running at CPL 3.
- **Still untested:** Remaining 9 GUI views in ring 3; runtime `#DE`/`#UD`, `#GP`, and timeout (`-5`) faults in QEMU; `Files`/`Luma Menu`/`Writer` internal scaling at `125%`/`150%`/`200%`; ultrawide resolution; live runtime mode switching.

### Verified Reliability Item 1 — crash safety & fault classification (local, unpushed)
- `src/process.rs`, `src/segments.rs`, `src/task.rs`: Added distinct ring-3 abort codes (`-2` invalid instruction/divide, `-3` `#GP` protection fault, `-4` `#PF` memory fault via `user_pf_abort`, `-5` timer budget timeout via `user_timeout_abort`), per-app `AppHealth { runs, crashes, last_fault }` tracking, automatic IO buffer wipe on crash, and plain-English recovery messages.
- `src/desk.rs`: Terminal `calc`/`wc` crashes now push a plain-English notification to Alerts without closing or crashing the desktop; `Monitor` displays live user-process `runs/crashes (last_fault)` telemetry.
- Verified in QEMU (exit 0): `build.py` (`EFI 1267200 ISO 8437760`), `verify.py` (`f164b1546d55769811bf4bb2877c79f2eccb835352a833a6fa8b8a6121140744`), `isolation` (`SCHED_OK`, `IPC_OK`, `THREAD_OK`, 32× `PROBE_EXIT`, `SYSCALL_OK`, 3× `APP_STOP` asserting exact `last_fault == 4` and `crashes == before + 3`, `FAULTS_CONTAINED`, `CALC_EXIT`, `WORDS_EXIT`, `USER_OK`), `small test` (96 MiB), and `smp test` (2 vCPUs).
- **Still untested / not yet isolated:** Built-in desktop GUI apps (Files, Writer, Terminal, Settings, etc.) still run in kernel mode; moving all GUI apps into ring-3 user processes requires the user-mode window/compositor IPC protocol. Only `calc`, `wc`, and `probe` currently run at CPL 3.

### Verified Display & Multi-Resolution Matrix (local, unpushed)
- `src/hal.rs`: Enumerates up to 16 unique valid UEFI GOP modes (`fmt < 2`, `stride >= width`, `<= 3840x2160`), supports `LUMA_MODE=<w>x<h>` selection for multi-resolution testing with safe fallback (`GOP_SET_FALLBACK`), and logs `GOP <w>x<h> stride=<s> fmt=<f> modes=<n>` plus `MODES:`.
- `src/fs.rs`, `src/storage.rs`: Added backward-compatible persistent fields `ui_scale` (`0=Auto`, `1=100%`, `2=125%`, `3=150%`, `4=200%`), `pref_w`, and `pref_h` in reserved snapshot bytes `16656..16661`.
- `src/desk.rs`, `src/desk/panels.rs`, `src/main.rs`: Added scrollable **Display** section in Settings with UI scale selector (`Auto`/`100%`/`125%`/`150%`/`200%`), live window resize via `apply_scale()`, detected GOP mode buttons, scrollbar indicator, and `Up`/`Down` scrolling.
- Verified active UEFI GOP rendering in QEMU (`res_test.py`) with screenshots in `reports/`:
  - `1024x768`: `GOP 1024x768 stride=1024` -> `IMG (1024, 768)` MATCH=True (visually inspected `reports/res-1024x768.png`)
  - `1280x720`: `GOP 1280x720 stride=1280` -> `IMG (1280, 720)` MATCH=True (visually inspected `reports/res-1280x720.png`)
  - `1280x800` (16:10): `GOP 1280x800 stride=1280` -> `IMG (1280, 800)` MATCH=True
  - **`1366x768`: UNSUPPORTED in QEMU** (`reports/audit-1366x768.png`): EDK2 reports `width=1366 stride=1366` while QEMU Bochs VBE (`-vga std`) scans out `1360` px/row (`1366 & !7`), causing diagonal row skew. `src/hal.rs` auto-ranker skips non-mod-8 widths.
  - `1920x1080`: `GOP 1920x1080 stride=1920` -> `IMG (1920, 1080)` MATCH=True
  - `2560x1440` (2K): `GOP 2560x1440 stride=2560` -> `IMG (2560, 1440)` MATCH=True (visually inspected `reports/res-2560x1440.png`)
  - `3840x2160` (4K): `GOP 3840x2160 stride=3840` -> `IMG (3840, 2160)` MATCH=True (visually inspected `reports/res-3840x2160.png`)
  - Ultrawide: not exposed in EDK2's 16-mode list (`1280x800 640x480 800x480 800x600 832x624 960x640 1024x600 1024x768 1152x864 1152x870 1280x720 1280x760 1280x768 1280x960 1280x1024 1360x768`) — untested.

### Verified Milestone 1 — preemptive kernel threads with SMP execution (`4e01b69`, local, unpushed)
- `src/sched.rs`, `src/task.rs`, `src/smp.rs`, `src/main.rs`, `vm.py`: Added bounded 8-thread preemptive round-robin kernel scheduler (16 KiB stacks, quantum=2 ticks, affinity, exit codes, bounded `join` timeout, self-join deadlock rejection, invalid affinity/tid/free-slot/OOM checks, CPU 1 execution via `run_one_ap()`). Fixed a real round-robin starvation bug where thread 0 was skipped when workers yielded.
- Verified in QEMU (exit 0): `SCHED_OK`, `THREAD_OK`, `AP1_THREAD_OK`, `isolation`, `small test`, and `smp test`.

### Verified Iteration 2 — real window controls, glass bevels, UI toolkit & damage tracking (local, unpushed)
- `src/gfx.rs`: Integer 16.16 fixed-point bilinear wallpaper scaling fast paths in `Canvas::wall(theme)`, bounds-clamped `Canvas::show_clamped()`, and vertical specular frosted bevel `Canvas::glass()`.
- `src/desk/ui.rs`, `src/desk.rs`, `src/desk/panels.rs`, `src/desk/files.rs`: Extracted reusable UI toolkit (`card()`, `divider()`, `badge()`, `button()`, `toggle()`); made traffic-light window controls genuinely functional (Red = close, Yellow = minimize to dock preserving state with amber indicator, Green = maximize/restore, resetting cleanly on snap left/right/center); added `theme_accent(dark)`; applied `Canvas::glass()` to top bar, floating dock, Luma Menu, Quick Controls, and Window Overview.
- `src/main.rs`: Eliminated unnecessary full-screen blits on clock-only/pointer-only updates; tracked `prev_scale` for clean `24*scale x 42*scale` pointer restore with zero trails when toggling large pointer or ticking clock at 1920x1080.
- Verified builds & tests (no remote push):
  - `python -B build.py`: exit 0 (`EFI 1252864 ISO 8437760`).
  - `python -B verify.py`: exit 0 (`d1c7bd3814519508d93d9d289539ac7c7daa21a38e05986255e304ea28dff971`).
  - `python -B build.py isolation` + `python -B vm.py isolation`: exit 0 (`EFI 1265664`, `ROUNDTRIPS_512`, `CODEC_OK`, `VOLUME_UNIT_OK`, `IPC_OK`, `SYSCALL_OK`, `FAULTS_CONTAINED`, `USER_OK`, `APP_STOP` x3).
  - `python -B vm.py small test` (96 MiB RAM, `GOP 1920x1080`): exit 0.
  - `python -B vm.py panels` (`GOP 1920x1080`): exit 0.
  - `python -B vm.py smp test` (2 CPUs, `GOP 1920x1080`): exit 0 (`AP1_TSS`, `CROSS_IPC_OK`, `AP1_WORK` x4).
  - Visually inspected all 8 PNG screenshots in `reports/` (`desktop.png`, `night.png`, `writer.png`, `settings.png`, `shell.png`, `alerts.png`, `menu.png`, `controls.png`): crisp glass bevels, high Daylight/Night contrast, zero clipping/overlap, zero pointer trails.

### Verified 1920x1080 widescreen desktop redesign (local, unpushed)
- `src/hal.rs`, `src/input.rs`, `src/main.rs`, `art.py`: Smart UEFI GOP mode selection preferring widescreen <= 1920x1080 (`GOP 1920x1080` logged in E9), dynamic `Screen { width, height }` and `Canvas` pool allocation, dynamic pointer bounds starting at center, original 640x360 (16:9) midnight-blue/indigo/soft-violet aurora wave wallpaper (`out/dusk`), and 11 crisp 32x32 glyph masks (`out/glyph`).
- `src/gfx.rs`: Zero hardcoded 1024/768 constants; cover-fit bilinear wallpaper scaling with 3 themes (Midnight Dusk, Deep Obsidian Dark, Aurora Teal/Slate); anti-aliased rounded rectangles (`rect`/`paint`/`border_rect`) with fast opaque fills; 3-layer soft `shadow()`; exact `FONT` metric `text_width()`.
- `src/desk.rs`, `src/desk/panels.rs`, `src/desk/files.rs`: Fully dynamic layout from `self.w`/`self.h` (`clock_rect()`, `dock_rect()`, `default_win_w()`, `win_h()`); slim translucent top bar; centered floating glass dock with inner border and active dots; rounded window chrome with traffic-light controls; redesigned Luma Menu, Quick Controls (COSMIC-inspired pill toggles and theme swatches), Settings (harmonious blue-indigo Daylight swatch), 2-column Window Overview, and Files (rounded rows + word-wrapped right inspector preview pane with clean bottom padding).
- `checks.py`, `panel_test.py`: Updated from hardcoded 1024x768 pixel coordinates to dynamic `im.size` coordinates matching `Desk` layout formulas.
- Verified builds & tests (no remote push):
  - `python -B build.py`: exit 0 (`EFI 1244672 ISO 8437760`).
  - `python -B verify.py`: exit 0 (`9e1064b41a93c34f789132513f658158f7c58da80eb10c59d167365d861497a9`).
  - `python -B vm.py small test` (96 MiB RAM, `GOP 1920x1080`): exit 0 (dynamic glyph ink checks for Writer, Terminal, `calc`, `wc`, motion diff, and all E9 markers).
  - `python -B vm.py smp test` (2 CPUs, `GOP 1920x1080`): exit 0 (`AP1_TSS`, `CROSS_IPC_OK`, `AP1_WORK` x4, and all regression checks).
  - `python -B vm.py panels` (`GOP 1920x1080`): exit 0 (dynamic Quick Controls diff, overview/menu/settings captures).
  - Visually inspected 1920x1080 PNG screenshots in `reports/` (`desktop.png`, `writer.png`, `shell.png`, `night.png`, `network.png`, `movie.png`, `alerts.png`, `menu.png`, `controls.png`, `night-controls.png`, `settings.png`, `overview.png`).

### Previous validated SMP/IPC checkpoint
The full sequential validation suite (`python -B validate.py`) completed with exit code 0. Its normal ISO (`out/Luma-0.3.iso`) SHA-256 is `7e122db850bd5fc0573f768491f39f371c177080dd0f3620fec490349b8b312c` (EFI 1,160,704 bytes, ISO 8,437,760 bytes). Median VM launch to desktop was 4,419 ms at 96 MiB (189 ms kernel-to-desktop, 47 ms F3) and 4,477 ms at 192 MiB (190 ms kernel-to-desktop, 42 ms F3). Idle QEMU process averaged 4.374% of one host logical CPU over three 5 s slices. Guest-only idle CPU and resident memory remain unmeasured. No interrupted test at handoff.

Implemented across the latest three checkpoints:
- **Checkpoint `766a43a`:** `src/ipc.rs` (8 bounded IPC channel pairs, 4-message FIFO queue per endpoint, 128-byte payload limit, handle transfer move semantics, cancellation `-125`, peer-close `-32`, bounded timeout `-110`, empty/full `-11`), `src/services.rs` (4 per-task `TaskContext` slots, atomic single-caller guard, 16-slot generation-checked handle table with rights, attenuation and close-on-exit preserving descriptor 3 for `wc`), `apps/services.rs` & `apps/probe.rs` (ABI ops `10..=15` and 32x ring-3 close-on-exit runs).
- **Checkpoint `00ef55d`:** Per-CPU 32-byte aligned `CPU_FRAMES: [CpuFrame; 2]` indexed by APIC ID (`src/process.rs`, `src/task.rs`) and interruptible PIT-bounded waits in `ipc::recv` (capped at 50 ticks, restoring caller `IF`).
- **Current checkpoint:**
  - `src/segments.rs`, `src/hal.rs`, `src/smp.rs`: per-CPU GDT, TSS, `RSP0` and `IST1` emergency stacks for CPU 0 and CPU 1 (`AP1_TSS`); IST1 page-fault detection checks both CPUs.
  - `src/services.rs`: per-CPU `CPU_TASK: [AtomicUsize; 2]` binding indexed by APIC ID so each CPU owns its own active task slot.
  - `src/ipc.rs`: spinlock (`LOCK: AtomicBool`) guarding shared `CHANNELS` mutations (never held while sleeping or recursing into `close_endpoint`).
  - `src/smp.rs`, `vm.py`: cross-CPU bounded IPC `PING`/`PONG` verification (`CROSS_IPC_OK`) between CPU 0 and CPU 1 on SMP boot.
  - Updated `ARCHITECTURE.md`, `BUGS.md`, `AUDIT.md`, `PROGRESS.md`, `reports/RESULTS.md`, and `CONTEXT.md`.

Note: [releases/Luma-0.3-iso.zip](releases/Luma-0.3-iso.zip) still contains the previous `f95edb9` release ISO (`e585fd34...`). Do not confuse it with the newly validated `out/Luma-0.3.iso`.

## Open remaining architecture scope

1. Concurrent ring-3 user processes running simultaneously across CPU 0 and CPU 1 (with cross-CPU fault isolation tests).
2. General multi-directory filesystem beyond 8 flat 2048-byte ASCII slots, arbitrary dynamic ELF / third-party GUI binary sandboxing, and external internet routing / browser support.
3. All other open requirements in [AUDIT.md](AUDIT.md) and [BROWSER.md](BROWSER.md) (drivers, accounts, accessibility, secure updates, recovery, office/media tools, comparable workload tests).

## Verification and handoff

Use PowerShell in the project root. README.md describes the existing Windows GNU Rust toolchain, Python, NumPy, Pillow and QEMU requirements. A fresh clone does not include the out directory. The build script verifies the Rust target archive locally.

```powershell
python -B build.py
python -B verify.py
python -B vm.py small test
python -B build.py isolation
python -B vm.py isolation
python -B vm.py panels
```

For a release, run `python -B validate.py` sequentially instead of starting several test processes. It takes several minutes. It runs the build, ISO validation, kernel fault and process isolation probes, panel tests, idle CPU sample, PC/Q35/SMP profiles, storage recovery, package lifecycle and benchmarks. A deliberate kernel page fault is expected only in the dedicated fault test. VM captures and E9 traces are in reports. A zero exit is required before treating an updated report as a passing suite.

Before handing off, update this file, feature classifications, issue list, hardware matrix and measurements. Record exact failures and the next reproducible step if a run was interrupted. Keep session volumes, private data, firmware, caches and credentials out of Git. Commit reviewed changes in bounded checkpoints and verify the remote revision. No background worker automatically continues this task after the conversation ends.
