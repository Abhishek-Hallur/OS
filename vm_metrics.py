"""Measure only the QEMU child created by this invocation."""
import ctypes as ct
from ctypes import wintypes
from pathlib import Path
import time,json

def sample(child):
    timers=ct.WinDLL('kernel32',use_last_error=True).GetProcessTimes
    timers.argtypes=[wintypes.HANDLE]+[ct.POINTER(ct.c_ulonglong)]*4
    timers.restype=wintypes.BOOL
    def cpu_seconds():
        parts=[ct.c_ulonglong() for _ in range(4)]
        if not timers(int(child._handle),*(ct.byref(x) for x in parts)):
            raise ct.WinError(ct.get_last_error())
        return (parts[2].value+parts[3].value)/1e7
    time.sleep(1)
    seconds=[]
    then=time.perf_counter()
    previous=cpu_seconds()
    for _ in range(3):
        time.sleep(5)
        assert child.poll() is None
        now=time.perf_counter()
        current=cpu_seconds()
        seconds.append(dict(elapsed_s=round(now-then,4),cpu_s=round(current-previous,5)))
        then,previous=now,current
    pct=100*sum(x['cpu_s'] for x in seconds)/sum(x['elapsed_s'] for x in seconds)
    data={'metric':'QEMU process time as percent of one logical host CPU','slices':seconds,'mean_pct':round(pct,3)}
    Path('reports/idle.json').write_text(json.dumps(data,indent=2)+'\n')
    print(data)

