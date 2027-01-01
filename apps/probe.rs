#![no_std]
#![no_main]
mod abi;
mod services;
use services::*;

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut buf = [0u8; 16];
    assert!(version() == 1 && ticks() >= 0 && size() == 3);
    assert!(read_at(1, &mut buf) == Ok(2) && &buf[..2] == b"bc");
    assert!(read_at(usize::MAX, &mut buf) == Ok(0));
    assert!(close() == 0 && close() == -9 && read_at(0, &mut buf) == Err(-9));
    unsafe {
        assert!(call(99, 0, 0, 0) == -38 && call(6, 0, 17, 2) == -22);
        let p = call(6, 0, 16, 2) as usize;
        assert!(p == 0x100120000 && call(6, 0, 1, 2) == -12);
        let ptr = (p + 65535) as *mut u8;
        assert!(ptr.read_volatile() == 0);
        ptr.write_volatile(83);
        assert!(call(7, p, 16, 1) == 0 && ptr.read_volatile() == 83);
        assert!(call(7, p + 1, 1, 1) == -22 && call(7, p, 16, 3) == -22);
        assert!(call(8, p, 16, 0) == 0 && call(8, p, 1, 0) == -22);
        assert!(call(6, 0, 16, 2) == p as isize && ptr.read_volatile() == 0);
        ptr.write_volatile(77);
    }

    // Exercise handles, rights attenuation, IPC FIFO backpressure, transfer,
    // cancellation, peer-close and close-on-exit across repeated invocations.
    let (a, b) = ipc_create(RIGHT_IPC_DEFAULT, RIGHT_IPC_DEFAULT).unwrap();
    assert!(handle_rights(a) == RIGHT_IPC_DEFAULT as isize);
    assert!(handle_attenuate(a, RIGHT_IPC_SEND | RIGHT_CLOSE) == 0);
    assert!(handle_attenuate(a, RIGHT_IPC_DEFAULT) == -13);
    assert!(ipc_recv(a, &mut buf, 0) == Err(-13));

    for i in 0..8u8 {
        assert!(ipc_send(a, &[i + 10], 0) == Ok(1));
    }
    assert!(ipc_send(a, &[99], 0) == Err(-11));
    for i in 0..8u8 {
        assert!(ipc_recv(b, &mut buf, 0) == Ok((1, None)) && buf[0] == i + 10);
    }
    assert!(ipc_recv(b, &mut buf, 0) == Err(-11));
    let t0 = ticks();
    assert!(ipc_recv(b, &mut buf, 2) == Err(-110));
    assert!(ticks() - t0 >= 2);
    assert!(ipc_cancel(b) == 0 && ipc_recv(b, &mut buf, 0) == Err(-125));

    // Transfer a fresh handle through a full-rights channel pair.
    let (c, d) = ipc_create(RIGHT_IPC_DEFAULT, RIGHT_IPC_DEFAULT).unwrap();
    let (e, f) = ipc_create(RIGHT_IPC_DEFAULT, RIGHT_IPC_DEFAULT).unwrap();
    assert!(ipc_send(c, b"m", f) == Ok(1));
    assert!(handle_rights(f) == -9);
    let Ok((1, Some(moved))) = ipc_recv(d, &mut buf, 0) else {
        abi::reply("XFER_FAIL")
    };
    assert!(buf[0] == b'm');
    assert!(ipc_send(moved, b"ok", 0) == Ok(2));
    assert!(ipc_recv(e, &mut buf, 0) == Ok((2, None)) && &buf[..2] == b"ok");
    assert!(close_handle(moved) == 0 && close_handle(moved) == -9);
    assert!(ipc_send(e, b"z", 0) == Err(-32) && ipc_recv(e, &mut buf, 0) == Err(-32));
    assert!(close_handle(e) == 0 && close_handle(c) == 0 && close_handle(d) == 0);
    // Intentionally leave (a, b) open so close-on-exit is tested on all 32 runs.
    abi::reply("OK")
}
