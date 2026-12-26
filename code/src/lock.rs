//! A line with a lock on it. The library rustls does the secret part.
//! We carry its bytes to and fro.
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use rustls::crypto::CryptoProvider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::server::Acceptor;
use rustls::{
    ClientConfig, ClientConnection, Connection, RootCertStore, ServerConfig,
    ServerConnection,
};

use crate::line::Line;

fn wrong(why: impl std::fmt::Display) -> io::Error {
    io::Error::other(why.to_string())
}

/// The recipes for the sums, from another library, aws-lc-rs.
fn recipes() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

/// Read `server.pem` and `server-key.pem`, or the same two for the laptop.
pub fn paper(name: &str) -> io::Result<Arc<ServerConfig>> {
    let file = format!("{name}.pem");
    if !Path::new(&file).exists() {
        return Err(wrong(format!("no {file} here, first run: ./certs.sh")));
    }
    let papers: Result<Vec<_>, _> = CertificateDer::pem_file_iter(file)
        .map_err(wrong)?
        .collect();
    let key = PrivateKeyDer::from_pem_file(format!("{name}-key.pem"));
    let config = ServerConfig::builder_with_provider(recipes())
        .with_safe_default_protocol_versions()
        .map_err(wrong)?
        .with_no_client_auth()
        .with_single_cert(papers.map_err(wrong)?, key.map_err(wrong)?);
    Ok(Arc::new(config.map_err(wrong)?))
}

struct Lock {
    library: Connection,
    /// What has been unlocked and is waiting to be read.
    open: VecDeque<u8>,
}

pub struct Locked<L: Line> {
    line: L,
    lock: Mutex<Lock>,
    /// Whoever sends locked bytes has to hold this pen.
    pen: Mutex<()>,
}

impl<L: Line> Locked<L> {
    /// We have called, and the other side must show a paper from our office.
    pub fn caller(line: L, name: &str) -> io::Result<Locked<L>> {
        let mut offices = RootCertStore::empty();
        let office = CertificateDer::from_pem_file("office.pem");
        offices.add(office.map_err(wrong)?).map_err(wrong)?;
        let config = ClientConfig::builder_with_provider(recipes())
            .with_safe_default_protocol_versions()
            .map_err(wrong)?
            .with_root_certificates(offices)
            .with_no_client_auth();
        let name = ServerName::try_from(name.to_string()).map_err(wrong)?;
        let lock = ClientConnection::new(Arc::new(config), name);
        Locked::shake_hands(line, lock.map_err(wrong)?.into(), &[])
    }

    /// Somebody has called us, and we show our paper. `heard` is what has
    /// been read from the line already.
    pub fn called(
        line: L,
        paper: &Arc<ServerConfig>,
        heard: &[u8],
    ) -> io::Result<Locked<L>> {
        let lock = ServerConnection::new(paper.clone()).map_err(wrong)?;
        Locked::shake_hands(line, lock.into(), heard)
    }

    /// Talk until both sides have agreed on a key.
    fn shake_hands(
        line: L,
        library: Connection,
        heard: &[u8],
    ) -> io::Result<Locked<L>> {
        let lock = Mutex::new(Lock {
            library,
            open: VecDeque::new(),
        });
        let locked = Locked {
            line,
            lock,
            pen: Mutex::new(()),
        };
        locked.unlock(heard)?;
        let busy = || locked.lock.lock().unwrap().library.is_handshaking();
        while busy() {
            locked.send()?;
            if busy() {
                locked.listen()?;
            }
        }
        locked.send()?;
        Ok(locked)
    }

    /// Send whatever the library has locked and ready.
    fn send(&self) -> io::Result<()> {
        let _pen = self.pen.lock().unwrap();
        let mut ready = Vec::new();
        let mut lock = self.lock.lock().unwrap();
        while lock.library.wants_write() {
            lock.library.write_tls(&mut ready)?;
        }
        drop(lock);
        self.line.write_all(&ready)
    }

    /// Wait for locked bytes and give them to the library.
    fn listen(&self) -> io::Result<()> {
        let mut some = [0; 16384];
        match self.line.read(&mut some)? {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            n => self.unlock(&some[..n]),
        }
    }

