use std::io;

use crate::line::{Line, read_exact};

/// Write one short note, a line of text.
pub fn write(line: &dyn Line, note: &str) -> io::Result<()> {
    line.write_all(format!("{note}\n").as_bytes())
}

/// Read one short note, letter by letter, and nothing that comes after it.
pub fn read(line: &dyn Line) -> io::Result<String> {
    let mut note = String::new();
    let mut letter = [0];
    while note.len() < 100 {
        read_exact(line, &mut letter)?;
        if letter[0] == b'\n' {
            return Ok(note);
        }
        note.push(letter[0] as char);
    }
    Err(io::Error::other("this note is too long"))
}
