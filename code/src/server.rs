use std::collections::HashMap;
use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::thread;

use crate::{copy, note};

/// What the server has to remember.
#[derive(Default)]
struct Desk {
    /// The line for the notes, once a laptop has called.
    notes: Mutex<Option<TcpStream>>,
    /// The visitors who are waiting for the laptop to call again.
    waiting: Mutex<HashMap<u32, TcpStream>>,
}

pub fn run() -> io::Result<()> {
    let laptops = TcpListener::bind("127.0.0.1:7400")?;
    let visitors = TcpListener::bind("127.0.0.1:7600")?;
    println!("server: visitors may come to http://localhost:7600");

    let desk = Desk::default();
    thread::scope(|s| {
        s.spawn(|| {
            for (number, visitor) in (1..).zip(visitors.incoming().flatten()) {
                desk.visitor(number, visitor);
            }
        });
        for line in laptops.incoming().flatten() {
            s.spawn(|| desk.laptop(line));
        }
    });
    Ok(())
}

impl Desk {
    /// Let the visitor wait, and send the laptop a note.
    fn visitor(&self, number: u32, visitor: TcpStream) {
        println!("server: visitor {number} is here");
        self.waiting.lock().unwrap().insert(number, visitor);
        if let Some(notes) = &*self.notes.lock().unwrap() {
            let _ = note::write(notes, &format!("visitor {number}"));
        }
    }

    /// The laptop calls, either for the first time or for one visitor.
    fn laptop(&self, line: TcpStream) -> io::Result<()> {
        let said = note::read(&line)?;
        if said == "hello" {
            println!("server: a laptop has called");
            *self.notes.lock().unwrap() = Some(line);
        } else if let Some(number) = said.strip_prefix("for ") {
            let number = number.parse().unwrap_or(0);
            let visitor = self.waiting.lock().unwrap().remove(&number);
            if let Some(visitor) = visitor {
                copy::both(&visitor, &line);
            }
        }
        Ok(())
    }
}
