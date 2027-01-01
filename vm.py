"""Single CPU. Optional marked workspace-only virtual disk. No host devices."""
import subprocess as sp,os,time,sys
from pathlib import Path
os.chdir(Path(__file__).resolve().parent)
q=Path(os.getenv('LUMA_QEMU','C:/Program Files/qemu'))
log=Path('out/interactive-03.log' if 'run' in sys.argv else 'out/check-03.log')
log.write_bytes(b'')
Path('out/firmware-03.fd').write_bytes((q/'share/edk2-i386-vars.fd').read_bytes()+(q/'share/edk2-x86_64-code.fd').read_bytes())
args=[q/'qemu-system-x86_64.exe','-accel','tcg,thread=single','-m','192','-smp','1','-nic','none','-no-reboot','-boot','d','-vga','std','-bios','out/firmware-03.fd','-cdrom','out/Luma-0.3.iso','-debugcon','file:'+log.as_posix(),'-monitor','stdio','-serial','none','-display','none']
if ('run' in sys.argv or 'volume' in sys.argv) and 'volatile' not in sys.argv:
    # Never accept an arbitrary disk path. Automated tests have their own sandbox.
    disk=Path('out/session.lfs' if 'run' in sys.argv else 'out/test-volume.lfs')
    token=os.getenv('LUMA_TEST_ID')
    if token and 'volume' in sys.argv and 'run' not in sys.argv:
        if len(token)!=32 or not all(c in '0123456789abcdef' for c in token):raise ValueError('test id')
        disk=Path('out')/('test-'+token+'.lfs')
    marker=b'LUMA-VM-VOLUME-01\0'
    if disk.resolve()!=Path.cwd()/disk or disk.is_symlink():raise ValueError('unexpected disk path')
    if not disk.exists():
        with disk.open('xb') as f:
            f.write(marker)
            f.truncate(1048576)
    if not disk.is_file() or disk.stat().st_nlink!=1 or disk.stat().st_size!=1048576:raise ValueError('invalid volume')
    with disk.open('rb') as f:
        if f.read(len(marker))!=marker:raise ValueError('unmarked volume')
    args.extend(['-drive',f'file={disk.as_posix()},format=raw,if=none,id=local,cache=writeback',
                 '-device','virtio-blk-pci,drive=local,disable-modern=on,addr=06.0,serial=LUMA_LOCAL_V1'])
if 'fault' in sys.argv:args[args.index('out/Luma-0.3.iso')]='out/Fault.iso'
if 'isolation' in sys.argv:args[args.index('out/Luma-0.3.iso')]='out/Isolation.iso'
if 'q35' in sys.argv:args.extend(['-machine','q35'])
if 'debug' in sys.argv: args.extend(['-d','int','-D','out/irq.log'])
if 'smp' in sys.argv:args[args.index('-smp')+1]='2'
if 'small' in sys.argv:args[args.index('192')]='96'
if 'run' in sys.argv:args[args.index('-display')+1]='sdl'
start=time.perf_counter()
p=sp.Popen(args,stdin=sp.PIPE,stdout=sp.DEVNULL,creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS)
def send(s):
    p.stdin.write((s+'\n').encode())
    p.stdin.flush()
def wait(mark):
    deadline=time.perf_counter()+20
    while mark not in log.read_text():
        if 'PANIC' in log.read_text() or '!' in log.read_text() or p.poll()!=None or time.perf_counter()>deadline: raise RuntimeError(f'missing {mark!r}\n'+log.read_text())
        time.sleep(.004)
    return round((time.perf_counter()-start)*1000)

def volume_key(key):
    # A burst of queued keys can share one guest redraw and disk commit.
    # Wait for the guest to finish this key before queuing the next one.
    presented = log.read_text().count('PRESENT\n')
    send('sendkey '+key+' 35')
    deadline = time.perf_counter() + 4
    time.sleep(.06)
    while log.read_text().count('PRESENT\n') <= presented:
        if p.poll() is not None or time.perf_counter() > deadline:
            raise RuntimeError('missing presentation for '+key+'\n'+log.read_text())
        time.sleep(.01)
