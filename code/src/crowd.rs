//! Many callers who say nothing. A test for our own server, and it can
//! call no other: the address is fixed.
use std::io;
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

pub fn run(many: &str) -> io::Result<()> {
    let many: usize =
        many.parse().map_err(|_| io::Error::other("how many?"))?;
    let mut crowd = Vec::new();
    for _ in 0..many {
        crowd.push(TcpStream::connect("127.0.0.1:7643")?);
    }
    println!(
        "crowd: {} callers are on the line and say nothing",
        crowd.len()
    );
    thread::sleep(Duration::from_secs(20));
    Ok(())
}
