//! The little that we need to know about the language of the web.
use std::io;

use crate::line::Line;

/// A head that is longer than this is not worth waiting for.
const LONGEST: usize = 16 * 1024;

/// Read until the empty line that ends the head. If the first bytes of
/// something else have come along with it, they are in the result, too.
pub fn read_head(line: &dyn Line) -> io::Result<Vec<u8>> {
    let mut head = Vec::new();
    let mut some = [0; 4096];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = line.read(&mut some)?;
        if n == 0 || head.len() + n > LONGEST {
            return Err(io::Error::other("no proper head"));
        }
        head.extend(&some[..n]);
    }
    Ok(head)
}

/// Look up one line of the head by its name, such as `host`.
pub fn field(head: &[u8], name: &str) -> Option<String> {
    let head = String::from_utf8_lossy(head);
    for line in head.split("\r\n").skip(1).take_while(|l| !l.is_empty()) {
        if let Some((n, value)) = line.split_once(':')
            && n.eq_ignore_ascii_case(name)
        {
            return Some(value.trim().to_string());
        }
    }
    None
}

/// `Lunch.localhost:7600` is for the laptop called `lunch`, if our
/// servers are known as `localhost`.
pub fn name_in(host: &str, domain: &str) -> Option<String> {
    let host = host.split(':').next()?.to_ascii_lowercase();
    let name = host.strip_suffix(domain)?.strip_suffix('.')?;
    Some(name.to_string())
}

/// A browser that wants to show a page to a person, and has not seen our
/// warning yet. Programs such as curl are let through.
pub fn needs_warning(head: &[u8]) -> bool {
    let wants = field(head, "accept").unwrap_or_default();
    let cookies = field(head, "cookie").unwrap_or_default();
    head.starts_with(b"GET ")
        && wants.contains("text/html")
        && !cookies.split("; ").any(|c| c == "tokri-seen=1")
}

/// A whole answer: status, more lines for the head, and the text.
pub fn answer(status: &str, more: &str, text: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\n{more}Connection: close\r\n\r\n{text}",
        text.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_gets_the_warning() {
        let browser = "GET / HTTP/1.1\r\nAccept: text/html,*/*\r\n";
        let new = format!("{browser}\r\n");
        let seen = format!("{browser}Cookie: a=b; tokri-seen=1\r\n\r\n");
        assert!(needs_warning(new.as_bytes()));
        assert!(!needs_warning(seen.as_bytes()));
        assert!(!needs_warning(b"GET / HTTP/1.1\r\nAccept: */*\r\n\r\n"));
    }

    #[test]
    fn who_is_meant() {
        let head = b"GET / HTTP/1.1\r\nhOST: Lunch.localhost:7600\r\n\r\nx: y";
        let host = field(head, "host").unwrap();
        assert_eq!(name_in(&host, "localhost").unwrap(), "lunch");
        assert_eq!(field(head, "x"), None);
        assert_eq!(name_in("localhost:7600", "localhost"), None);
        assert_eq!(name_in("lunch.example.org", "localhost"), None);
    }
}