try:
    if 'fault' in sys.argv:
        wait('IST1\nPAGE_FAULT address=0 error=0 rip=')
        sys.exit()
    entry,frame,timer=wait('ENTRY'),wait('FRAME'),wait('TIMER')
    print('entry',entry,'frame',frame,'timer',timer)
    wait('ECHO')
    if 'smp' in sys.argv:
        wait('AP1_TSS')
        wait('CROSS_IPC_OK')
        wait('AP1_THREAD_OK')
        wait('AP1_WORK')
    if 'isolation' in sys.argv:
        wait('IPC_OK')
        wait('THREAD_OK')
        wait('THREAD_REUSE_OK')
        wait('POOL_OK')
        wait('VMM_OK')
        wait('ELF_OK')
        wait('ELF_LOAD_OK')
        wait('ACCESS_OK')
        wait('LINUX_ABI_OK')
        wait('LINUX_SYSCALLS_OK')
        wait('DISP_PROTO_OK')
        wait('FILE_COMMANDS_OK')
        wait('FAULTS_CONTAINED')
        wait('WRITER_CRASH_SAFE')
        wait('GUI_CRASH_SAFE')
        wait('GUI_LOAD_ROLLBACK_OK')
        wait('USER_OK')
        wait('CODEC_OK')
        wait('ROUNDTRIPS_512')
        wait('SYSCALL_OK')
        wait('VOLUME_UNIT_OK')
        assert log.read_text().count('APP_STOP')==3
    if 'run' in sys.argv:
        try:p.wait(600)
        except sp.TimeoutExpired:pass
        sys.exit()
    if 'idle' in sys.argv:
        import vm_metrics
        vm_metrics.sample(p)
        if any(x in log.read_text() for x in ('PANIC','PAGE_FAULT','!')):raise RuntimeError(log.read_text())
        sys.exit()
    if 'bench' in sys.argv:
        before=time.perf_counter()
        send('sendkey f3 35')
        wait('PRESENT')
        latency=round((time.perf_counter()-before)*1000)
        with Path('out/bench.csv').open('a') as f:f.write(f"{args[args.index('-m')+1]},{entry},{frame},{frame-entry},{latency}\n")
        print('latency',latency)
        sys.exit()
    send('screendump out/desktop.ppm')
    time.sleep(.4)
    for phase in ('record','remount','recover'):
        if phase in sys.argv and 'volume' in sys.argv:
            seq='n t e s t ret ret h i ' if phase=='record' else ''
            for c in (seq+'f3 c a t spc t e s t ret').split():
                volume_key(c)
            wait('SHELL')
            time.sleep(.4)
            send('screendump out/'+phase+'.ppm')
            time.sleep(.25)
    if 'volume' in sys.argv:
        sequences={
            'configure':'c p f4 2 f6 1',
            'locked':'ret x f3 c a l c spc 1 ret',
            'reinstall':'p f6 1 f3 c a l c spc 2 ret',
        }
        for phase,seq in sequences.items():
            if phase in sys.argv:
                for key in seq.split():
                    volume_key(key)
                time.sleep(.35)
        if 'display-denied' in sys.argv:
            import recovery_test
            recovery_test.try_display_save(send, volume_key, wait)
    if 'panels' in sys.argv:
        import panel_test
        panel_test.test(send,volume_key)
    if 'test' in sys.argv:
        import checks
        checks.regression(send,volume_key)
        if 'smp' in sys.argv:assert log.read_text().count('AP1_WORK')==4
finally:
    if p.poll() is None:
        try:
            send('quit')
            p.wait(2)
        except (BrokenPipeError,sp.TimeoutExpired):
            p.kill()
            p.wait()
    print(log.read_text())







