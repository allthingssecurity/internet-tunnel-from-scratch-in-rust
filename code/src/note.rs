use std::io::{self, Read, Write};
use std::net::TcpStream;

/// Write one short note, a line of text.
pub fn write(mut line: &TcpStream, note: &str) -> io::Result<()> {
    line.write_all(format!("{note}\n").as_bytes())
}

/// Read one short note, letter by letter, and nothing that comes after it.
pub fn read(mut line: &TcpStream) -> io::Result<String> {
    let mut note = String::new();
    let mut letter = [0];
    while note.len() < 100 {
        line.read_exact(&mut letter)?;
        if letter[0] == b'\n' {
            return Ok(note);
        }
        note.push(letter[0] as char);
    }
    Err(io::Error::other("this note is too long"))
}
