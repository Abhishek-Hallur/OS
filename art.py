"""Generate a widescreen midnight aurora wallpaper and dock glyph atlas."""
import numpy as np
from PIL import Image, ImageDraw
from pathlib import Path

out = Path('out')
out.mkdir(exist_ok=True)


def _mix(base, color, alpha):
    return base * (1.0 - alpha[..., None]) + np.asarray(color, dtype=np.float32) * alpha[..., None]


def landscape():
    h, w = 720, 1280
    y, x = np.mgrid[:h, :w].astype(np.float32)
    u = x / (w - 1)
    v = y / (h - 1)
    rng = np.random.default_rng(26)

    # Rich midnight-blue to deep-indigo base sky gradient
    im = np.zeros((h, w, 3), dtype=np.float32)
    t_bg = np.clip(v * 0.85 + u * 0.20, 0.0, 1.0)
    stops = [0.0, 0.35, 0.68, 1.0]
    for ch, vals in enumerate([
        [7.0, 14.0, 22.0, 11.0],   # R
        [12.0, 19.0, 28.0, 17.0],  # G
        [30.0, 48.0, 64.0, 40.0],  # B
    ]):
        im[..., ch] = np.interp(t_bg, stops, vals)

    # Soft ambient radial blooms for depth
    d1 = np.hypot((u - 0.24) * 1.35, v - 0.28)
    d2 = np.hypot((u - 0.78) * 1.25, v - 0.64)
    d3 = np.hypot((u - 0.56) * 1.10, v - 0.16)
    im += np.exp(-(d1 * d1) / 0.16)[..., None] * np.array([26.0, 38.0, 96.0])
    im += np.exp(-(d2 * d2) / 0.22)[..., None] * np.array([48.0, 28.0, 92.0])
    im += np.exp(-(d3 * d3) / 0.14)[..., None] * np.array([16.0, 56.0, 86.0])

    # Original smooth layered aurora wave ribbons
    waves = [
        # (center_y, amp1, freq1, phase1, amp2, freq2, phase2, sigma, color, strength, tilt)
        (0.76, 0.085, 1.15, 0.4, 0.025, 2.35, 1.1, 0.20, (54, 72, 168), 0.50, -0.22),
        (0.60, 0.105, 1.05, 1.8, 0.032, 2.10, 0.2, 0.16, (92, 66, 176), 0.48, -0.18),
        (0.47, 0.095, 1.25, 2.6, 0.028, 2.45, 2.0, 0.125, (72, 114, 210), 0.42, -0.14),
        (0.40, 0.078, 1.35, 3.2, 0.022, 2.60, 0.8, 0.085, (124, 96, 224), 0.36, -0.12),
        (0.32, 0.070, 1.15, 0.9, 0.020, 2.20, 2.9, 0.068, (64, 158, 198), 0.30, -0.09),
        (0.54, 0.062, 1.50, 4.1, 0.018, 2.85, 1.4, 0.052, (158, 128, 240), 0.26, -0.16),
    ]
    for cy, a1, f1, p1, a2, f2, p2, sigma, color, strength, tilt in waves:
        curve = (
            cy
            + tilt * (u - 0.5)
            + a1 * np.sin(u * np.pi * f1 + p1)
            + a2 * np.cos(u * np.pi * f2 + p2)
        )
        dist = (v - curve) / sigma
        # Soft luminous crest fading more gently downward like a draped silk wave
        ridge = np.exp(-0.5 * dist * dist)
        crest = np.exp(-0.5 * ((v - (curve - sigma * 0.14)) / (sigma * 0.32)) ** 2)
        alpha = np.clip((ridge * 0.72 + crest * 0.42) * strength, 0.0, 1.0)
        im = _mix(im, color, alpha)

    # Fine luminous ribbon edge accents for modern macOS/KDE glass polish
    for cy, a1, f1, p1, col, width_s, st in [
        (0.44, 0.090, 1.25, 2.6, (162, 196, 255), 0.012, 0.22),
        (0.56, 0.095, 1.08, 1.8, (186, 158, 252), 0.010, 0.18),
    ]:
        curve = cy - 0.15 * (u - 0.5) + a1 * np.sin(u * np.pi * f1 + p1)
        line_a = np.exp(-0.5 * ((v - curve) / width_s) ** 2) * st
        im += line_a[..., None] * np.asarray(col, dtype=np.float32)

    # Delicate distant stars in upper midnight sky (subtle, sparse)
    stars = (rng.random((h, w)) < 0.0012) & (v < 0.45)
    star_bright = rng.uniform(0.35, 0.85, (h, w))[..., None]
    im[stars] += (star_bright[stars] * np.array([190.0, 206.0, 255.0])) * 0.42

    # Soft vignette around edges so floating UI chrome pops cleanly
    vig = 1.0 - 0.34 * np.clip(((u - 0.5) * 1.45) ** 2 + ((v - 0.48) * 1.50) ** 2, 0.0, 1.2)
    im *= vig[..., None]

    # Subtle dithering grain to eliminate gradient banding
    im += rng.normal(0.0, 0.9, im.shape)
    (out / 'dusk').write_bytes(np.clip(im, 0, 255).astype('uint8').tobytes())


landscape()
for suffix, sz in [('', 32), ('-125', 40), ('-150', 48), ('-200', 64)]:
    with (out/('glyph'+suffix)).open('wb') as f:
        for i in range(11):
            im=Image.new('L',(128,128))
            d=ImageDraw.Draw(im)
            def line(*p):d.line([v*4 for v in p],255,10,joint='curve')
            def box(x,y,w,h,c=255):d.rounded_rectangle((x*4,y*4,(x+w)*4,(y+h)*4),8,c)
            def ring(x,y,r):d.ellipse(((x-r)*4,(y-r)*4,(x+r)*4,(y+r)*4),outline=255,width=10)
            if i==0:box(3,6,11,8);box(3,9,26,17);d.line((16,48,112,48),60,6)
            if i==1:box(6,3,20,26);[d.line((40,k,88,k),40,6) for k in (38,58,78)]
            if i==2:line(4,8,12,16,4,24);line(15,23,27,23)
            if i==3:
                for j in (8,16,24):line(4,j,28,j);ring(10 if j!=16 else 22,j,3)
            if i==4:
                for j in (7,15,23):box(4,j,5,5);line(13,j+2,28,j+2)
            if i==5:
                for a in (4,18):
                    for b in (4,18):box(a,b,10,10)
            if i==6:line(1,17,8,17,13,5,18,27,23,14,26,17,31,17)
            if i==7:ring(16,14,9);box(5,16,22,7);box(13,25,6,3)
            if i==8:d.polygon([(40,14),(40,114),(113,64)],255)
            if i==9:
                for a,b in [(16,6),(6,24),(26,24)]:ring(a,b,4)
                line(13,9,7,20);line(19,9,25,20);line(10,24,22,24)
            if i==10:ring(13,13,9);line(20,20,29,29)
            f.write(im.resize((sz,sz),Image.Resampling.LANCZOS).tobytes())

