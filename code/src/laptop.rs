use std::io;
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use rustls::ServerConfig;

use crate::diary::Diary;
use crate::line::{Line, join};
use crate::lock::Locked;
use crate::rope::{self, Rope, Strand};
use crate::{http, lock, note, secret};

/// What the words on the command line ask for.
struct Wish {
    name: String,
    /// The port of your page.
    page: u16,
    /// Address and port of every server that we call.
    servers: Vec<(String, u16)>,
    /// The name that must stand on the paper of the server.
    domain: String,
    /// Name and password for the visitors, such as `meera:mango`.
    ask: Option<String>,
    /// The paper for our own lock, if the server is not to read anything.
    own_lock: Option<Arc<ServerConfig>>,
}

impl Wish {
    fn new(name: &str, page: &str, more: &[&str]) -> io::Result<Wish> {
        let page = page.parse().map_err(|_| io::Error::other("which port?"))?;
        let mut wish = Wish {
            name: name.into(),
            page,
            domain: "localhost".into(),
            servers: vec![("127.0.0.1".into(), 7400)],
            ask: None,
            own_lock: None,
        };
        for two in more.chunks(2) {
            match two {
                ["via", "road"] => wish.servers[0].1 = 7399,
                ["at", domain] => {
                    wish.servers = vec![(domain.to_string(), 7400)];
                    wish.domain = domain.to_string();
                }
                ["and", "two"] => wish.servers.push(("::1".into(), 7400)),
                ["ask", who] => wish.ask = Some(who.to_string()),
                ["own", "lock"] => wish.own_lock = Some(lock::paper("laptop")?),
                _ => return Err(io::Error::other("I don't know this wish")),
            }
        }
        Ok(wish)
    }
}

/// Serve everybody who comes, and call again whenever the rope breaks.
pub fn run(name: &str, page: &str, more: &[&str]) -> io::Result<()> {
    let wish = Arc::new(Wish::new(name, page, more)?);
    let secret = secret::find(name)?.ok_or_else(|| {
        io::Error::other(format!("first run: cargo run -q -- secret {name}"))
    })?;
    let diary = Arc::new(Diary::default());
    let (to_show, page) = (diary.clone(), wish.page);
    thread::spawn(move || {
        if let Err(why) = to_show.serve(page) {
            println!("laptop: no diary: {why}");
        }
    });

    for server in wish.servers.clone() {
        let (wish, secret) = (wish.clone(), secret.clone());
        let diary = diary.clone();
        thread::spawn(move || keep(&server, &wish, &secret, &diary));
    }
    loop {
        thread::park(); // the other threads do the work
    }
}

/// Keep a rope to one server, and call again whenever it breaks.
fn keep(
    server: &(String, u16),
    wish: &Arc<Wish>,
    secret: &str,
    diary: &Arc<Diary>,
) {
    let (name, address) = (&wish.name, &server.0);
    let mut pause = 1;
    loop {
        match call(server, wish, secret) {
            Ok(news) => {
                println!("laptop: {name} is open at {address}");
                let start = Instant::now();
                for strand in news {
                    let (wish, diary) = (wish.clone(), diary.clone());
                    thread::spawn(move || open(strand, &wish, &diary));
                }
                println!("laptop: the rope to {address} is broken");
                if start.elapsed() > Duration::from_secs(60) {
                    pause = 1;
                }
            }
            Err(why) => println!("laptop: {address}: {why}"),
        }
        println!("laptop: I call {address} again in {pause} s");
        thread::sleep(Duration::from_secs(pause) + a_little());
        pause = (pause * 2).min(30);
    }
}

/// Call the server, ask for the name, and solve the riddle.
fn call(
    (address, port): &(String, u16),
    wish: &Wish,
    secret: &str,
) -> io::Result<Receiver<Strand>> {
    let line = TcpStream::connect((address.as_str(), *port))?;
    rope::prepare(&line)?;
    let line = Locked::caller(line, &wish.domain)?;
    let own_lock = if wish.own_lock.is_some() {
        " own-lock"
    } else {
        ""
    };
    note::write(&line, &format!("{}{own_lock}", wish.name))?;
    let mut said = note::read(&line)?;
    if let Some(riddle) = said.strip_prefix("riddle ") {
        let riddle = format!("{} {riddle}", wish.name);
        note::write(&line, &secret::solve(secret, &riddle))?;
        said = note::read(&line)?;
    }
    if said != "ok" {
        return Err(io::Error::other(said));
    }
    Ok(Rope::new(Arc::new(line), 1).1)
}

/// Up to half a second, different every time.
fn a_little() -> Duration {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
    Duration::from_nanos(now.subsec_nanos() as u64 / 2)
}

/// If the lock is ours, open it before anything else.
fn open(strand: Strand, wish: &Wish, diary: &Diary) -> io::Result<()> {
    match &wish.own_lock {
        Some(paper) => serve(&Locked::called(strand, paper, &[])?, wish, diary),
        None => serve(&strand, wish, diary),
    }
}

/// One visitor: check the password, connect the strand to the page, and
/// write everything down.
fn serve(strand: &dyn Line, wish: &Wish, diary: &Diary) -> io::Result<()> {
    let visitor = diary.note(strand);
    let mut head = Vec::new();
    if let Some(who) = &wish.ask {
        head = http::read_head(&visitor)?;
        let right = format!("Basic {}", secret::base64(who));
        let given = http::field(&head, "authorization").unwrap_or_default();
        if !secret::same(&given, &right) {
            let more = "WWW-Authenticate: Basic realm=\"tokri\"\r\n";
            let text = "Please tell me your name and the password.\n";
            return say(&visitor, "401 Unauthorized", more, text);
        }
    }
    let Ok(page) = TcpStream::connect(("127.0.0.1", wish.page)) else {
        let text = "The laptop is on the line, but its page is not running.\n";
        return say(&visitor, "502 Bad Gateway", "", text);
    };
    Line::write_all(&page, &head)?;
    join(&visitor, &page);
    Ok(())
}

/// Answer without the page.
fn say(to: &dyn Line, status: &str, more: &str, text: &str) -> io::Result<()> {
    to.write_all(http::answer(status, more, text).as_bytes())?;
    to.finish();
    Ok(())
}
