use std::collections::HashMap;
use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::line::{Line, join};
use crate::rope::Rope;
use crate::{http, note, rope, secret};

/// Every laptop that is on the line, by its name.
#[derive(Default)]
struct Desk {
    laptops: Mutex<HashMap<String, Arc<Rope>>>,
}

pub fn run() -> io::Result<()> {
    let laptops = TcpListener::bind("127.0.0.1:7400")?;
    let visitors = TcpListener::bind("127.0.0.1:7600")?;
    println!("server: open for laptops and visitors");

    let desk = Desk::default();
    thread::scope(|s| {
        s.spawn(|| {
            for visitor in visitors.incoming().flatten() {
                s.spawn(|| desk.visitor(visitor));
            }
        });
        for line in laptops.incoming().flatten() {
            s.spawn(|| desk.laptop(line));
        }
    });
    Ok(())
}

impl Desk {
    /// A laptop calls and says which name it wants.
    fn laptop(&self, line: TcpStream) -> io::Result<()> {
        rope::prepare(&line)?;
        let name = note::read(&line)?;
        if !good_name(&name) {
            return note::write(&line, "please use a to z, 0 to 9 and -");
        }
        let riddle = secret::riddle()?;
        note::write(&line, &format!("riddle {riddle}"))?;
        let answer = note::read(&line)?;
        // whoever has no secret here gets a riddle all the same
        let known = secret::find(&name)?.unwrap_or(secret::riddle()?);
        let right = secret::solve(&known, &format!("{name} {riddle}"));
        if !secret::same(&answer, &right) {
            println!("server: somebody tried to be {name}");
            return note::write(&line, "wrong secret");
        }
        note::write(&line, "ok")?;

        let (rope, news) = Rope::new(Arc::new(line), 2);
        let old = self
            .laptops
            .lock()
            .unwrap()
            .insert(name.clone(), rope.clone());
        if let Some(old) = old {
            println!("server: {name} has called again");
            old.hang_up();
        }
        println!("server: http://{name}.localhost:7600 is open");

        // a laptop announces no visitors, so this waits until the rope breaks
        for _ in news {}
        let mut laptops = self.laptops.lock().unwrap();
        if laptops
            .get(&name)
            .is_some_and(|now| Arc::ptr_eq(now, &rope))
        {
            laptops.remove(&name);
            println!("server: {name} is gone");
        }
        Ok(())
    }

    /// A visitor comes. The head of the question says to whom.
    fn visitor(&self, visitor: TcpStream) -> io::Result<()> {
        visitor.set_nodelay(true)?;
        let head = http::read_head(&visitor)?;
        let host = http::field(&head, "host").unwrap_or_default();
        let name = http::name_in(&host).unwrap_or_default();
        let rope = self.laptops.lock().unwrap().get(&name).cloned();
        let Some(rope) = rope else {
            let text = "No laptop with this name is on the line.\n";
            let answer = http::answer("404 Not Found", "", text);
            return Line::write_all(&visitor, answer.as_bytes());
        };
        println!("server: a visitor for {name}");
        let strand = rope.visitor()?;
        strand.write_all(&head)?;
        join(&visitor, &strand);
        Ok(())
    }
}

fn good_name(name: &str) -> bool {
    (1..=30).contains(&name.len())
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}
