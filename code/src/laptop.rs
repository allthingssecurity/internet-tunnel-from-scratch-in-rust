use std::io;
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use crate::diary::Diary;
use crate::line::{Line, join};
use crate::rope::{self, Rope, Strand};
use crate::{http, note};

/// Serve everybody who comes, and call again whenever the rope breaks.
pub fn run(name: &str, page: &str, port: u16) -> io::Result<()> {
    let page = page.parse().map_err(|_| io::Error::other("which port?"))?;
    let diary = Arc::new(Diary::default());
    let to_show = diary.clone();
    thread::spawn(move || {
        if let Err(why) = to_show.serve(page) {
            println!("laptop: no diary: {why}");
        }
    });

    let mut pause = 1;
    loop {
        match call(name, port) {
            Ok(news) => {
                println!("laptop: http://{name}.localhost:7600 is open");
                let start = Instant::now();
                for strand in news {
                    let diary = diary.clone();
                    thread::spawn(move || serve(&strand, page, &diary));
                }
                println!("laptop: the rope is broken");
                if start.elapsed() > Duration::from_secs(60) {
                    pause = 1;
                }
            }
            Err(why) => println!("laptop: {why}"),
        }
        println!("laptop: I call again in {pause} s");
        thread::sleep(Duration::from_secs(pause) + a_little());
        pause = (pause * 2).min(30);
    }
}

/// Call the server and ask for the name.
fn call(name: &str, port: u16) -> io::Result<Receiver<Strand>> {
    let line = TcpStream::connect(("127.0.0.1", port))?;
    rope::prepare(&line)?;
    note::write(&line, name)?;
    let said = note::read(&line)?;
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

/// One visitor: connect the strand to the page, and write it down.
fn serve(strand: &Strand, page: u16, diary: &Diary) -> io::Result<()> {
    let Ok(page) = TcpStream::connect(("127.0.0.1", page)) else {
        let text = "The laptop is on the line, but its page is not running.\n";
        let answer = http::answer("502 Bad Gateway", "", text);
        strand.write_all(answer.as_bytes())?;
        strand.finish();
        return Ok(());
    };
    join(&diary.note(strand), &page);
    Ok(())
}
