"""Single CPU, no network or writable guest media. Bounded QEMU test."""
import subprocess as sp,os,time,sys
from pathlib import Path
os.chdir(Path(__file__).resolve().parent)
q=Path(os.getenv('LUMA_QEMU','C:/Program Files/qemu'))
log=Path('out/boot.log')
log.write_bytes(b'')
Path('out/firmware.fd').write_bytes((q/'share/edk2-i386-vars.fd').read_bytes()+(q/'share/edk2-x86_64-code.fd').read_bytes())
args=[q/'qemu-system-x86_64.exe','-accel','tcg,thread=single','-m','192','-smp','1','-nic','none','-no-reboot','-boot','d','-vga','std','-bios','out/firmware.fd','-cdrom','out/Luma.iso','-debugcon','file:out/boot.log','-monitor','stdio','-serial','none','-display','none']
if 'debug' in sys.argv: args.extend(['-d','int','-D','out/irq.log'])
start=time.monotonic()
p=sp.Popen(args,stdin=sp.PIPE,stdout=sp.DEVNULL,creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS)
def send(s):
    p.stdin.write((s+'\n').encode())
    p.stdin.flush()
def wait(mark):
    while mark not in log.read_text():
        if '!' in log.read_text() or p.poll()!=None or time.monotonic()-start>20: raise RuntimeError(log.read_text())
        time.sleep(.02)
    return round((time.monotonic()-start)*1000)
try:
    print('entry',wait('ENTRY'),'frame',wait('FRAME'),'timer',wait('TIMER'))
    send('screendump out/desktop.ppm')
    time.sleep(.4)
    if 'test' in sys.argv:
        import checks
        checks.regression(send,wait)
finally:
    if p.poll()==None:
        send('screendump out/end.ppm')
        time.sleep(.3)
        send('quit')
        try:p.wait(2)
        except sp.TimeoutExpired:p.kill()
    print(log.read_text())



