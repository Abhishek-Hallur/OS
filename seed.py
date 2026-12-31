"""Build the tiny read-only FAT12 source for the initial RAM documents."""
from struct import pack_into
from pathlib import Path
def generate():
    image=bytearray(128*512)
    pack_into('<3s8sHBHBHHBHHHII3BI11s8s',image,0,b'\xeb\x3c\x90',b'LUMASEED',512,1,1,2,16,128,248,1,32,2,0,0,128,0,41,1,b'SESSION    ',b'FAT12   ')
    image[510:512]=b'\x55\xaa'
    table=bytearray(512)
    table[:3]=b'\xf8\xff\xff'
    # Non-contiguous allocation exercises FAT traversal even on small images.
    cluster=2
    for i,path in enumerate(sorted(Path('seed').glob('[01]-*'))):
        name=path.stem.split('-',1)[1]
        assert len(name)<=8
        data=path.read_text().encode('ascii')
        assert 0<len(data)<=2048
        key=(name.upper().ljust(8)+path.suffix[1:].upper().ljust(3)).encode()
        pack_into('<11sB14xHI',image,1536+32*i,key,32,cluster,len(data))
        for p in range(0,len(data),512):
            block=(4+cluster-2)*512
            piece=data[p:p+512]
            image[block:block+len(piece)]=piece
            nxt=cluster+3
            value=4095 if p+512>=len(data) else nxt
            k=cluster*3//2
            if cluster%2:
                table[k]|=(value&15)<<4
                table[k+1]=value>>4
            else:
                table[k]=value&255
                table[k+1]|=value>>8
            cluster=nxt
    image[512:1536]=table*2
    Path('out/seed.img').write_bytes(image)

