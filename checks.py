from pathlib import Path
import time
def win_pos(W, H, i):
    bar_h, dock_h, dock_margin = 38, 72, 14
    default_w = max(624, min(920, W * 60 // 100))
    win_h = max(456, min(560, H - 178))
    area_h = max(24, H - bar_h - dock_h - dock_margin - win_h)
    spread_x = max(1, W - default_w - 40)
    base_x = max(16, (W - default_w) // 2 - 90)
    x = max(12, min(spread_x + 28, base_x + (i * 43) % 181))
    spread_y = max(1, area_h - 12)
    y = max(bar_h + 10, min(bar_h + area_h, bar_h + 14 + (i * 23) % spread_y))
    return x, y, default_w, win_h

def regression(send,wait):
    def keys(seq):
        for c in seq.split():
            send('sendkey '+c+' 35')
            time.sleep(.14)
    def snap(name):
        time.sleep(.35)
        send('screendump out/'+name+'.ppm')
        time.sleep(.2)
    # Isolate screenshots from earlier runs.
    for name in ['writer','shell','night','network','movie','motion']:
        dst=Path('out/'+name+'.ppm')
        dst.write_bytes(b'')
    keys('n t e s t ret ret h i')
    snap('writer')
    keys('f3 c a t spc t e s t ret')
    snap('shell')
    keys('c a l c spc 6 shift-8 7 ret')
    snap('calc')
    keys('w c spc t e s t ret')
    snap('words')
    keys('f4 2 ctrl-r f11 f12 f i l ret')
    snap('night')
    send('mouse_move 15 10')
    time.sleep(.2)
    send('mouse_button 1')
    time.sleep(.2)
    send('mouse_button 0')
    time.sleep(.3)
    keys('f10 ret ret ret')
    snap('network')
    keys('f1 n p i c ret ret p 1 spc 2 spc 1 spc 0 1 ret p 1 spc 2 spc 1 spc 1 0 f9 spc')
    snap('movie')
    keys('spc')
    snap('still')
    keys('right')
    snap('motion')
    keys('f5 f6 1 f3 c a l c spc 7 ret f6 1 f3 c a l c spc 7 ret f7 f8 spc')
    snap('alerts')
    from PIL import Image,ImageChops
    # Compare the rendered Writer and shell glyphs using the actual font masks.
    atlas=Path('out/font').read_bytes()
    def ink(name, app_idx, expected="hi"):
        img = Image.open('out/'+name+'.ppm').convert('L')
        W, H = img.size
        wx, wy, _, _ = win_pos(W, H, app_idx)
        x, y = wx + 24, wy + 100
        for ch in expected:
            off=(ord(ch)-32)*1153
            adv=atlas[off]
            hits, total = 0, 0
            peak = 255 if name=='writer' else 0
            for j in range(20):
                for k in range(1, adv):
                    luma=img.getpixel((x+k,y+j))
                    peak = min(peak, luma) if name=='writer' else max(peak, luma)
                    if atlas[off+1+j*32+k]>180:
                        total += 1
                        nb=[img.getpixel((x+k+dk,y+j+dj)) for dj in (-1,0,1) for dk in (-2,-1,0,1)]
                        if (min(nb)<145) if name=='writer' else (max(nb)>125):
                            hits += 1
            assert total > 0 and hits * 10 >= total * 9, (name, ch, hits, total, x, y, W, H)
            assert (peak < 100) if name=='writer' else (peak > 180), (name, ch, peak, x, y, W, H)
            x+=adv
    ink('writer', 1)
    ink('shell', 2)
    ink('calc', 2, '42')
    ink('words', 2, '1')
    def clip(name):
        img = Image.open('out/'+name+'.ppm')
        W, H = img.size
        wx, wy, ww, wh = win_pos(W, H, 8)
        return img.crop((wx + 24, wy + 100, wx + ww - 24, wy + wh - 56))
    assert ImageChops.difference(clip('still'),clip('motion')).getbbox()
    trace=Path('out/check-03.log').read_text()
    assert trace.count('ECHO')==4,trace
    assert trace.index('REMOVED')<trace.index('NOT_INSTALLED')<trace.rindex('INSTALLED')<trace.rindex('CALC_EXIT')
    for token in ['REMOVED','NOT_INSTALLED','INSTALLED','CALC_EXIT','WORDS_EXIT','PLAYBACK','WX','FAT12','CHECKSUM','FILE','Writer','EDIT','Terminal','SHELL','THEME','DESK','Search','Files','CLICK','Tasks','Software','Monitor','Alerts']:
        assert token in trace,(token,trace)
    assert '!' not in trace and 'PANIC' not in trace



