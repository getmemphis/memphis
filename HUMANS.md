# for humans

how to work on memphis by hand. the readme is for people who use it, this is for whoever changes it.

## pick up here

written 2026-12-30. the bar, quick settings, setup and wallpapers are all on `main` and pushed. the wallpaper and connecting over bluetooth work on the laptop.

1. release 0.5.0, see [releasing](#releasing).
2. next part: the tray and notifications, then the settings app.

`memphis-sign-in` and `memphis-updates` in `docs/design-language/mockups/` are untracked, and so are `assets/cursors` and this file. commit or move them before a release, since `release.sh` wants a clean tree.

## every day

```sh
cargo test                  # the logic, on linux, under a second
cargo test wallpaper        # one module
cargo fmt --all
cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu
cargo build --release --workspace --target x86_64-pc-windows-gnu
```

plain `cargo test --workspace` fails on linux, that's normal: only `core` runs there.

**changing how something looks:** `tools/preview.sh launcher --watch` draws every state into `target/preview/launcher.png` and redraws when you save. also works for `bar`, `quick` and `setup`. wine has no segoe ui, so text widths are a bit off.

**trying it on the laptop:**

```sh
tools/package.sh dist/try   # the folder must not exist yet
cd dist/try && python3 -m http.server 53317
```

then open `http://<this pc's ip>:53317/memphis-setup.exe` there. anyone on your network can reach that folder while it runs.

## where things are

| you want to change | look in |
| :-- | :-- |
| what a shortcut or setting does | `crates/core/src/config.rs`, `default.kdl` |
| how windows are arranged | `crates/core/src/desktop.rs`, `strip.rs` |
| how real windows are moved and focused | `crates/wm/src/manager.rs`, `windows.rs` |
| the bar | `crates/bar/src/app.rs`, `draw.rs` |
| wifi and bluetooth pages | `crates/quick/src/app/pages.rs`, with `wlan.rs` and `bt.rs` talking to windows |
| launcher results | `crates/launcher/src/sources` |
| wallpapers | `crates/wallpaper`, and `crates/core/src/wallpaper.rs` for names and cropping |
| colors | `core::theme`, never write a raw color |

rule of thumb: decisions go into `core` with a test, the other crates only call windows.

why things are the way they are is in `docs/superpowers/specs/`, one short design per part. those only exist on this pc.

## testing on windows

the vm is called `memphis-ltsc`, user `tester`. the helpers are in `~/.local/share/memphis-vm/`:

```sh
cd ~/.local/share/memphis-vm
./up.sh                     # start it
./login.sh                  # sign in after a restart
bash bar.sh '*' 110 bar     # or quick, wallpaper
bash tiling.sh tiling '*' 170
bash launcher.sh '*' 110    # uses the exes the last script copied
bash setup.sh /data/0/kai/projects/memphis/dist/try '*' 110
./vm.sh shot /tmp/vm.png    # screenshot
./down.sh
```

- the first argument picks checks by name, like `'volume*'`. the number is how many seconds to wait.
- run one script at a time, and nothing heavy next to it. some checks fail just because the pc is busy, so rerun one alone before believing it.
- build with `--release` first, the scripts copy the exes from there.
- to look at it: `virt-manager --connect qemu:///session --show-domain-console memphis-ltsc`
- if it's broken, turn it off and run `restore.sh` in `~/.local/share/libvirt/images/memphis-ltsc-clean/`. that puts the clean copy back.

`tools/e2e.sh` tests real updates and rollback under wine. it rebuilds the exes with test versions, so build again before using the vm.

things a vm can't show are in [docs/TESTS.md](docs/TESTS.md).

## things that bite

- **new setting:** if you change `default.kdl`, copy the old one to `core/src/testdata/` and add its sha-256 to `OLD_DEFAULTS` in `config.rs`. otherwise people who never edited theirs don't get the new one. only needed for versions someone may have installed.
- **new program:** add it to `tools/package.sh` (twice), `tools/e2e.sh`, the file count in `tools/vm/setup.ps1` and `tools/vm/as-shell.ps1`.
- **leaving the wm:** every way out has to call `manager::rescue()`, or windows stay parked off screen.
- **`APP` in the wm:** windows can call back in the middle of a change. go through `with_app`, and do slow things on another thread.
- **no explorer means less windows:** the settings app doesn't open, and autostart, the wallpaper and brightness popups are ours to do.
- **games:** never inject into other programs, resize fullscreen games or update while something runs.
- **memory:** 10 MiB private per program, 25 MiB for the launcher. it settles around 16 MiB on the laptop, mostly from listing your apps.

## releasing

1. set the version in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, commit.
2. raise `STUB_VERSION` and `min_stub` only if the release needs a newer `memphis.exe`.
3. push `main`. `HEAD` has to be the same as `origin/main`, with nothing uncommitted or untracked.
4. run `tools/release.sh`. it tests, builds, asks for the key's password and publishes.

the key is `~/.minisign/memphis.key`. it never goes into the repo, a script or a chat.

stuck on an empty screen? press ctrl + shift + esc, pick "run new task" and type `explorer.exe`.

## open problems

- the tiling check `new windows get focus, but not from a game` isn't reliable. on the wallpaper build it passed 2 of 4 runs: once `d` took the focus from the game, once `a` never got it. the build before the wallpapers can fail the second way too. the first way was never compared, so if a window ever steals focus from a game, start with `is_desktop` in `crates/wm/src/windows.rs`, which the wallpapers changed.
- once, right after the quick settings checks, 7 bar checks failed because windows' search was in front. alone they all passed.

- launcher memory, see above.
- not known yet: do play, pause and skip keys work without explorer, and do store apps open.
- `check` and `updates` could be made required for pull requests on github. nobody turned that on.
