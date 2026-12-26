use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::line::join;
use crate::rope::Rope;

pub fn run() -> io::Result<()> {
    let laptops = TcpListener::bind("127.0.0.1:7400")?;
    let visitors = TcpListener::bind("127.0.0.1:7600")?;
    println!("server: visitors may come to http://localhost:7600");

    let current: Mutex<Option<Arc<Rope>>> = Mutex::new(None);
    thread::scope(|s| {
        s.spawn(|| {
            for (number, visitor) in (1..).zip(visitors.incoming().flatten()) {
                println!("server: visitor {number} is here");
                if let Some(rope) = current.lock().unwrap().clone() {
                    thread::spawn(move || serve(&visitor, &rope));
                }
            }
        });
        for line in laptops.incoming().flatten() {
            println!("server: a laptop has called");
            let _ = line.set_nodelay(true);
            let (rope, _) = Rope::new(Arc::new(line), 2);
            *current.lock().unwrap() = Some(rope);
        }
    });
    Ok(())
}

fn serve(visitor: &TcpStream, rope: &Arc<Rope>) -> io::Result<()> {
    visitor.set_nodelay(true)?;
    join(visitor, &rope.visitor()?);
    Ok(())
}
