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
    trace=Path('out/boot.log').read_text()
    for token in ['FILE','Writer','EDIT','Terminal','SHELL','THEME','DESK','Search','Files','CLICK']:
        assert token in trace,(token,trace)
    assert '!' not in trace and 'PANIC' not in trace
