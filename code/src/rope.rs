//! One line that many visitors share. The slips follow the public
//! description of yamux: github.com/hashicorp/yamux, spec.md
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use crate::line::{Line, read_exact};

/// How much may be on its way to a visitor who has not read anything yet.
pub const ALLOWANCE: u32 = 256 * 1024;
/// Every side sends a ping this often.
const BEAT: Duration = Duration::from_secs(2);
/// After so much silence the rope counts as broken.
const SILENCE: Duration = Duration::from_secs(6);
/// The largest piece that goes on one slip.
const PIECE: usize = 16 * 1024;

// what kind of slip it is
const DATA: u8 = 0;
const MORE: u8 = 1;
const PING: u8 = 2;
// marks on a slip
const NEW: u16 = 1;
const WELCOME: u16 = 2;
const FINISHED: u16 = 4;
const BROKEN: u16 = 8;

/// Get a new line ready: no waiting for more letters before a small slip
/// goes out, and an error instead of endless silence.
pub fn prepare(line: &TcpStream) -> io::Result<()> {
    line.set_nodelay(true)?;
    line.set_read_timeout(Some(SILENCE))?;
    line.set_write_timeout(Some(SILENCE))
}

/// The first twelve bytes of every slip.
#[derive(Debug, PartialEq, Clone, Copy)]
struct Head {
    kind: u8,
    marks: u16,
    who: u32,
    length: u32,
}

impl Head {
    fn to_bytes(self) -> [u8; 12] {
        let mut b = [0; 12];
        b[1] = self.kind;
        b[2..4].copy_from_slice(&self.marks.to_be_bytes());
        b[4..8].copy_from_slice(&self.who.to_be_bytes());
        b[8..].copy_from_slice(&self.length.to_be_bytes());
        b
    }

    fn from_bytes(b: [u8; 12]) -> io::Result<Head> {
        if b[0] != 0 {
            return Err(io::Error::other("this is not one of our slips"));
        }
        Ok(Head {
            kind: b[1],
            marks: u16::from_be_bytes([b[2], b[3]]),
            who: u32::from_be_bytes([b[4], b[5], b[6], b[7]]),
            length: u32::from_be_bytes([b[8], b[9], b[10], b[11]]),
        })
    }
}

/// What we know about one visitor.
struct Visitor {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    /// Bytes that have come over the rope and that nobody has read yet.
    basket: VecDeque<u8>,
    /// How many bytes we may still send.
    allowance: u32,
    they_finished: bool,
    we_finished: bool,
    broken: bool,
}

impl Visitor {
    /// Change the state, and wake everybody who is waiting for a change.
    fn change(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.state.lock().unwrap());
        self.changed.notify_all();
    }
}

pub struct Rope {
    line: Arc<dyn Line>,
    /// Slips on their way to the thread that writes.
    out: Sender<Vec<u8>>,
    /// None as soon as the rope is broken.
    visitors: Mutex<Option<HashMap<u32, Arc<Visitor>>>>,
    /// The number for the next visitor that we announce.
    next: Mutex<u32>,
}

impl Rope {
    /// Start three threads: one writes, one reads, one sends pings. New visitors
    /// that the other side announces come out of the receiver.
    /// `first` is 1 for the side that has called, and 2 for the other.
    pub fn new(
        line: Arc<dyn Line>,
        first: u32,
    ) -> (Arc<Rope>, Receiver<Strand>) {
        let (out, slips) = mpsc::channel::<Vec<u8>>();
        let rope = Arc::new(Rope {
            line: line.clone(),
            out,
            visitors: Mutex::new(Some(HashMap::new())),
            next: Mutex::new(first),
        });
        let (tell, news) = mpsc::channel();
        let writer = line.clone();
        thread::spawn(move || {
            for slip in slips {
                if writer.write_all(&slip).is_err() {
                    break;
                }
            }
            writer.hang_up();
        });
        let reader = rope.clone();
        thread::spawn(move || {
            let _ = reader.listen(&*line, &tell);
            line.hang_up();
            reader.cut();
        });
        let beat = rope.clone();
        thread::spawn(move || {
            for number in 0.. {
                thread::sleep(BEAT);
                if beat.is_broken() {
                    break;
                }
                beat.send(PING, NEW, 0, number, &[]);
            }
        });
        (rope, news)
    }

    pub fn is_broken(&self) -> bool {
        self.visitors.lock().unwrap().is_none()
    }

