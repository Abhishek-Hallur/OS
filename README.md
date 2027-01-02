# Luma 0.3 | x86-64 operating system

[Resume development](CONTEXT.md) · [Readiness audit](AUDIT.md) · [Open issues](BUGS.md) · [Browser prerequisites](BROWSER.md) · [Native SDK](SDK.md)

Luma is an original freestanding kernel and native desktop. The release image boots through UEFI, exits boot services and runs without an underlying operating system. Rust and x86 assembly implement the kernel, drivers and applications. Python runs on the build host only.

**VM-only development build.** The 11 built-in client views compile to separate ring-3 executables and run synchronously per event. The kernel owns the compositor, window controls, storage, and desktop state. Only bundled applications are trusted. User authentication, external internet access, and production sandboxing remain open. Keep sensitive data out of the VM.

![Night desktop captured in QEMU](reports/night-desktop.png)

New volumes start in **Night**. Press **Ctrl+K**, choose **1** for Daylight, **2** for Night or **3** for Lagoon, then press **Esc**. Existing volumes keep their saved choice.

### Files and Writer

Create a file with **New file**, enter its name and press Enter. Open it to edit the source, then use F1 to return to Files. The desktop holds eight documents of up to 2,048 bytes each. It accepts printable ASCII and line feeds.

Click **Name**, **Type** or **Size** to sort, or press **1**, **2** or **3** in Files. Repeat to reverse the order. Use the arrow keys to select files across pages. Size reflects packed bytes for compressed files.

| Name | Behavior |
|---|---|
| `*.csv`, `*.psv` | Files shows a cropped table for rectangular comma or pipe separated records, with row and column counts. Double quotes escape separators. Use two quotes inside quoted cells for a literal quote. Malformed rows fall back to text. |
| `*.md`, `*.markdown` | Preview highlights headings beginning with one to six hashes and a space. Writer preserves the source. |
| `*.pbm` | Valid P1 bitmaps open in Player when enabled. Use Terminal's `edit NAME` to change the source. |
| Other names | Plain text. Renaming a file does not convert its contents. |

No binary document import, spreadsheet calculations, rich document layout or external application installation is provided. The earlier ISO below predates the new previews.

## Start

[Verified Night ISO and reports for 3e8fa2b](https://github.com/Abhishek-Hallur/OS/actions/runs/53183357421/artifacts/18419927105) · [Successful remote run](https://github.com/Abhishek-Hallur/OS/actions/runs/53183357421). GitHub sign-in required. Retention is 14 days.

Use PowerShell in the project directory. For a tested development build, check [Luma VM checks](https://github.com/Abhishek-Hallur/OS/actions/workflows/guest.yml) for a successful run with an attached ISO. Download that run's artifact and extract it into `out`. The [archived 0.3 ISO](releases/Luma-0.3-iso.zip) is an older unsigned build. Each archive has its own digest. Compare `Get-FileHash out/Luma-0.3.iso` with `Get-Content out/validated.sha256` from the same archive. With Python and QEMU available, run

```powershell
python -B vm.py run
```

The launcher uses one vCPU, software emulation, below-normal priority and 192 MiB guest RAM. It creates or reuses **out/session.lfs**, a 1 MiB marked raw file inside this project. It does not attach a NIC, host drive or shared folder. Close the QEMU window to stop. Interactive sessions have a ten-minute limit. Do not run two launchers concurrently. The optional `smp` flag uses two guest CPUs on one TCG thread. Add `volatile` to omit the writable file. Use `small` for 96 MiB.

**Check the status in Files.** Local disk means document edits and preferences are saved to the VM file. RAM only means changes will disappear. Save disabled signals an I/O or validation error. Both snapshot slots are on the same virtual disk. They are not backups. Booting the ISO without the marked device always uses RAM.

## Controls

Click **Luma** or press **Ctrl+G** to open the launcher. Select an app or start typing a name to search. **Ctrl+K** opens quick controls and **Ctrl+O** shows both desktops. Hover over a taskbar icon for its shortcut. Click the active app to minimize it and click again to restore it. The timer on the right shows guest uptime and opens Alerts.

**F11** switches desks, **F12** searches apps and documents, **Tab** cycles windows and **Esc** closes. Drag a title bar to move a window. Its right-side buttons minimize, maximize or restore, and close. **Ctrl+L**, **Ctrl+R** and **Ctrl+U** snap left, snap right and center. Apps have one window each. Reopening one moves it to the active desk.

| Key | Component | Supported operations |
|---|---|---|
| F1 | Files | Up/down selects. Enter opens. N creates. R changes a name or slash-separated path. D copies. C toggles disk compression. P toggles read-only. Delete moves to Trash. T switches views. In Trash, Enter restores and Delete removes. |
| F2 | Writer | Ctrl+Z undoes, Ctrl+Y redoes and Ctrl+S requests a save. Edits autosave on a writable volume. Eight slots include help and trash. Each holds up to 24 name bytes and 2048 ASCII data bytes. |
| F3 | Terminal | help, ls, cat, edit, touch, cp, mv, trash, restore, stat, find, echo, clear, ps, uptime, mem. Try `calc (12+4)*3` and `wc Welcome.txt` to launch native commands. |
| F4 | Settings | Click or use 1 through 3 for appearance. Use 4 and 5 for reduced motion and pointer size. |
| F5 | Tasks | Focus, launch and close windows. This list does not represent scheduler threads. |
| F6 | Software | 1 or 2 removes or installs calc and wc from local release packages. Space switches to built-in desktop component controls. |
| F7 | Alerts | Review recent notices. Space clears the history. |
| F8 | Monitor | View CPU count, memory at handoff, canvas size, timer ticks, compositions and open window count. |
| F9 | Player | Open a P1 portable bitmap in Writer, then press F9. Join multiple same-size P1 images in one file for animation. Space toggles playback. Arrows step frames. No audio. |
| F10 | Network | Space toggles loopback submissions. Enter submits an IPv4 ICMP echo. The default launcher has no network adapter. The offline network test attaches a restricted virtual adapter. |

## Rebuild and verify

The Windows build uses Python 3.14, NumPy 2.4.6, Pillow 13, Rust 1.100.0 Windows GNU with Cargo and rust-lld, a GNU host linker, and QEMU 11.1.0 with EDK II. Set LUMA_RUST to the toolchain directory containing bin and lib and LUMA_QEMU to the QEMU folder when using non-default locations. The build verifies the Rust UEFI component against the compiler manifest, uses both Cargo lockfiles, and keeps its registry cache in out/cargo-home. Cold builds need network access to download dependencies.

```powershell
python -B build.py
python -B verify.py
python -B vm.py small test
python -B storage_test.py
```

`python -B validate.py` builds and runs the complete serial suite and writes reports. Tests use headless QEMU. The negative images Fault.iso and Isolation.iso are only for tests. Never execute the app PE files on the host. The Rust sources use Luma's own ABI. The optional format.ps1 obtains a checked formatter locally. The Manrope font and its OFL are bundled in assets. art.py generates the landscape and glyphs.

[Architecture and compatibility](ARCHITECTURE.md) · [Feature matrix and roadmap](PROGRESS.md) · [Validation report](reports/RESULTS.md)
