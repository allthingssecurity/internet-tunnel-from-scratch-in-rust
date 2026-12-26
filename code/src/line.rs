use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::thread;

/// Something on which both sides can speak and listen at the same time.
pub trait Line: Send + Sync {
    /// Wait for some bytes. 0 means that the other side has finished.
    fn read(&self, into: &mut [u8]) -> io::Result<usize>;
    fn write_all(&self, bytes: &[u8]) -> io::Result<()>;
    /// Tell the other side: that was all from me.
    fn finish(&self);
    /// Hang up at once, in both directions.
    fn hang_up(&self);
}

impl Line for TcpStream {
    fn read(&self, into: &mut [u8]) -> io::Result<usize> {
        Read::read(&mut &*self, into)
    }
    fn write_all(&self, bytes: &[u8]) -> io::Result<()> {
        Write::write_all(&mut &*self, bytes)
    }
    fn finish(&self) {
        let _ = self.shutdown(Shutdown::Write);
    }
    fn hang_up(&self) {
        let _ = self.shutdown(Shutdown::Both);
    }
}

/// Whoever has only borrowed a line may use it like the owner.
impl<T: Line> Line for &T {
    fn read(&self, into: &mut [u8]) -> io::Result<usize> {
        (**self).read(into)
    }
    fn write_all(&self, bytes: &[u8]) -> io::Result<()> {
        (**self).write_all(bytes)
    }
    fn finish(&self) {
        (**self).finish();
    }
    fn hang_up(&self) {
        (**self).hang_up();
    }
}

/// Fill the whole of `into`, however many pieces it takes.
pub fn read_exact(line: &dyn Line, into: &mut [u8]) -> io::Result<()> {
    let mut have = 0;
    while have < into.len() {
        match line.read(&mut into[have..])? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => have += n,
        }
    }
    Ok(())
}

/// Pass on what one side says to the other, in both directions.
pub fn join(a: &dyn Line, b: &dyn Line) {
    thread::scope(|s| {
        s.spawn(|| one_way(a, b));
        one_way(b, a);
    });
}

fn one_way(from: &dyn Line, to: &dyn Line) {
    let mut some = [0; 16384];
    loop {
        match from.read(&mut some) {
            Ok(0) => return to.finish(),
            Ok(n) if to.write_all(&some[..n]).is_ok() => {}
            _ => {
                from.hang_up();
                return to.hang_up();
            }
        }
    }
}
