use std::io;
use std::net::TcpListener;

/// Wait for one laptop and for one visitor, and connect the two.
pub fn run() -> io::Result<()> {
    let laptops = TcpListener::bind("127.0.0.1:7400")?;
    let visitors = TcpListener::bind("127.0.0.1:7600")?;

    println!("server: waiting for a laptop");
    let (line, _) = laptops.accept()?;
    println!("server: open for visitors at http://localhost:7600");
    let (visitor, _) = visitors.accept()?;
    println!("server: a visitor is here");

    crate::copy::both(&visitor, &line);
    println!("server: done");
    Ok(())
}
