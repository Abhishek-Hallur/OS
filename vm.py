"""Single CPU, no network or writable guest media. Bounded QEMU test."""
import subprocess as sp,os,time,sys
from pathlib import Path
os.chdir(Path(__file__).resolve().parent)
q=Path(os.getenv('LUMA_QEMU','C:/Program Files/qemu'))
log=Path('out/boot.log')
log.write_bytes(b'')
Path('out/firmware.fd').write_bytes((q/'share/edk2-i386-vars.fd').read_bytes()+(q/'share/edk2-x86_64-code.fd').read_bytes())
args=[q/'qemu-system-x86_64.exe','-accel','tcg,thread=single','-m','192','-smp','1','-nic','none','-no-reboot','-boot','d','-vga','std','-bios','out/firmware.fd','-cdrom','out/Luma.iso','-debugcon','file:out/boot.log','-monitor','stdio','-serial','none','-display','none']
if 'fault' in sys.argv:args[args.index('out/Luma.iso')]='out/Fault.iso'
if 'isolation' in sys.argv:args[args.index('out/Luma.iso')]='out/Isolation.iso'
if 'q35' in sys.argv:args.extend(['-machine','q35'])
if 'debug' in sys.argv: args.extend(['-d','int','-D','out/irq.log'])
if 'small' in sys.argv:args[args.index('192')]='96'
if 'run' in sys.argv:args[args.index('-display')+1]='sdl'
start=time.perf_counter()
p=sp.Popen(args,stdin=sp.PIPE,stdout=sp.DEVNULL,creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS)
def send(s):
    p.stdin.write((s+'\n').encode())
    p.stdin.flush()
def wait(mark):
    while mark not in log.read_text():
        if 'PANIC' in log.read_text() or '!' in log.read_text() or p.poll()!=None or time.perf_counter()-start>20: raise RuntimeError(log.read_text())
        time.sleep(.004)
    return round((time.perf_counter()-start)*1000)
try:
    if 'fault' in sys.argv:
        wait('IST1\nPAGE_FAULT address=0 error=0 rip=')
        sys.exit()
    entry,frame,timer=wait('ENTRY'),wait('FRAME'),wait('TIMER')
    print('entry',entry,'frame',frame,'timer',timer)
    wait('ECHO')
    if 'isolation' in sys.argv:
        wait('FAULTS_CONTAINED')
        wait('USER_OK')
        assert log.read_text().count('APP_STOP')==3
    if 'run' in sys.argv:
        try:p.wait(600)
        except sp.TimeoutExpired:pass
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
    if 'test' in sys.argv:
        import checks
        checks.regression(send,wait)
finally:
    if p.poll() is None:
        try:
            send('quit')
            p.wait(2)
        except (BrokenPipeError,sp.TimeoutExpired):
            p.kill()
            p.wait()
    print(log.read_text())



