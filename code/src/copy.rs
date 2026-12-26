use std::io;
use std::net::{Shutdown, TcpStream};
use std::thread;

/// Pass on what one side says to the other, in both directions, until both have finished.
pub fn both(a: &TcpStream, b: &TcpStream) {
    thread::scope(|s| {
        s.spawn(|| one_way(a, b));
        one_way(b, a);
    });
}

/// Pass on everything until the speaker has finished, and then say so.
fn one_way(mut from: &TcpStream, mut to: &TcpStream) {
    let _ = io::copy(&mut from, &mut to);
    let _ = to.shutdown(Shutdown::Write);
}
