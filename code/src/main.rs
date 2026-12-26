mod crowd;
mod diary;
mod fingerprint;
mod http;
mod laptop;
mod line;
mod lock;
mod note;
mod page;
mod road;
mod rope;
mod secret;
mod server;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(|w| w.as_str()).collect();
    let result = match words.as_slice() {
        ["page"] => page::serve(7500, page::LUNCH),
        ["page", "garden"] => page::serve(7501, page::GARDEN),
        ["server"] => server::run("127.0.0.1", "localhost", false),
        ["server", "show"] => server::run("127.0.0.1", "localhost", true),
        ["server", "two"] => server::run("::1", "localhost", false),
        ["server", "on", address, "for", domain] => {
            server::run(address, domain, false)
        }
        ["laptop", name, page, more @ ..] => laptop::run(name, page, more),
        ["crowd", many] => crowd::run(many),
        ["secret", name] => secret::make(name),
        ["road", ms] => road::run(ms),
        _ => {
            println!(
                "tokri, a basket on a rope. Try: page, server, secret or laptop"
            );
            Ok(())
        }
    };
    if let Err(why) = result {
        println!("that did not work: {why}");
    }
}
