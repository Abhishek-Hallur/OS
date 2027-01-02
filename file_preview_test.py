"""Exercise file associations and compare rendered previews with plain text."""
from desktop_parity_test import (
    OUT, W, H, BAR_H, DOCK_H, DOCK_MARGIN, QemuVm, diff_pct,
    make_disposable_disk, session_snapshot,
)


def main():
    original = session_snapshot()
    disk = make_disposable_disk()
    vm = None
    try:
        vm = QemuVm("file-preview", OUT / "Luma-0.3.iso", disk)
        for marker in ("FRAME\n", "TIMER\n", "EMPTY_VOLUME", "UI_SCALE 100\n", f"GOP {W}x{H} "):
            vm.wait_for(marker, timeout=45)
        x = (W - 920) // 2
        y = BAR_H + (H - BAR_H - DOCK_H - DOCK_MARGIN - 560) // 2
        # Inside the preview card, away from file names, clock and dock.
        card = (x + 610, y + 115, x + 880, y + 209)

        def create(name, content):
            offset = len(vm.read_log())
            vm.keys("n " + name + " ret ret")
            vm.wait_for("Writer\n", offset=offset, timeout=6)
            vm.keys(content + " f1")
            vm.wait_for("EDIT\n", offset=offset, timeout=6)

        create("a dot c s v", "x comma y ret 1 comma 2")
        grid = vm.dump("table")
        vm.keys("r b dot t x t ret")
        text = vm.dump("plain")
        # Renaming alone must switch the renderer on the very same document.
        delta = diff_pct(grid.crop(card), text.crop(card))
        assert delta > 10, f"CSV and source previews too similar ({delta:.2f}%)"
        grid.save(OUT / "preview-csv.png")
        create("e dot p s v", "x shift-backslash y ret 1 shift-backslash 2")
        pipes = vm.dump("pipes").crop(card)
        assert pipes.tobytes() == grid.crop(card).tobytes(), "Equivalent PSV and CSV rendered differently"
        create("f dot m d", "shift-3 spc t i t l e")
        title = vm.dump("heading").crop(card)
        vm.keys("r g dot t x t ret")
        source = vm.dump("source").crop(card)
        assert diff_pct(title, source) > 0.2, "Markdown markup was not distinguished from plain text"
        create("c dot p b m", "p 1 spc 2 spc 1 spc 1 spc 0")
        offset = len(vm.read_log())
        vm.key("ret")
        vm.wait_for("Player\n", offset=offset, timeout=6)
        vm.key("f1")
        create("d dot p b m", "p 1 spc 2 spc 1 spc 1")
        offset = len(vm.read_log())
        vm.key("ret")
        vm.wait_for("Writer\n", offset=offset, timeout=6)
        # Name order is b.txt, c.pbm, Controls.txt, d.pbm, e.psv, g.txt,
        # Welcome.txt. Reordering must preserve selection and physical slots.
        vm.key("f1")
        offset = len(vm.read_log())
        vm.click_at(x + 75, y + 89)
        vm.wait_for("FILE_SORT\n", offset=offset, timeout=6)
        vm.keys("up up ret")
        vm.wait_for("Player\n", offset=offset, timeout=6)
        vm.key("f1")
        offset = len(vm.read_log())
        vm.keys("1 2 3")
        assert vm.read_log()[offset:].count("FILE_SORT\n") == 3
        # Shrink the window to expose three rows. The selection should
        # stay on a visible page after wrapping to the last entry.
        vm.key("1")
        vm.drag_to(x + 918, y + 558, x + 918, y + 278)
        vm.wait_for("WIN_RESIZE\n", offset=offset, timeout=6)
        vm.keys("up up")
        page = vm.dump("short-window")
        assert any(
            page.getpixel((x + 17, y + 116 + row * 36)) == (96, 205, 255)
            for row in range(3)
        ), "Selected file disappeared in a short window"
        vm.check_clean(vm.read_log())
        print(f"PASS CSV/plain preview difference {delta:.2f}%, PSV, Markdown, PBM and malformed fallback")
    finally:
        if vm is not None:
            vm.close()
        disk.unlink(missing_ok=True)
        assert original == session_snapshot()


if __name__ == "__main__":
    main()
