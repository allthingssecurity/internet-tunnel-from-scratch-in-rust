use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

/// One line that many visitors share.
pub struct Rope {
    line: TcpStream,
    /// Whoever wants to send a slip has to hold this pen.
    pen: Mutex<()>,
    ends: Mutex<HashMap<u32, Arc<TcpStream>>>,
}

impl Rope {
    pub fn new(line: TcpStream) -> io::Result<Arc<Rope>> {
        line.set_nodelay(true)?;
        Ok(Arc::new(Rope {
            line,
            pen: Mutex::default(),
            ends: Mutex::default(),
        }))
    }

    /// Send a slip: which visitor, how many bytes, and the bytes.
    fn send(&self, who: u32, bytes: &[u8]) -> io::Result<()> {
        let mut slip = Vec::new();
        slip.extend(who.to_be_bytes());
        slip.extend((bytes.len() as u32).to_be_bytes());
        slip.extend(bytes);
        let _pen = self.pen.lock().unwrap();
        (&self.line).write_all(&slip)
    }

    /// Wait for the next slip.
    pub fn receive(&self) -> io::Result<(u32, Vec<u8>)> {
        let mut head = [0; 8];
        (&self.line).read_exact(&mut head)?;
        let who = u32::from_be_bytes(head[..4].try_into().unwrap());
        let length = u32::from_be_bytes(head[4..].try_into().unwrap());
        if length > 16384 {
            return Err(io::Error::other("this slip is too long"));
        }
        let mut bytes = vec![0; length as usize];
        (&self.line).read_exact(&mut bytes)?;
        Ok((who, bytes))
    }

    /// From now on, everything that `end` says goes onto the rope.
    pub fn tie(self: &Arc<Self>, who: u32, end: TcpStream) {
        let end = Arc::new(end);
        self.ends.lock().unwrap().insert(who, end.clone());
        let rope = self.clone();
        thread::spawn(move || {
            let mut some = [0; 16384];
            while let Ok(n @ 1..) = (&*end).read(&mut some) {
                if rope.send(who, &some[..n]).is_err() {
                    return;
                }
            }
            let _ = rope.send(who, &[]);
        });
    }

    pub fn knows(&self, who: u32) -> bool {
        self.ends.lock().unwrap().contains_key(&who)
    }

    /// Give the bytes to the right end. An empty slip means: that was all.
    pub fn deliver(&self, who: u32, bytes: &[u8]) {
        let mut ends = self.ends.lock().unwrap();
        if bytes.is_empty() {
            if let Some(end) = ends.remove(&who) {
                let _ = end.shutdown(Shutdown::Write);
            }
            return;
        }
        let end = ends.get(&who).cloned();
        drop(ends);
        if let Some(end) = end {
            let _ = (&*end).write_all(bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        (a, listener.accept().unwrap().0)
    }

    #[test]
    fn a_slip_on_the_line() {
        let (a, mut b) = pair();
        Rope::new(a).unwrap().send(7, b"hello").unwrap();
        let mut slip = [0; 13];
        b.read_exact(&mut slip).unwrap();
        assert_eq!(&slip, b"\0\0\0\x07\0\0\0\x05hello");
    }

    #[test]
    fn slips_of_two_visitors_keep_apart() {
        let (a, b) = pair();
        let (a, b) = (Rope::new(a).unwrap(), Rope::new(b).unwrap());
        for (who, bytes) in [(1, "one"), (2, "two"), (1, "")] {
            a.send(who, bytes.as_bytes()).unwrap();
            assert_eq!(b.receive().unwrap(), (who, bytes.into()));
        }
    }
}
