use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rustls::ServerConfig;

use crate::line::{Line, join};
use crate::lock::Locked;
use crate::rope::Rope;
use crate::{http, lock, note, rope, secret};

/// So many callers may stand at the door without having said for whom.
const AT_THE_DOOR: usize = 100;
/// So long may a caller be silent before saying it.
const PATIENCE: Duration = Duration::from_secs(5);
/// So many visitors may one laptop have at the same time.
const ON_ONE_ROPE: usize = 50;

struct Desk {
    door: Mutex<VecDeque<Arc<TcpStream>>>,
    /// Every laptop that is on the line, by its name.
    laptops: Mutex<HashMap<String, Laptop>>,
    paper: Arc<ServerConfig>,
    /// Print what passes through our hands.
    show: bool,
    /// What comes after the name of a laptop, such as `localhost`.
    domain: String,
}

#[derive(Clone)]
struct Laptop {
    rope: Arc<Rope>,
    /// The laptop opens the lock itself, and we pass on what we can't read.
    own_lock: bool,
}

pub fn run(address: &str, domain: &str, show: bool) -> io::Result<()> {
    let laptops = TcpListener::bind((address, 7400))?;
    let visitors = TcpListener::bind((address, 7643))?;
    let paper = lock::paper("server")?;
    println!("server: open for laptops and visitors at {address}");

    let desk = Desk {
        door: Mutex::default(),
        laptops: Mutex::default(),
        paper,
        show,
        domain: domain.to_string(),
    };
    thread::scope(|s| {
        s.spawn(|| {
            for visitor in arrivals(&visitors) {
                s.spawn(|| desk.visitor(visitor));
            }
        });
        for line in arrivals(&laptops) {
            s.spawn(|| desk.laptop(line));
        }
    });
    Ok(())
}

/// Everybody who comes. When the computer has no room for another line, we
/// wait a moment instead of asking again at once.
fn arrivals(at: &TcpListener) -> impl Iterator<Item = TcpStream> {
    at.incoming().filter_map(|who| {
        if who.is_err() {
            thread::sleep(Duration::from_millis(100));
        }
        who.ok()
    })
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
        println!("server: https://{name}.{}:7643 is open", self.domain);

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

    /// A visitor comes and stands at the door until we know for whom.
    fn visitor(&self, visitor: TcpStream) -> io::Result<()> {
        visitor.set_nodelay(true)?;
        visitor.set_read_timeout(Some(PATIENCE))?;
        let visitor = Arc::new(visitor);
        let mut door = self.door.lock().unwrap();
        door.push_back(visitor.clone());
        if door.len() > AT_THE_DOOR {
            // the one who has been silent for the longest time has to go
            door.pop_front().inspect(|oldest| oldest.hang_up());
        }
        drop(door);
        let wanted = lock::wanted(&*visitor);
        let mut door = self.door.lock().unwrap();
        door.retain(|other| !Arc::ptr_eq(other, &visitor));
        drop(door);

        let (host, heard) = wanted?;
        let name = http::name_in(&host.unwrap_or_default(), &self.domain);
        self.let_in(&visitor, &name.unwrap_or_default(), &heard)
    }

    /// We know the name now, and connect the visitor to the laptop.
    fn let_in(
        &self,
        visitor: &TcpStream,
        name: &str,
        heard: &[u8],
    ) -> io::Result<()> {
        let laptop = self.laptops.lock().unwrap().get(name).cloned();
        let full = laptop
            .as_ref()
            .is_some_and(|l| l.rope.visitors() >= ON_ONE_ROPE);
        if let Some(l) = &laptop
            && l.own_lock
            && !full
        {
            println!("server: a visitor for {name}, I can't read what it says");
            self.show(heard);
            visitor.set_read_timeout(None)?;
            let strand = l.rope.visitor()?;
            strand.write_all(heard)?;
            join(visitor, &strand);
            return Ok(());
        }

        let locked = Locked::called(visitor, &self.paper, heard)?;
        let head = http::read_head(&locked)?;
        visitor.set_read_timeout(None)?;
        let refuse = |status, text| {
            let more = "Cache-Control: no-store\r\n";
            locked.write_all(http::answer(status, more, text).as_bytes())?;
            locked.finish();
            Ok(())
        };
        let Some(laptop) = laptop else {
            let text = "No laptop with this name is on the line.\n";
            return refuse("404 Not Found", text);
        };
        if full {
            let text = "Too many visitors. Please try again.\n";
            return refuse("503 Service Unavailable", text);
        }
        if http::needs_warning(&head) {
            return refuse("200 OK", include_str!("../web/warning.html"));
        }
        println!("server: a visitor for {name}");
        self.show(&head);
        let strand = laptop.rope.visitor()?;
        strand.write_all(&head)?;
        join(&locked, &strand);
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
