"""Check fresh defaults and reversible theme switching without guest storage."""
from desktop_parity_test import BAR_H, DOCK_H, DOCK_MARGIN, H, OUT, W, QemuVm


def main():
    vm = QemuVm("palette", OUT / "Luma-0.3.iso", None)
    try:
        for marker in ("FRAME\n", "TIMER\n", f"GOP {W}x{H} ", "UI_SCALE 100\n"):
            vm.wait_for(marker)
        x = (W - 920) // 2
        y = BAR_H + (H - BAR_H - DOCK_H - DOCK_MARGIN - 560) // 2
        # Empty space beneath the seeded files, clear of text and the pointer.
        area = (x + 70, y + 350, x + 300, y + 440)
        dark = vm.dump("default")
        dark.save(OUT / "night-desktop.png")
        assert dark.crop(area).getextrema() == ((32, 32),) * 3, "Expected charcoal Files surface"
        vm.key("ctrl-g")
        vm.dump("launcher").save(OUT / "launcher.png")
        offset = len(vm.read_log())
        vm.keys("w r i t ret")
        vm.wait_for("Search\n", offset=offset, timeout=6)
        vm.wait_for("Writer\n", offset=offset, timeout=6)
        vm.key("esc")
        vm.keys("ctrl-k 1 esc")
        light = vm.dump("daylight")
        assert min(pair[0] for pair in light.crop(area).getextrema()) > 230
        vm.keys("ctrl-k 2 esc")
        restored = vm.dump("restored")
        assert dark.crop(area).tobytes() == restored.crop(area).tobytes()
        vm.key("f4")
        vm.dump("settings-dark").save(OUT / "night-settings.png")
        vm.check_clean(vm.read_log())
        print("PASS fresh Night, switch to Daylight, restore Night")
    finally:
        vm.close()


if __name__ == "__main__":
    main()
