use std::io;
use std::net::TcpStream;
use std::sync::Arc;
use std::thread;

use crate::line::join;
use crate::rope::{Rope, Strand};

/// Call the server once. Every visitor comes down the same line.
pub fn run(port: u16) -> io::Result<()> {
    let line = TcpStream::connect(("127.0.0.1", port))?;
    line.set_nodelay(true)?;
    let (_rope, news) = Rope::new(Arc::new(line), 1);
    println!("laptop: on the line, waiting for visitors");
    for strand in news {
        println!("laptop: a new visitor");
        thread::spawn(move || serve(&strand));
    }
    Err(io::Error::other("the rope is broken"))
}

fn serve(strand: &Strand) -> io::Result<()> {
    let page = TcpStream::connect("127.0.0.1:7500")?;
    join(strand, &page);
    Ok(())
}
