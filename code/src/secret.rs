//! Proving that you know a secret without saying it.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};

use crate::fingerprint::{fingerprint, hex};

/// The list of names and secrets, one pair on each line.
const LIST: &str = "secrets.txt";

/// Sixteen bytes that nobody can guess, from the operating system.
fn random() -> io::Result<String> {
    let mut bytes = [0; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(hex(&bytes))
}

/// Make a secret for a name and write it at the end of the list.
pub fn make(name: &str) -> io::Result<()> {
    if find(name)?.is_some() {
        return Err(io::Error::other(format!("{name} has a secret already")));
    }
    let mut list = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut list, 0o600);
    let mut list = list.create(true).append(true).open(LIST)?;
    writeln!(list, "{name} {}", random()?)?;
    println!("{LIST} has a secret for {name} now");
    Ok(())
}

/// Look up the secret that belongs to a name.
pub fn find(name: &str) -> io::Result<Option<String>> {
    let list = match fs::read_to_string(LIST) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        list => list?,
    };
    let mut pairs = list.lines().filter_map(|line| line.split_once(' '));
    Ok(pairs.find(|(n, _)| *n == name).map(|(_, s)| s.to_string()))
}

/// The server's question: something that has never been asked before.
pub fn riddle() -> io::Result<String> {
    random()
}

/// The answer depends on the secret and on the riddle, and it gives away
/// nothing about the secret. This recipe is called HMAC.
pub fn solve(secret: &str, riddle: &str) -> String {
    let mut key = [0; 64];
    for (place, letter) in key.iter_mut().zip(secret.bytes()) {
        *place = letter;
    }
    let inner = [&key.map(|b| b ^ 0x36)[..], riddle.as_bytes()].concat();
    let outer = [&key.map(|b| b ^ 0x5c)[..], &fingerprint(&inner)].concat();
    hex(&fingerprint(&outer))
}

/// Compare without stopping at the first difference. Otherwise the time
/// would tell a guesser how many letters are right.
pub fn same(a: &str, b: &str) -> bool {
    let differences = a.bytes().zip(b.bytes()).map(|(x, y)| x ^ y);
    a.len() == b.len() && differences.fold(0, |all, d| all | d) == 0
}

/// What a browser sends for a name and a password: `meera:mango` in
/// letters that pass everywhere. This is called Base64. It hides nothing.
pub fn base64(text: &str) -> String {
    const LETTERS: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in text.as_bytes().chunks(3) {
        let at = |i| *three.get(i).unwrap_or(&0) as usize;
        let all = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..4 {
            let letter = LETTERS[all >> (18 - 6 * i) & 63] as char;
            out.push(if i > three.len() { '=' } else { letter });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_example_2_of_rfc_4231() {
        assert_eq!(
            solve("Jefe", "what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn comparing() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd") && !same("abc", "ab"));
    }

    #[test]
    fn base64_examples_of_rfc_4648() {
        let all = [("f", "Zg=="), ("fo", "Zm8="), ("foobar", "Zm9vYmFy")];
        for (text, letters) in all {
            assert_eq!(base64(text), letters);
        }
    }
}
