//! Two ready-made pages. They stand for whatever you have on your laptop.
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

pub const LUNCH: &str = include_str!("../web/lunch.html");
pub const GARDEN: &str = include_str!("../web/garden.html");

pub fn serve(port: u16, text: &'static str) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!("your page is at http://localhost:{port}");
    for browser in listener.incoming().flatten() {
        // a browser may open a second line and say nothing on it
        std::thread::spawn(move || answer(&browser, text));
    }
    Ok(())
}

fn answer(mut browser: &TcpStream, text: &str) -> io::Result<()> {
    browser.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(browser);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut length = 0;
    loop {
        let mut field = String::new();
        if reader.read_line(&mut field)? == 0 || field.trim().is_empty() {
            break;
        }
        if let Some(n) = field.to_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse().unwrap_or(0);
        }
    }
    if first.starts_with("POST /paid ") && length <= 1000 {
        let mut order = vec![0; length];
        reader.read_exact(&mut order)?;
        println!("paid: {}", String::from_utf8_lossy(&order));
        return browser.write_all(b"HTTP/1.1 200 OK\r\n\r\nthank you\n");
    }
    if first.starts_with("GET / ") {
        println!("somebody is looking at your page");
    }
    if first.starts_with("GET /film ") {
        return film(browser);
    }
    browser.write_all(reply(&first, text).as_bytes())
}

/// Fifty million bytes, as a stand-in for the film of your holiday.
fn film(mut browser: &TcpStream) -> io::Result<()> {
    println!("somebody has started the film");
    write!(
        browser,
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\
         Content-Length: 50000000\r\nConnection: close\r\n\r\n"
    )?;
    for _ in 0..5000 {
        browser.write_all(&[b'.'; 10_000])?;
    }
    Ok(())
}

fn reply(first: &str, text: &str) -> String {
    let (status, body) = match first.starts_with("GET / ") {
        true => ("200 OK", text),
        false => ("404 Not Found", "there is only one page here\n"),
    };
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_page_and_nothing_else() {
        assert!(reply("GET / HTTP/1.1", LUNCH).contains("Lunch on Friday"));
        assert!(
            reply("GET /secret HTTP/1.1", LUNCH).starts_with("HTTP/1.1 404")
        );
    }
}
