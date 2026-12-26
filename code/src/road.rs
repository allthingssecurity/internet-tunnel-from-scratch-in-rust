//! A long road on one laptop. Whoever calls port 7399 gets port 7400, but every
//! byte is on its way for some milliseconds, as if the server were far off.
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// Can anything pass at the moment? The Return key changes it.
static OPEN: AtomicBool = AtomicBool::new(true);

pub fn run(ms: &str) -> io::Result<()> {
    let ms = ms.parse().map_err(|_| io::Error::other("how many ms?"))?;
    let listener = TcpListener::bind("127.0.0.1:7399")?;
    println!("road: port 7399 leads to 7400, {ms} ms each way");
    println!("road: press Return to close it, and again to open it");
    thread::spawn(|| {
        for _ in io::stdin().lines() {
            let open = !OPEN.fetch_xor(true, Ordering::Relaxed);
            println!("road: {}", if open { "open" } else { "closed" });
        }
    });
    for near in listener.incoming().flatten() {
        thread::spawn(move || one_call(near, Duration::from_millis(ms)));
    }
    Ok(())
}

fn one_call(near: TcpStream, delay: Duration) -> io::Result<()> {
    wait_until(Instant::now());
    let far = TcpStream::connect("127.0.0.1:7400")?;
    near.set_nodelay(true)?;
    far.set_nodelay(true)?;
    // on a long road a call has to go there and back before anybody can speak
    wait_until(Instant::now() + delay * 2);
    let (near2, far2) = (near.try_clone()?, far.try_clone()?);
    thread::spawn(move || slowly(near2, far2, delay));
    slowly(far, near, delay);
    Ok(())
}

/// One long sleep often lasts too long. Many short ones are more exact.
fn wait_until(due: Instant) {
    while Instant::now() < due || !OPEN.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_micros(200));
    }
}

/// One thread reads and notes the time, another waits and then passes it on.
fn slowly(mut from: TcpStream, mut to: TcpStream, delay: Duration) {
    let (put, take) = mpsc::sync_channel::<(Instant, Vec<u8>)>(64);
    thread::spawn(move || {
        for (due, bytes) in take {
            wait_until(due);
            if to.write_all(&bytes).is_err() {
                break;
            }
        }
        let _ = to.shutdown(Shutdown::Write);
    });
    let mut some = [0; 16384];
    while let Ok(n @ 1..) = from.read(&mut some) {
        if put
            .send((Instant::now() + delay, some[..n].to_vec()))
            .is_err()
        {
            break;
        }
    }
}
