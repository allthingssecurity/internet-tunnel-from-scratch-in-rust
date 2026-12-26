use std::io;
use std::net::TcpStream;
use std::sync::Arc;
use std::thread;

use crate::line::{Line, join};
use crate::rope::{Rope, Strand};
use crate::{http, note};

/// Call the server, ask for a name, and serve everybody who comes.
pub fn run(name: &str, page: &str, port: u16) -> io::Result<()> {
    let page = page.parse().map_err(|_| io::Error::other("which port?"))?;
    let line = TcpStream::connect(("127.0.0.1", port))?;
    line.set_nodelay(true)?;
    note::write(&line, name)?;
    let said = note::read(&line)?;
    if said != "ok" {
        return Err(io::Error::other(said));
    }
    let (_rope, news) = Rope::new(Arc::new(line), 1);
    println!("laptop: your page is at http://{name}.localhost:7600");
    for strand in news {
        thread::spawn(move || serve(&strand, page));
    }
    Err(io::Error::other("the rope is broken"))
}

/// One visitor: connect the strand to the page.
fn serve(strand: &Strand, page: u16) -> io::Result<()> {
    let Ok(page) = TcpStream::connect(("127.0.0.1", page)) else {
        let text = "The laptop is on the line, but its page is not running.\n";
        let answer = http::answer("502 Bad Gateway", "", text);
        strand.write_all(answer.as_bytes())?;
        strand.finish();
        return Ok(());
    };
    join(strand, &page);
    Ok(())
}
