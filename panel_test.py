"""QEMU-only desktop acceptance. No writable disk."""
from pathlib import Path
import time
from PIL import Image,ImageChops

def test(send):
    def keys(seq):
        for k in seq.split():
            send('sendkey '+k+' 40')
            time.sleep(.18)
    def capture(label):
        path=Path('out')/(label+'.ppm')
        path.write_bytes(b'')
        time.sleep(.4)
        send('screendump '+path.as_posix())
        for _ in range(40):
            time.sleep(.05)
            if path.stat().st_size>=1024*768*3:break
        with Image.open(path) as im:
            im.save('reports/'+label+'.png')
            return im.copy()
    keys('ctrl-g')
    menu=capture('menu')
    keys('6')
    quick=capture('controls')
    keys('4 5 2')
    night=capture('night-controls')
    w,h=quick.size
    assert ImageChops.difference(quick,night).crop((max(0,w-420),40,w,min(h,460))).getbbox()
    keys('esc f4')
    settings=capture('settings')
    keys('ctrl-o')
    overview=capture('overview')
    keys('2 ctrl-k 1 esc ctrl-k 8 ctrl-k 9')
    trace=Path('out/check-03.log').read_text()
    for marker in ('MENU','QUICK','MOTION','POINTER','PALETTE','OVERVIEW','Settings','Files','Monitor','Network'):
        assert marker in trace,marker
    assert not any(b in trace for b in ['PANIC','PAGE_FAULT','!'])
    assert ImageChops.difference(menu,overview).getbbox() and ImageChops.difference(settings,overview).getbbox()

