# memphis

a tiny shell for windows, made for the pc that only exists to play that one game linux won't run.

the plan: tiling windows, workspaces, a launcher and a little bar, all from the keyboard and with barely any memory. no desktop icons, no widgets, no news you didn't ask for.

**it's early!** right now memphis tiles your windows next to the normal windows desktop and keeps itself up to date. the launcher and the bar come later, and it doesn't replace your shell yet.

it's been tested in a virtual machine so far, so real games and a second monitor are still uncharted. if something acts up there, [tell us](https://github.com/getmemphis/memphis/issues)!

## how it works

your windows sit side by side in one long strip that scrolls. new ones open to the right of the one you're using, and nothing gets squished to make room. every monitor has nine workspaces, each with its own strip.

dialogs and tiny windows float on top. fullscreen games are left alone, and so are programs that run as admin.

| keys | what happens |
| --- | --- |
| `alt` + `←` `→` | go to the window next door |
| `alt` + `ctrl` + `←` `→` | move the window |
| `alt` + `↑` `↓`, or `1` to `9` | switch workspace |
| `alt` + `ctrl` + `1` to `9` | take the window to a workspace |
| `alt` + `shift` + `←` `→` | go to the other monitor |
| `alt` + `ctrl` + `shift` + `←` `→` | take the window to the other monitor |
| `alt` + `e` | next width: half, two thirds, a third |
| `alt` + `w` | as wide as the screen, and back |
| `alt` + `f` | fullscreen, and back |
| `alt` + `v` | float, and back |
| `alt` + `t` | open a terminal |
| `alt` + `q` | close the window |
| `alt` + `shift` + `e` | quit memphis and get all your windows back |

## making it yours

everything above lives in `%APPDATA%\memphis\config.kdl`, with a note next to each setting. shortcuts, gaps, how wide new windows are, and what should float. save the file and it applies right away. if there's a typo, memphis tells you the line and keeps going with what it had.

## installing

1. grab `memphis-x.y.z.zip` from the [latest release](https://github.com/getmemphis/memphis/releases/latest)
2. extract it into `%LOCALAPPDATA%\memphis`
3. run `memphis.exe`

windows may warn you that it doesn't know who made this. that's expected, we don't have a certificate from microsoft's list.

to remove it, quit memphis with `alt` + `shift` + `e` and delete that folder and `%APPDATA%\memphis`. that's all of it.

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

`tools/vm` has checks for tiling and shortcuts that need a real windows.

## say hi

chloë & contributors, <memphis@kkaii.xyz>

## license

the code is [AGPL-3.0](LICENSE), the icons and logo are [CC BY-SA 4.0](assets/LICENSE).
