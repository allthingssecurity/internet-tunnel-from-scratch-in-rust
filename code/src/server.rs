use std::io;
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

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
                if let Some(rope) = &*current.lock().unwrap() {
                    rope.tie(number, visitor);
                }
            }
        });
        for line in laptops.incoming().flatten() {
            println!("server: a laptop has called");
            let Ok(rope) = Rope::new(line) else { continue };
            *current.lock().unwrap() = Some(rope.clone());
            s.spawn(move || {
                while let Ok((who, bytes)) = rope.receive() {
                    rope.deliver(who, &bytes);
                }
                println!("server: the laptop is gone");
            });
        }
    });
    Ok(())
}
