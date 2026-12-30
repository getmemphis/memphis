# memphis

a tiny shell for windows, made for the pc that only exists to play that one game linux won't run.

the plan: tiling windows, workspaces, a launcher and a little bar, all from the keyboard and with barely any memory. no desktop icons, no widgets, no news you didn't ask for.

**it's early!** right now memphis tiles your windows next to the normal windows desktop, finds and opens your stuff, and keeps itself up to date. if you're brave it can already replace the desktop altogether, with its own little bar at the bottom.

it's been tested in a virtual machine so far, so real games and a second monitor are still uncharted ([the whole list](docs/TESTS.md)). if something acts up there, [tell us](https://github.com/getmemphis/memphis/issues)!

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
| `alt` + `d` | open the launcher |
| `alt` + `b` | go to the bar |
| `alt` + `a` | open quick settings |
| `alt` + `t` | open a terminal |
| `alt` + `q` | close the window |
| `alt` + `shift` + `e` | quit memphis and get all your windows back |

## the launcher

press `alt` + `d`, type a few letters, hit `enter`. it knows your apps, your steam games, and the files in your own folders. what you open a lot moves up, and with nothing typed the last thing you opened is on top.

| start with | and you get |
| --- | --- |
| `>` | commands, like `>ping 1.1.1.1` |
| `=` | a calculator, like `=200*15%`. `enter` copies the result |
| `:` | lock, sleep, sign out, restart, shut down, or back to plain windows |

`ctrl` + `enter` shows something in its folder, `ctrl` + `shift` + `enter` runs it as admin. `esc` clears what you typed, then closes.

it remembers what you opened in `%APPDATA%\memphis\history`. that file never leaves your pc, and you can turn it off:

```kdl
launcher {
	history off
	folder "D:\\stuff" // search here too
}
```

did you already change your config before 0.3.0? then memphis won't touch it, so add this line to `binds` yourself:

```kdl
Mod+D { open-launcher; }
```

## the bar

it sits at the bottom of every monitor and shows your workspaces, your open apps, the network, the volume, your battery if you have one, and the time. it hides when a game goes fullscreen.

click an app to go to it, click again for its next window, middle click to close it. scroll over the icons on the right to change the volume.

click those icons, or press `alt` + `a`, for quick settings: volume and where the sound comes out, brightness, dark mode, wifi and bluetooth on or off, and restarting or shutting down. there's also a little cup that keeps your pc awake until you quit memphis.

no mouse? `alt` + `b`, then the arrow keys. `enter` opens, `delete` closes a window, `esc` goes back.

you get it when memphis replaces the windows desktop. to have it next to the normal taskbar too, or never:

```kdl
bar {
	show "on" // or "off"
}
```

## instead of the windows desktop

memphis runs next to the normal desktop until you say otherwise. to sign in straight into memphis, open the launcher and type `:use`. no taskbar, no start menu, and no admin rights needed. it only changes your own account.

there's no tray yet, and no way to pick a wifi network or pair bluetooth things, so maybe wait for those if you'd miss them.

- apps that start with windows still do, minus the ones you switched off in task manager. what didn't start is in `autostart.log`
- if memphis crashes it comes right back, with your windows where they were. if it keeps crashing, the windows desktop opens instead and your game keeps running
- `alt` + `shift` + `e` brings the windows desktop back until you sign in again. `:stop` in the launcher does it for good

one catch: windows only asks about unsaved work when its own desktop is running. memphis asks too, but only if you sign out, restart or shut down from its launcher. with `ctrl` + `alt` + `del` or the power button, save first!

ever stuck on an empty screen? press `ctrl` + `shift` + `esc`, pick "run new task" and type `explorer.exe`.

## making it yours

everything above lives in `%APPDATA%\memphis\config.kdl`, with a note next to each setting. shortcuts, gaps, how wide new windows are, and what should float. save the file and it applies right away. if there's a typo, memphis tells you the line and keeps going with what it had.

## installing

1. grab `memphis-setup.exe` from the [latest release](https://github.com/getmemphis/memphis/releases/latest)
2. run it and pick whether memphis goes next to windows or replaces the desktop
3. that's it, it can open memphis for you

windows may warn you that it doesn't know who made this. that's expected, we don't have a certificate from microsoft's list.

setup can make a restore point before it touches anything. that's the only part that needs admin permission, and you can switch it off. if restore points are turned off on your pc, it offers to turn them on.

to remove memphis, uninstall it like any other app in windows' settings. it puts the windows desktop back first, and keeps your settings if you want.

rather do it by hand? extract `memphis-x.y.z.zip` into `%LOCALAPPDATA%\memphis` and run `memphis.exe`. to remove that one, type `:stop` in the launcher if memphis is your shell, quit with `alt` + `shift` + `e`, and delete that folder and `%APPDATA%\memphis`.

## updates

memphis looks for a new release when it starts, and switches to it the next time you start it. it never swaps anything while you're playing.

every update is signed with a key that isn't stored on github, and memphis checks each file against that signature before using it. the setup or zip you download the first time isn't covered by that, so get it from the page linked above. if a new version keeps crashing, memphis goes back to the one before it. you can see how the last check went in `update.log`.

## building

you need rust with the `x86_64-pc-windows-gnu` target, mingw-w64, and `zip`. wine and minisign are for the full test.

```sh
cargo test              # the logic, runs on linux
tools/e2e.sh            # real updates, under wine
tools/package.sh dist/x # the exes, setup and the zip
```

`tools/vm` has checks for tiling, shortcuts, the launcher, the bar, quick settings and running as the shell that need a real windows.

## say hi

chloë & contributors, <memphis@kkaii.xyz>

## license

the code is [AGPL-3.0](LICENSE), the icons and logo are [CC BY-SA 4.0](assets/LICENSE), and the font in the launcher is outfit, under the [OFL](assets/fonts/OFL.txt).
