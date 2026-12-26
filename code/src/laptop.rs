use std::io;
use std::net::TcpStream;
use std::thread;

use crate::{copy, note};

/// Call the server and stay on the line. Call again for every visitor.
pub fn run(port: u16) -> io::Result<()> {
    let notes = TcpStream::connect(("127.0.0.1", port))?;
    note::write(&notes, "hello")?;
    println!("laptop: on the line, waiting for notes");
    loop {
        let said = note::read(&notes)?;
        println!("laptop: the note says: {said}");
        if let Some(number) = said.strip_prefix("visitor ") {
            let number = number.to_string();
            thread::spawn(move || fetch(port, &number));
        }
    }
}

/// Call again for one visitor, and connect that line to the page.
fn fetch(port: u16, number: &str) -> io::Result<()> {
    let line = TcpStream::connect(("127.0.0.1", port))?;
    note::write(&line, &format!("for {number}"))?;
    let page = TcpStream::connect("127.0.0.1:7500")?;
    copy::both(&line, &page);
    Ok(())
}
