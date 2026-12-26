mod diary;
mod http;
mod laptop;
mod line;
mod note;
mod page;
mod road;
mod rope;
mod server;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(|w| w.as_str()).collect();
    let result = match words.as_slice() {
        ["page"] => page::serve(7500, page::LUNCH),
        ["page", "garden"] => page::serve(7501, page::GARDEN),
        ["server"] => server::run(),
        ["laptop", name, page] => laptop::run(name, page, 7400),
        ["laptop", name, page, "via", "road"] => laptop::run(name, page, 7399),
        ["road", ms] => road::run(ms),
        _ => {
            println!("tokri, a basket on a rope. Try: page, server or laptop");
            Ok(())
        }
    };
    if let Err(why) = result {
        println!("that did not work: {why}");
    }
}
