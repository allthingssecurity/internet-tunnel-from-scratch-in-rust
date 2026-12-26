use std::collections::HashMap;
use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use rustls::ServerConfig;

use crate::line::{Line, join};
use crate::lock::Locked;
use crate::rope::Rope;
use crate::{http, lock, note, rope, secret};

struct Desk {
    /// Every laptop that is on the line, by its name.
    laptops: Mutex<HashMap<String, Laptop>>,
    paper: Arc<ServerConfig>,
    /// Print what passes through our hands.
    show: bool,
}

#[derive(Clone)]
struct Laptop {
    rope: Arc<Rope>,
    /// The laptop opens the lock itself, and we pass on what we can't read.
    own_lock: bool,
}

pub fn run(show: bool) -> io::Result<()> {
    let laptops = TcpListener::bind("127.0.0.1:7400")?;
    let visitors = TcpListener::bind("127.0.0.1:7643")?;
    let paper = lock::paper("server")?;
    println!("server: open for laptops and visitors");

    let desk = Desk {
        laptops: Mutex::default(),
        paper,
        show,
    };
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
        let line = Locked::called(line, &self.paper, &[])?;
        let said = note::read(&line)?;
        let (name, own_lock) = match said.split_once(' ') {
            Some((name, "own-lock")) => (name.to_string(), true),
            _ => (said, false),
        };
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
        let laptop = Laptop {
            rope: rope.clone(),
            own_lock,
        };
        let old = self.laptops.lock().unwrap().insert(name.clone(), laptop);
        if let Some(old) = old {
            println!("server: {name} has called again");
            old.rope.hang_up();
        }
        println!("server: https://{name}.localhost:7643 is open");

        // a laptop announces no visitors, so this waits until the rope breaks
        for _ in news {}
        let mut laptops = self.laptops.lock().unwrap();
        if laptops
            .get(&name)
            .is_some_and(|now| Arc::ptr_eq(&now.rope, &rope))
        {
            laptops.remove(&name);
            println!("server: {name} is gone");
        }
        Ok(())
    }

    /// A visitor comes. The first words of the call say to whom.
    fn visitor(&self, visitor: TcpStream) -> io::Result<()> {
        visitor.set_nodelay(true)?;
        let (host, heard) = lock::wanted(&visitor)?;
        let name = http::name_in(&host.unwrap_or_default());
        let name = name.unwrap_or_default();
        let laptop = self.laptops.lock().unwrap().get(&name).cloned();
        if let Some(Laptop {
            rope,
            own_lock: true,
        }) = laptop
        {
            println!("server: a visitor for {name}, I can't read what it says");
            self.show(&heard);
            let strand = rope.visitor()?;
            strand.write_all(&heard)?;
            join(&visitor, &strand);
            return Ok(());
        }

        let visitor = Locked::called(visitor, &self.paper, &heard)?;
        let head = http::read_head(&visitor)?;
        let Some(laptop) = laptop else {
            let text = "No laptop with this name is on the line.\n";
            let answer = http::answer("404 Not Found", "", text);
            visitor.write_all(answer.as_bytes())?;
            visitor.finish();
            return Ok(());
        };
        println!("server: a visitor for {name}");
        self.show(&head);
        let strand = laptop.rope.visitor()?;
        strand.write_all(&head)?;
        join(&visitor, &strand);
        Ok(())
    }

    /// Print the first bytes of a call, as far as they are letters.
    fn show(&self, bytes: &[u8]) {
        if self.show {
            let some = &bytes[..bytes.len().min(200)];
            println!(
                "{}",
                some.escape_ascii().to_string().replace("\\r\\n", "\n")
            );
        }
    }
}

fn good_name(name: &str) -> bool {
    (1..=30).contains(&name.len())
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}
