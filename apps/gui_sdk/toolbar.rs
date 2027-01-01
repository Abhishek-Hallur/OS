//! Shared window-relative geometry for rendering and clipboard authorization.
pub type Button = (i32, i32, i32, &'static str);

fn layout<const N: usize>(
    width: i32, scale: i32, button: i32, gap: i32, labels: [&'static str; N],
) -> [Button; N] {
    let s = |v: i32| (v * scale + 50) / 100;
    let step = s(button) + s(gap);
    let start = (width - N as i32 * step + s(gap) - 18).max(160);
    core::array::from_fn(|i| (start + i as i32 * step, s(button), s(24), labels[i]))
}

pub fn terminal(width: i32, scale: i32) -> [Button; 3] {
    layout(width, scale, 52, 6, ["Copy", "Paste", "Clear"])
}

pub fn writer(width: i32, scale: i32) -> [Button; 5] {
    layout(width, scale, 48, 5, ["Undo", "Redo", "Copy", "Paste", "Save"])
}

pub fn clipboard_hit(app: usize, width: i32, scale: i32, x: i32, y: i32) -> (bool, bool) {
    let (copy, paste) = match app {
        1 if width >= 360 => {
            let buttons = writer(width, scale);
            (buttons[2], buttons[3])
        }
        2 => {
            let buttons = terminal(width, scale);
            (buttons[0], buttons[1])
        }
        _ => return (false, false),
    };
    let hit = |(left, w, h, _): Button| {
        (left..left + w).contains(&x) && (58..58 + h).contains(&y)
    };
    (hit(copy), hit(paste))
}