    fn unlock(&self, mut bytes: &[u8]) -> io::Result<()> {
        let mut lock = self.lock.lock().unwrap();
        while !bytes.is_empty() {
            lock.library.read_tls(&mut bytes)?;
            match lock.library.process_new_packets() {
                Ok(state) => {
                    let mut some = vec![0; state.plaintext_bytes_to_read()];
                    lock.library.reader().read_exact(&mut some)?;
                    lock.open.extend(some);
                }
                Err(why) => {
                    drop(lock);
                    let _ = self.send(); // tell the other side what was wrong
                    return Err(wrong(why));
                }
            }
        }
        Ok(())
    }
}

impl<L: Line> Line for Locked<L> {
    fn read(&self, into: &mut [u8]) -> io::Result<usize> {
        loop {
            let mut lock = self.lock.lock().unwrap();
            if !lock.open.is_empty() {
                return lock.open.read(into);
            }
            if lock
                .library
                .process_new_packets()
                .map_err(wrong)?
                .peer_has_closed()
            {
                return Ok(0);
            }
            drop(lock);
            self.listen()?;
        }
    }

    fn write_all(&self, bytes: &[u8]) -> io::Result<()> {
        for piece in bytes.chunks(16384) {
            self.lock
                .lock()
                .unwrap()
                .library
                .writer()
                .write_all(piece)?;
            self.send()?;
        }
        Ok(())
    }

    fn finish(&self) {
        self.lock.lock().unwrap().library.send_close_notify();
        let _ = self.send();
        self.line.finish();
    }

    fn hang_up(&self) {
        self.line.hang_up();
    }
}

/// Read the first words of a locked call. The name of the page stands there
/// in the open, because the lock is not on yet.
pub fn wanted(line: &dyn Line) -> io::Result<(Option<String>, Vec<u8>)> {
    let mut acceptor = Acceptor::default();
    let mut heard = Vec::new();
    let mut some = [0; 4096];
    loop {
        let n = line.read(&mut some)?;
        if n == 0 || heard.len() > 65536 {
            return Err(wrong("no proper greeting"));
        }
        heard.extend(&some[..n]);
        acceptor.read_tls(&mut &some[..n])?;
        match acceptor.accept() {
            Ok(None) => {}
            Ok(Some(call)) => {
                let hello = call.client_hello();
                let name = hello.server_name().map(str::to_string);
                return Ok((name, heard));
            }
            Err((why, _)) => return Err(wrong(why)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::read_exact;
    use std::net::{TcpListener, TcpStream};
    use std::process::Command;
    use std::sync::Once;
    use std::thread;

    /// The tests run at the same time, but only the first makes the papers.
    fn make_papers() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            if !Path::new("server.pem").exists() {
                let done = Command::new("./certs.sh").status().unwrap();
                assert!(done.success());
            }
        });
    }

    #[test]
    fn a_film_through_the_lock() {
        make_papers();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let far = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let film: Vec<u8> = (0..=250).cycle().take(3_000_000).collect();
        thread::scope(|s| {
            s.spawn(|| {
                let line = listener.accept().unwrap().0;
                let paper = paper("server").unwrap();
                let (_, heard) = wanted(&line).unwrap();
                let line = Locked::called(line, &paper, &heard).unwrap();
                line.write_all(&film).unwrap();
                line.finish();
            });
            let line = Locked::caller(far, "localhost").unwrap();
            let mut got = vec![0; film.len()];
            read_exact(&line, &mut got).unwrap();
            assert!(got == film);
            assert_eq!(line.read(&mut [0; 9]).unwrap(), 0);
        });
    }

    #[test]
    fn a_paper_for_somebody_else_is_no_good() {
        make_papers();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let far = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        thread::scope(|s| {
            s.spawn(|| {
                let line = listener.accept().unwrap().0;
                Locked::called(line, &paper("laptop").unwrap(), &[]).is_err()
            });
            assert!(Locked::caller(far, "localhost").is_err());
        });
    }
}
