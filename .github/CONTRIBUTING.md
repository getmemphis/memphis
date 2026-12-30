# helping out

bugs and ideas are welcome as [issues](https://github.com/getmemphis/memphis/issues). for anything bigger than a small fix, open one before you write code, so nobody builds something that doesn't fit.

the [readme](../README.md#building) says what you need to build memphis. you can do most of it on linux.

- things that can be decided without windows go into `crates/core`, with a test
- run `cargo fmt --all` and `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu`
- commit messages follow [conventional commits](https://www.conventionalcommits.org), all lowercase, like `fix: keep the last window on screen`
- memphis never touches other programs from the inside, since anti-cheat wouldn't like that

every pull request gets a test build you can download from its checks. it isn't signed, so only run ones you trust.

code you send in is under the [agpl-3.0](../LICENSE), like the rest.
