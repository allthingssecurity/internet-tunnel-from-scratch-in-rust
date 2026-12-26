mod page;

use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

fn main() {
    let word = std::env::args().nth(1).unwrap_or_default();
    let result = match word.as_str() {
        "page" => page::serve(),
        "wait" => wait(),
        "call" => call(),
        _ => {
            println!("tokri, a basket on a rope. Try: page, wait or call");
            Ok(())
        }
    };
    if let Err(why) = result {
        println!("that did not work: {why}");
    }
}

/// The server: wait for a call, then ask the first question.
fn wait() -> io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:7400")?;
    println!("server: waiting for a call");
    let (mut line, _) = listener.accept()?;
    println!("server: somebody has called, and I ask first");
    writeln!(line, "What is for lunch?")?;

    let mut answer = String::new();
    BufReader::new(line).read_line(&mut answer)?;
    println!("server: the answer is: {}", answer.trim());
    Ok(())
}

/// The laptop: call the server, then wait for its question.
fn call() -> io::Result<()> {
    let mut line = TcpStream::connect("127.0.0.1:7400")?;
    println!("laptop: I have called, and now I wait");

    let mut question = String::new();
    BufReader::new(&line).read_line(&mut question)?;
    println!("laptop: the server asks: {}", question.trim());
    writeln!(line, "Rice, dal and lemon pickle.")?;
    println!("laptop: I have answered");
    Ok(())
}
