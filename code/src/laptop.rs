use std::io;
use std::net::TcpStream;

/// Call the server, wait for a visitor, and connect the visitor to your page.
pub fn run() -> io::Result<()> {
    let line = TcpStream::connect("127.0.0.1:7400")?;
    println!("laptop: on the line, waiting for a visitor");

    line.peek(&mut [0])?;
    println!("laptop: here comes a question");
    let page = TcpStream::connect("127.0.0.1:7500")?;

    crate::copy::both(&line, &page);
    println!("laptop: done");
    Ok(())
}
