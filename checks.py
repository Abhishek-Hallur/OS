from pathlib import Path
import time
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
    keys('f9 spc')
    snap('movie')
    snap('motion')
    keys('spc')
    keys('f5 f6 f7 f8 spc')
    snap('alerts')
    from PIL import Image,ImageChops
    # Compare the rendered Writer and shell glyphs using the actual font masks.
    atlas=Path('out/font').read_bytes()
    def ink(name,x,y):
        img=Image.open('out/'+name+'.ppm').convert('L')
        for ch in 'hi':
            off=(ord(ch)-32)*1153
            for j in range(20):
                for k in range(1,atlas[off]):
                    mask=atlas[off+1+j*32+k]
                    luma=img.getpixel((x+k,y+j))
                    if mask>220:assert luma<100 if name=='writer' else luma>180,(name,x,y)
            x+=atlas[off]
    ink('writer',186,223)
    ink('shell',239,260)
    box=(250,300,605,436)
    def clip(name):return Image.open('out/'+name+'.ppm').crop(box)
    assert ImageChops.difference(clip('movie'),clip('motion')).getbbox()
    trace=Path('out/boot.log').read_text()
    assert trace.count('ECHO')==4,trace
    for token in ['WX','FAT12','CHECKSUM','FILE','Writer','EDIT','Terminal','SHELL','THEME','DESK','Search','Files','CLICK','Tasks','Software','Monitor','Alerts']:
        assert token in trace,(token,trace)
    assert '!' not in trace and 'PANIC' not in trace

