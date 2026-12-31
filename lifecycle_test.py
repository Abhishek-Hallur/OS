"""Test durable metadata and package removal over three fresh QEMU sessions."""
from pathlib import Path
import subprocess as sp, os, sys, uuid, zlib
os.chdir(Path(__file__).resolve().parent)
tag=uuid.uuid4().hex
disk=Path('out')/('test-'+tag+'.lfs')
assert not disk.exists()
def boot(phase):
    r=sp.run([sys.executable,'-B','vm.py','volume',phase],env=dict(os.environ,LUMA_TEST_ID=tag),capture_output=True,text=True,timeout=50)
    trace=r.stdout
    assert r.returncode==0 and 'VIRTIO_BLK' in trace and 'SAVE_ERROR' not in trace,(trace,r.stderr)
    Path('reports/'+phase+'.log').write_text(trace)
    data=disk.read_bytes()
    snapshots=[]
    for base in (8,56):
        head=data[base*512:][:512]
        body=data[(base+1)*512:][:23040]
        if head[:8]!=b'LUMA-FS1':continue
        assert zlib.crc32(head[:20])==int.from_bytes(head[20:24],'little')
        assert zlib.crc32(body)==int.from_bytes(head[16:20],'little')
        snapshots.append((int.from_bytes(head[8:16],'little'),body))
    seq,body=max(snapshots)
    print(phase,seq,trace.count('COMMIT'))
    return body,trace
body,trace=boot('configure')
assert body[1]==6 and body[16640]==1 and 'REMOVED' in trace
assert int.from_bytes(body[28:30],'little')<int.from_bytes(body[2:4],'little')
assert not any(body[16896:19968])
locked,trace=boot('locked')
assert body==locked and 'NOT_INSTALLED' in trace and 'EDIT' not in trace and 'Alerts' in trace
updated,trace=boot('reinstall')
assert 'CALC_EXIT' in trace and updated[1]==4 and updated[16896:19968]==Path('out/calc.exe').read_bytes().ljust(3072,b'\0')
print('PASS: compressed attribute, lock enforcement, theme and package persistence')

