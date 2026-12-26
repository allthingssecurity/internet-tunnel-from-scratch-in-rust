# Internet Tunnel from Scratch in Rust: the code

This is the code for the book **Internet Tunnel from Scratch in Rust: Put your localhost page online, for anyone, anywhere**, by Shashank Mohan Jain.

A page that runs on your laptop can't be opened from outside: the box by your door lets nobody in. A tunnel turns the call around. Your laptop calls a server, stays on the line, and the visitors come in over that line. The program is called **tokri**, after the basket that people in Indian towns let down from the balcony on a rope.

This code is for learning. In the book, everything runs on your own computer until the last chapter. For daily use, take a tool that many people have tested.

## Try it

You need git, `openssl`, and Rust from [rustup](https://rustup.rs). The program was tested on macOS on an Apple M-series Mac. It was not tested on Linux.

```
git clone https://github.com/allthingssecurity/internet-tunnel-from-scratch-in-rust.git
cd internet-tunnel-from-scratch-in-rust/code
./certs.sh
cargo run -q -- secret lunch
```

`certs.sh` makes the certificates and keys for the encrypted line, and `secret` makes a secret for the name `lunch`. They stay in this folder, and git ignores them.

Now start three programs, each in a terminal window of its own, all in the folder `code`:

```
cargo run -q -- page
cargo run -q -- server
cargo run -q -- laptop lunch 7500
```

In a fourth window, be the visitor:

```
curl --cacert office.pem https://lunch.localhost:7643
```

The page comes from port 7500, but the visitor asked the server. While `laptop` runs, `http://localhost:7700` shows a diary of the visitors' questions. Stop each program with Ctrl+C.

## One tag for each chapter

`git checkout ch05` gives the code as it stands at the end of chapter 5.

| Tag | Chapter | What is new |
|---|---|---|
| `ch01` | The basket on a rope | the laptop calls, and the server asks |
| `ch02` | One visitor | one visitor sees your page |
| `ch03` | A line for every visitor | many visitors, each on a line of their own |
| `ch04` | Many visitors, one rope | all visitors share one line |
| `ch05` | The film that blocks everybody | an allowance for each visitor, so nobody blocks the others |
| `ch06` | A name for each page | several pages on one server |
| `ch07` | A diary of questions | look at a request, and send it again |
| `ch08` | The rope breaks | notice a dead line, and call again |
| `ch09` | Two kinds of secret | a secret for each laptop, a password for visitors |
| `ch10` | A lock on the line | encryption, with the library rustls |
| `ch11` | Strangers | limits for crowds, and a warning page |
| `ch12` | Switch off a server | two servers at once |
| `ch13` | Out into the world | a server with an address and a domain of its own |

Chapters 1 to 9 use only the Rust standard library.

## Licence

The code has the MIT licence, see `LICENSE`.
