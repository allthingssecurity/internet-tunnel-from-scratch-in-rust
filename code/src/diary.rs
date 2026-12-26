//! A page only for you: what has come up the rope, and a button to send
//! it to your page once more.
use std::io::{self, Read};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use crate::http;
use crate::line::Line;

/// We remember this much of one question, and this many questions.
const LONGEST: usize = 64 * 1024;
const MOST: usize = 50;

/// One question, and the beginning of what your page has answered.
#[derive(Default, Clone)]
struct Entry {
    number: usize,
    question: Vec<u8>,
    answer: Vec<u8>,
}

#[derive(Default)]
pub struct Diary {
    entries: Mutex<Vec<Entry>>,
}

/// A line that writes down what passes through it.
pub struct Noted<'a> {
    line: &'a dyn Line,
    entry: Mutex<Entry>,
    diary: &'a Diary,
}

impl Diary {
    pub fn note<'a>(&'a self, line: &'a dyn Line) -> Noted<'a> {
        Noted {
            line,
            entry: Mutex::default(),
            diary: self,
        }
    }

    fn keep(&self, mut entry: Entry) {
        let mut entries = self.entries.lock().unwrap();
        entry.number = entries.last().map_or(1, |e| e.number + 1);
        entries.push(entry);
        if entries.len() > MOST {
            entries.remove(0);
        }
    }
}

impl Line for Noted<'_> {
    fn read(&self, into: &mut [u8]) -> io::Result<usize> {
        let n = self.line.read(into)?;
        add(&mut self.entry.lock().unwrap().question, &into[..n]);
        Ok(n)
    }
    fn write_all(&self, bytes: &[u8]) -> io::Result<()> {
        add(&mut self.entry.lock().unwrap().answer, bytes);
        self.line.write_all(bytes)
    }
    fn finish(&self) {
        self.line.finish();
    }
    fn hang_up(&self) {
        self.line.hang_up();
    }
}

/// When the visitor has gone, the entry goes into the diary.
impl Drop for Noted<'_> {
    fn drop(&mut self) {
        self.diary
            .keep(std::mem::take(&mut self.entry.lock().unwrap()));
    }
}

/// Add as much as there is room for.
fn add(to: &mut Vec<u8>, bytes: &[u8]) {
    let room = LONGEST - to.len();
    to.extend(&bytes[..bytes.len().min(room)]);
}

impl Diary {
    /// Show the diary at http://localhost:7700.
    pub fn serve(&self, page: u16) -> io::Result<()> {
        let listener = TcpListener::bind("127.0.0.1:7700")?;
        println!("laptop: your diary is at http://localhost:7700");
        thread::scope(|s| {
            for browser in listener.incoming().flatten() {
                s.spawn(move || {
                    browser.set_read_timeout(Some(Duration::from_secs(10)))?;
                    let head = http::read_head(&browser)?;
                    let reply = self.reply(&head, page);
                    Line::write_all(&browser, reply.as_bytes())
                });
            }
        });
        Ok(())
    }

    fn reply(&self, head: &[u8], page: u16) -> String {
        // only the page that we have sent ourselves may ask us for anything
        if http::field(head, "host").as_deref() != Some("localhost:7700") {
            return http::answer("403 Forbidden", "", "not for you\n");
        }
        let head_text = String::from_utf8_lossy(head);
        if head_text.starts_with("GET / ") {
            return http::answer("200 OK", "", &self.page());
        }
        let number = head_text
            .strip_prefix("POST /again/")
            .and_then(|rest| rest.split(' ').next()?.parse().ok());
        let from = http::field(head, "origin");
        if let Some(number) = number
            && from.as_deref() == Some("http://localhost:7700")
        {
            self.again(number, page);
            return http::answer("303 See Other", "Location: /\r\n", "");
        }
        http::answer("404 Not Found", "", "nothing here\n")
    }

    /// Send a question to the page once more, byte for byte.
    fn again(&self, number: usize, page: u16) {
        let found = self
            .entries
            .lock()
            .unwrap()
            .iter()
            .find(|e| e.number == number)
            .cloned();
        let Some(mut entry) = found else { return };
        entry.answer = ask(page, &entry.question)
            .unwrap_or_else(|why| why.to_string().into_bytes());
        self.keep(entry);
    }

    fn page(&self) -> String {
        let mut text = include_str!("../web/diary.html").to_string();
        for e in self.entries.lock().unwrap().iter().rev() {
            let (question, answer) = (show(&e.question), show(&e.answer));
            text += &format!(
                "<section><form method=post action=/again/{}>\
                 <b>{}</b> <button>send again</button></form>\
                 <pre>{question}</pre><pre class=answer>{answer}</pre>\
                 </section>\n",
                e.number, e.number
            );
        }
        text
    }
}

/// Ask the page. If nothing comes for two seconds, stop waiting.
fn ask(page: u16, question: &[u8]) -> io::Result<Vec<u8>> {
    let line = TcpStream::connect(("127.0.0.1", page))?;
    line.set_read_timeout(Some(Duration::from_secs(2)))?;
    Line::write_all(&line, question)?;
    let mut answer = Vec::new();
    let _ = line.take(LONGEST as u64).read_to_end(&mut answer);
    Ok(answer)
}

/// The first part as text, with the three letters that a browser would
/// take for a command written in another way.
fn show(bytes: &[u8]) -> String {
    let some = &bytes[..bytes.len().min(1000)];
    String::from_utf8_lossy(some)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_sent_again_is_the_same() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let page = listener.local_addr().unwrap().port();
        let question: Vec<u8> = (0..=255).cycle().take(3000).collect();
        let diary = Diary::default();
        diary.keep(Entry {
            question: question.clone(),
            ..Entry::default()
        });
        thread::scope(|s| {
            s.spawn(|| diary.again(1, page));
            let mut got = vec![0; 3000];
            let mut line = listener.accept().unwrap().0;
            line.read_exact(&mut got).unwrap();
            assert_eq!(got, question);
        });
        assert_eq!(diary.entries.lock().unwrap().len(), 2);
    }

    #[test]
    fn strangers_get_nothing() {
        let diary = Diary::default();
        let try_it = |head: &str| {
            let head = head.replace('\n', "\r\n");
            diary.reply(head.as_bytes(), 1)[9..12].to_string()
        };
        assert_eq!(try_it("GET / HTTP/1.1\nHost: localhost:7700\n\n"), "200");
        assert_eq!(try_it("GET / HTTP/1.1\nHost: evil.example\n\n"), "403");
        let post = "POST /again/1 HTTP/1.1\nHost: localhost:7700\n";
        let bad = "Origin: http://evil.example\n\n";
        assert_eq!(try_it(&format!("{post}{bad}")), "404");
        let good = "Origin: http://localhost:7700\n\n";
        assert_eq!(try_it(&format!("{post}{good}")), "303");
    }

    #[test]
    fn a_command_becomes_plain_text() {
        assert_eq!(show(b"<script>"), "&lt;script&gt;");
    }
}
