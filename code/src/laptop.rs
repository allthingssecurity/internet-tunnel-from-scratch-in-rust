use std::io;
use std::net::TcpStream;

use crate::rope::Rope;

/// Call the server once. Every visitor comes down the same line.
pub fn run(port: u16) -> io::Result<()> {
    let rope = Rope::new(TcpStream::connect(("127.0.0.1", port))?)?;
    println!("laptop: on the line, waiting for visitors");
    loop {
        let (who, bytes) = rope.receive()?;
        if !rope.knows(who) && !bytes.is_empty() {
            println!("laptop: visitor {who} is new");
            rope.tie(who, TcpStream::connect("127.0.0.1:7500")?);
        }
        rope.deliver(who, &bytes);
    }
}