    /// How many visitors are on the rope at the moment.
    pub fn visitors(&self) -> usize {
        self.visitors
            .lock()
            .unwrap()
            .as_ref()
            .map_or(0, HashMap::len)
    }

    /// Let go of the rope on purpose.
    pub fn hang_up(&self) {
        self.line.hang_up();
    }

    /// Announce a new visitor to the other side.
    pub fn visitor(self: &Arc<Self>) -> io::Result<Strand> {
        let mut next = self.next.lock().unwrap();
        let who = *next;
        *next += 2;
        let strand = self.strand(who)?;
        self.send(MORE, NEW, who, 0, &[]);
        Ok(strand)
    }

    fn strand(self: &Arc<Self>, who: u32) -> io::Result<Strand> {
        let visitor = Arc::new(Visitor {
            state: Mutex::new(State {
                basket: VecDeque::new(),
                allowance: ALLOWANCE,
                they_finished: false,
                we_finished: false,
                broken: false,
            }),
            changed: Condvar::new(),
        });
        match &mut *self.visitors.lock().unwrap() {
            Some(all) => all.insert(who, visitor.clone()),
            None => return Err(io::Error::other("the rope is broken")),
        };
        Ok(Strand {
            who,
            visitor,
            rope: self.clone(),
        })
    }

    fn send(&self, kind: u8, marks: u16, who: u32, length: u32, bytes: &[u8]) {
        let head = Head {
            kind,
            marks,
            who,
            length,
        };
        let _ = self.out.send([&head.to_bytes(), bytes].concat());
    }

    /// Read slip after slip until the line breaks.
    fn listen(
        self: &Arc<Self>,
        line: &dyn Line,
        tell: &Sender<Strand>,
    ) -> io::Result<()> {
        loop {
            let mut head = [0; 12];
            read_exact(line, &mut head)?;
            let head = Head::from_bytes(head)?;
            if head.kind == PING && head.marks & NEW != 0 {
                self.send(PING, WELCOME, 0, head.length, &[]);
            }
            if head.kind > MORE {
                continue;
            }
            if head.marks & NEW != 0 {
                let _ = tell.send(self.strand(head.who)?);
                self.send(MORE, WELCOME, head.who, 0, &[]);
            }
            let visitor = match &*self.visitors.lock().unwrap() {
                Some(all) => all.get(&head.who).cloned(),
                None => return Ok(()),
            };
            let mut bytes = Vec::new();
            if head.kind == DATA {
                if head.length > ALLOWANCE {
                    return Err(io::Error::other("more than we allowed"));
                }
                bytes.resize(head.length as usize, 0);
                read_exact(line, &mut bytes)?;
            }
            let Some(visitor) = visitor else { continue };
            visitor.change(|state| {
                if head.kind == MORE {
                    state.allowance =
                        state.allowance.saturating_add(head.length);
                }
                state.basket.extend(&bytes);
                state.they_finished |= head.marks & FINISHED != 0;
                state.broken |= head.marks & BROKEN != 0
                    || state.basket.len() > ALLOWANCE as usize;
            });
        }
    }

    /// The rope is gone, and so are all the visitors on it.
    fn cut(&self) {
        let all = self.visitors.lock().unwrap().take();
        for visitor in all.unwrap_or_default().values() {
            visitor.change(|state| state.broken = true);
        }
    }
}

/// The part of the rope that belongs to one visitor.
pub struct Strand {
    who: u32,
    visitor: Arc<Visitor>,
    rope: Arc<Rope>,
}

impl Line for Strand {
    fn read(&self, into: &mut [u8]) -> io::Result<usize> {
        let state = self.visitor.state.lock().unwrap();
        let mut state = self
            .visitor
            .changed
            .wait_while(state, |s| {
                s.basket.is_empty() && !s.they_finished && !s.broken
            })
            .unwrap();
        if state.broken {
            return Err(io::ErrorKind::ConnectionReset.into());
        }
        let n = io::Read::read(&mut state.basket, into)?;
        if n > 0 && !state.they_finished {
            // this much has been read, so this much may be sent again
            self.rope.send(MORE, 0, self.who, n as u32, &[]);
        }
        Ok(n)
    }

