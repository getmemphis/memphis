# memphis

a tiny shell for windows, made for the pc that only exists to play that one game linux won't run.

the plan: tiling windows, workspaces, a launcher and a little bar, all from the keyboard and with barely any memory. no desktop icons, no widgets, no news you didn't ask for.

**it's very early!** right now memphis opens a small window and keeps itself up to date. it doesn't replace your shell yet.

## installing

1. grab `memphis-x.y.z.zip` from the [latest release](https://github.com/0x00ACAB/memphis/releases/latest)
2. extract it into `%LOCALAPPDATA%\memphis`
3. run `memphis.exe`

windows may warn you that it doesn't know who made this. that's expected, we don't have a certificate from microsoft's list.

to remove it, close memphis and delete the folder. that's all of it.

## updates

memphis looks for a new release when it starts, and switches to it the next time you start it. it never swaps anything while you're playing.

every update is signed with a key that isn't stored on github, and memphis checks each file against that signature before using it. the zip you download the first time isn't covered by that, so get it from the page linked above. if a new version keeps crashing, memphis goes back to the one before it. you can see how the last check went in `update.log`.

## building

you need rust with the `x86_64-pc-windows-gnu` target, mingw-w64, and `zip`. wine and minisign are for the full test.

```sh
cargo test              # the logic, runs on linux
tools/e2e.sh            # real updates, under wine
tools/package.sh dist/x # the exes and the zip
```

## say hi

chloë & contributors, <memphis@kkaii.xyz>

## license

the code is [AGPL-3.0](LICENSE), the icons and logo are [CC BY-SA 4.0](assets/LICENSE).
