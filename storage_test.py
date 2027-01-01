"""Three independent VM boots using a fresh uniquely named test image."""
from pathlib import Path
import os,sys,subprocess as sp,uuid,zlib
os.chdir(Path(__file__).resolve().parent)
tag=uuid.uuid4().hex
disk=Path('out')/('test-'+tag+'.lfs')
assert not disk.exists()
def boot(phase,mark):
    r=sp.run([sys.executable,'-B','vm.py','volume',phase],env=dict(os.environ,LUMA_TEST_ID=tag),capture_output=True,text=True,timeout=45)
    trace=r.stdout
    print(phase,trace.splitlines()[:12])
    assert r.returncode==0 and mark in trace and 'SAVE_ERROR' not in trace,(trace,r.stderr)
    Path('out/'+phase+'.log').write_text(trace)
    return trace
trace=boot('record','EMPTY_VOLUME')
assert trace.count('COMMIT')==3
data=disk.read_bytes()
for seq,base,content in [(2,8,b'h'),(3,56,b'hi')]:
    h=data[base*512:][:512]
    b=data[(base+1)*512:][:23040]
    assert h[:8]==b'LUMA-FS1' and int.from_bytes(h[8:16],'little')==seq
    assert int.from_bytes(h[16:20],'little')==zlib.crc32(b)
    assert int.from_bytes(h[20:24],'little')==zlib.crc32(h[:20])
    rec=next(b[i:i+2080] for i in range(0,8*2080,2080) if b[i+4:i+8]==b'test')
    assert rec[32:32+int.from_bytes(rec[2:4],'little')]==content
boot('remount','RESTORED')
assert disk.read_bytes()==data
# VM stopped. Change exactly one byte in the newest test snapshot body.
assert disk.resolve()==Path.cwd()/disk and disk.stat().st_nlink==1
with disk.open('r+b') as f:
    f.seek(57*512)
    f.write(bytes([data[57*512]^1]))
boot('recover','RECOVERED')
from PIL import Image,ImageChops
from checks import win_pos
def crop(phase):
    with Image.open('out/'+phase+'.ppm') as image:
        x, y, _, _ = win_pos(*image.size, 2)
        return image.crop((x+24, y+100, x+50, y+120))
assert ImageChops.difference(crop('record'),crop('remount')).getbbox() is None
assert ImageChops.difference(crop('record'),crop('recover')).getbbox()
print('PASS: disk CRC, persisted readback and rollback')