    fn write_all(&self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            let state = self.visitor.state.lock().unwrap();
            let mut state = self
                .visitor
                .changed
                .wait_while(state, |s| s.allowance == 0 && !s.broken)
                .unwrap();
            if state.broken || state.we_finished {
                return Err(io::ErrorKind::ConnectionReset.into());
            }
            let n = bytes.len().min(PIECE).min(state.allowance as usize);
            state.allowance -= n as u32;
            self.rope.send(DATA, 0, self.who, n as u32, &bytes[..n]);
            bytes = &bytes[n..];
        }
        Ok(())
    }

    fn finish(&self) {
        let mut state = self.visitor.state.lock().unwrap();
        if !state.we_finished && !state.broken {
            state.we_finished = true;
            self.rope.send(DATA, FINISHED, self.who, 0, &[]);
        }
    }

    fn hang_up(&self) {
        let mut state = self.visitor.state.lock().unwrap();
        if !state.broken && !(state.we_finished && state.they_finished) {
            self.rope.send(DATA, BROKEN, self.who, 0, &[]);
        }
        state.broken = true;
        drop(state);
        self.visitor.changed.notify_all();
    }
}

/// When nobody holds the strand any more, take the visitor off the list.
impl Drop for Strand {
    fn drop(&mut self) {
        self.hang_up();
        if let Some(all) = &mut *self.rope.visitors.lock().unwrap() {
            all.remove(&self.who);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    fn ropes() -> (Arc<Rope>, Receiver<Strand>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let b = listener.accept().unwrap().0;
        let (rope, _) = Rope::new(Arc::new(a), 2);
        (rope, Rope::new(Arc::new(b), 1).1)
    }

    #[test]
    fn the_head_of_a_slip() {
        let head = Head {
            kind: DATA,
            marks: FINISHED,
            who: 7,
            length: 300,
        };
        let bytes = [0, 0, 0, 4, 0, 0, 0, 7, 0, 0, 1, 44];
        assert_eq!(head.to_bytes(), bytes);
        assert_eq!(Head::from_bytes(bytes).unwrap(), head);
    }

    #[test]
    fn a_question_and_an_answer() {
        let (rope, news) = ropes();
        let here = rope.visitor().unwrap();
        here.write_all(b"lunch?").unwrap();
        here.finish();
        let there = news.recv().unwrap();
        let mut some = [0; 100];
        assert_eq!(there.read(&mut some).unwrap(), 6);
        assert_eq!(there.read(&mut some).unwrap(), 0);
        there.write_all(b"dal").unwrap();
        assert_eq!(here.read(&mut some).unwrap(), 3);
    }

    #[test]
    fn a_visitor_who_does_not_read_stops_only_himself() {
        let (rope, news) = ropes();
        let slow = Arc::new(rope.visitor().unwrap());
        let quick = rope.visitor().unwrap();
        let (slow2, quick2) = (news.recv().unwrap(), news.recv().unwrap());
        let writer = slow.clone();
        thread::spawn(move || writer.write_all(&vec![1; 1_000_000]));
        thread::sleep(Duration::from_millis(100));
        // exactly the allowance is on its way, and no more
        assert_eq!(slow.visitor.state.lock().unwrap().allowance, 0);
        assert_eq!(
            slow2.visitor.state.lock().unwrap().basket.len(),
            ALLOWANCE as usize
        );
        quick.write_all(b"lunch?").unwrap();
        assert_eq!(quick2.read(&mut [0; 100]).unwrap(), 6);
        // once somebody reads, the rest comes, and nothing is lost
        let mut all = vec![0; 1_000_000];
        read_exact(&slow2, &mut all).unwrap();
        assert!(all.iter().all(|&b| b == 1));
    }

    #[test]
    fn a_ping_comes_back() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let _rope = Rope::new(Arc::new(listener.accept().unwrap().0), 2);
        Line::write_all(&a, &[0, 2, 0, 1, 0, 0, 0, 0, 0, 0, 0, 77]).unwrap();
        let mut slip = [0; 12];
        read_exact(&a, &mut slip).unwrap();
        assert_eq!(slip, [0, 2, 0, 2, 0, 0, 0, 0, 0, 0, 0, 77]);
    }

    #[test]
    fn a_broken_rope_wakes_everybody() {
        let (rope, news) = ropes();
        let here = rope.visitor().unwrap();
        let there = news.recv().unwrap();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            rope.cut();
        });
        assert!(here.read(&mut [0; 9]).is_err());
        drop(there);
    }
}
