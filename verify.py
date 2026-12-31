"""Verify ISO -> EFI boot catalog -> FAT16 path -> exact PE payload."""
from pathlib import Path
from struct import unpack_from
import hashlib,os
os.chdir(Path(__file__).resolve().parent)
iso=Path('out/Luma-0.3.iso').read_bytes()
def number(data,index,fmt='<H'):return unpack_from(fmt,data,index)[0]
assert iso[32768:32775]==b'\x01CD001\x01'
assert number(iso,32768+80,'<I')*2048==len(iso)
cat=2048*number(iso,17*2048+71,'<I')
assert iso[cat+1]==239 and iso[cat+32]==136
assert sum(unpack_from('<16H',iso,cat))%65536==0
offset=2048*number(iso,cat+40,'<I')
fat=iso[offset:offset+512*number(iso,cat+38)]
assert len(fat)==512*number(fat,19)
assert fat[510:512]==b'\x55\xaa'
size=number(fat,22)*512
assert fat[512:512+size]==fat[512+size:512+2*size]
pos=512+2*size
start=pos+number(fat,17)*32
def block(c):return start+(c-2)*512
for name in (b'EFI        ',b'BOOT       ',b'BOOTX64 EFI'):
    pos=next(i for i in range(pos,pos+512,32) if fat[i:i+11]==name)
    length=number(fat,pos+28,'<I')
    cluster=number(fat,pos+26)
    pos=block(cluster)
seen=set()
image=bytearray()
while cluster<65528:
    assert cluster>=2 and cluster not in seen
    seen.add(cluster)
    image.extend(fat[block(cluster):block(cluster)+512])
    cluster=number(fat,512+2*cluster)
assert image[:length]==Path('out/BOOTX64.EFI').read_bytes()
pe=number(image,60,'<I')
assert number(image,pe+4)==0x8664 and number(image,pe+24+68)==10
print('UEFI image verified',hashlib.sha256(iso).hexdigest())

