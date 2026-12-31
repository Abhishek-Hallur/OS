"""Generate a layered alpine dusk and dock glyph atlas from geometry."""
import numpy as np
from PIL import Image,ImageDraw
from pathlib import Path
out=Path('out')
def landscape():
    y,x=np.mgrid[:384,:512]
    rng=np.random.default_rng(26)
    def ramp(t,p):
        return np.stack([np.interp(t,[a for a,c in p],[(c>>s)&255 for a,c in p]) for s in (16,8,0)],axis=-1)
    r=np.hypot(x-416,y-110)
    im=ramp(y+.00085*(x-416)**2*-1,[(0,0x28366b),(80,0x9b76ae),(140,0xffac95),(178,0xffdbab)])
    im+=np.exp(-r/55)[...,None]*[53,36,9]
    im[r<31]=[255,238,197]
    im[(rng.random(x.shape)<.002)&(y<78)]=[242,218,231]
    def fractal(u):
        return sum(np.sin(u/(27/2**k)+k**3)*.52**k for k in range(7))
    for i,(a,b) in enumerate([(0xc07991,0xffb497),(0x885586,0xe49696),(0x523974,0xab7193),(0x342f65,0x7861a3),(0x232550,0x464783),(0x101f43,0x303862),(0x091530,0x1d294e)]):
        h=179+25*i+fractal(x+117*i)*(9+2*i)+32*np.sin(x/110+i*2.4)-abs(x-365)*.14
        mask=y>h
        im[mask]=ramp(y-h,[(0,a),(80,b)])[mask]
    (out/'dusk').write_bytes(np.clip(im+rng.normal(0,1,x.shape)[...,None],0,255).astype('uint8').tobytes())
landscape()
with (out/'glyph').open('wb') as f:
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
        f.write(im.resize((32,32),Image.Resampling.LANCZOS).tobytes())

# Original silent 4-second loop, YUV4MPEG2 monochrome.
with (out/'orbit.y4m').open('wb') as f:
    f.write(b'YUV4MPEG2 W144 H80 F20:1 Ip A1:1 Cmono\n')
    y,x=np.mgrid[:80,:144]
    rng=np.random.default_rng(17)
    stars=rng.random(x.shape)>.99
    for n in range(80):
        t=n*np.pi/40
        luma=20+160*stars+50*np.exp(-np.hypot(x-72,y-40)/27)
        for k in range(3):
            a=25+k*18
            u=x-72
            v=y-40-.24*u
            luma+=40*np.exp(-((np.hypot(u,3*v)-a)/1.6)**2)
            angle=(k+1)*t+k*2
            luma+=180*np.exp(-((u-a*np.cos(angle))**2+(v-a*np.sin(angle)/3)**2)/10)
        luma[np.hypot(x-72,y-40)<11]=233
        f.write(b'FRAME\n'+np.clip(luma,16,235).astype('uint8').tobytes())
