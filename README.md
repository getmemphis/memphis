<p align="center">
  <img src="assets/readme/hero.svg" width="100%" alt="memphis: a tiny shell for windows">
</p>

<p align="center">
  <a href="https://github.com/getmemphis/memphis/releases/latest"><img src="assets/readme/button-download.svg" height="46" alt="download"></a>&nbsp;
  <a href="#keys"><img src="assets/readme/button-keys.svg" height="46" alt="all the keys"></a>&nbsp;
  <a href="#config"><img src="assets/readme/button-config.svg" height="46" alt="make it yours"></a>&nbsp;
  <a href="#hi"><img src="assets/readme/button-hi.svg" height="46" alt="say hi"></a>
</p>

memphis is a tiny shell for windows, made for the pc that only exists to play that one game linux won't run.

the plan: tiling windows, workspaces, a launcher and a little bar, all from the keyboard and with barely any memory. no desktop icons, no widgets, no news you didn't ask for.

> [!NOTE]
> **it's early!** it's been tested in a virtual machine so far, so real games and a second monitor are still uncharted ([the whole list](docs/TESTS.md)). if something acts up there, [tell us](https://github.com/getmemphis/memphis/issues)!

| what | does it work? |
| :-- | :-- |
| tiling and workspaces | yes |
| the launcher | yes |
| updating itself | yes |
| replacing the windows desktop | yes, if you're brave |
| the bar and quick settings | yes |
| picking a wifi network, pairing bluetooth things | yes |
| tray icons | yes, when memphis replaces the windows desktop |

## <img src="assets/icons/tile/snapping.svg" width="30" align="top" alt=""> how it works

<p align="center">
  <img src="assets/readme/strip.svg" width="100%" alt="an animation of the strip: alt and the arrow keys go from window to window, new windows open next door, and every workspace has its own strip">
</p>

your windows sit side by side in one long strip that scrolls. new ones open to the right of the one you're using, and nothing gets squished to make room. every monitor has nine workspaces, each with its own strip.

dialogs and tiny windows float on top. fullscreen games are left alone, and so are programs that run as admin.

<a id="keys"></a>

## <img src="assets/icons/tile/hotkeys.svg" width="30" align="top" alt=""> the keys

| keys | what happens |
| :-- | :-- |
| **moving around** | |
| <kbd>alt</kbd> + <kbd>←</kbd> <kbd>→</kbd> | go to the window next door |
| <kbd>alt</kbd> + <kbd>ctrl</kbd> + <kbd>←</kbd> <kbd>→</kbd> | move the window |
| <kbd>alt</kbd> + <kbd>shift</kbd> + <kbd>←</kbd> <kbd>→</kbd> | go to the other monitor |
| <kbd>alt</kbd> + <kbd>ctrl</kbd> + <kbd>shift</kbd> + <kbd>←</kbd> <kbd>→</kbd> | take the window to the other monitor |
| **workspaces** | |
| <kbd>alt</kbd> + <kbd>↑</kbd> <kbd>↓</kbd>, or <kbd>1</kbd> to <kbd>9</kbd> | switch workspace |
| <kbd>alt</kbd> + <kbd>ctrl</kbd> + <kbd>1</kbd> to <kbd>9</kbd> | take the window to a workspace |
| **windows** | |
| <kbd>alt</kbd> + <kbd>e</kbd> | next width: half, two thirds, a third |
| <kbd>alt</kbd> + <kbd>w</kbd> | as wide as the screen, and back |
| <kbd>alt</kbd> + <kbd>f</kbd> | fullscreen, and back |
| <kbd>alt</kbd> + <kbd>v</kbd> | float, and back |
| <kbd>alt</kbd> + <kbd>q</kbd> | close the window |
| **everything else** | |
| <kbd>alt</kbd> + <kbd>d</kbd> | open the launcher |
| <kbd>alt</kbd> + <kbd>b</kbd> | go to the bar |
| <kbd>alt</kbd> + <kbd>a</kbd> | open quick settings |
| <kbd>alt</kbd> + <kbd>t</kbd> | open a terminal |
| <kbd>alt</kbd> + <kbd>shift</kbd> + <kbd>e</kbd> | quit memphis and get all your windows back |

## <img src="assets/icons/tile/launcher-search.svg" width="30" align="top" alt=""> the launcher

<p align="center">
  <img src="assets/readme/launcher.svg" width="100%" alt="the launcher finding a game, working out a sum and showing the power options">
</p>

press <kbd>alt</kbd> + <kbd>d</kbd>, type a few letters, hit <kbd>enter</kbd>. it knows your apps, your steam games, and the files in your own folders. what you open a lot moves up, and with nothing typed the last thing you opened is on top.

| start with | and you get |
| --- | --- |
| `>` | commands, like `>ping 1.1.1.1` |
| `=` | a calculator, like `=200*15%`. <kbd>enter</kbd> copies the result |
| `:` | lock, sleep, sign out, restart, shut down, or back to plain windows |

<kbd>ctrl</kbd> + <kbd>enter</kbd> shows something in its folder, <kbd>ctrl</kbd> + <kbd>shift</kbd> + <kbd>enter</kbd> runs it as admin. <kbd>esc</kbd> clears what you typed, then closes.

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

## <img src="assets/icons/tile/taskbar.svg" width="30" align="top" alt=""> the bar

it sits at the bottom of every monitor and shows your workspaces, your open apps, the network, the volume, your battery if you have one, and the time. it hides when a game goes fullscreen.

click an app to go to it, click again for its next window, middle click to close it. scroll over the icons on the right to change the volume.

click those icons, or press <kbd>alt</kbd> + <kbd>a</kbd>, for quick settings: volume and where the sound comes out, brightness, dark mode, picking a wifi network, pairing bluetooth things, and restarting or shutting down. there's also a little cup that keeps your pc awake until you quit memphis.

when memphis replaces the windows desktop, apps that hide in the tray live behind the little arrow. drag one onto the bar to keep it there, and back to put it away. a yellow dot means it has something to tell you.

no mouse? <kbd>alt</kbd> + <kbd>b</kbd>, then the arrow keys. <kbd>enter</kbd> opens, <kbd>delete</kbd> closes a window, <kbd>p</kbd> keeps a tray icon on the bar or puts it away, <kbd>esc</kbd> goes back.

you get it when memphis replaces the windows desktop. to have it next to the normal taskbar too, or never:

```kdl
bar {
	show "on" // or "off"
}
```

## <img src="assets/icons/tile/wallpaper.svg" width="30" align="top" alt=""> wallpapers

when memphis replaces the windows desktop, it brings its own wallpapers. there are nine:

<p align="center">
  <img src="assets/wallpapers/memphis-afterhours.png" width="32%" alt="afterhours" title="afterhours">
  <img src="assets/wallpapers/memphis-arcade.png" width="32%" alt="arcade" title="arcade">
  <img src="assets/wallpapers/memphis-arches.png" width="32%" alt="arches" title="arches">
  <img src="assets/wallpapers/memphis-echo.png" width="32%" alt="echo" title="echo">
  <img src="assets/wallpapers/memphis-gallery.png" width="32%" alt="gallery" title="gallery">
  <img src="assets/wallpapers/memphis-quarters.png" width="32%" alt="quarters" title="quarters">
  <img src="assets/wallpapers/memphis-skyline.png" width="32%" alt="skyline" title="skyline">
  <img src="assets/wallpapers/memphis-terrazzo.png" width="32%" alt="terrazzo" title="terrazzo">
  <img src="assets/wallpapers/memphis-tiles.png" width="32%" alt="tiles" title="tiles">
</p>

from the top left: afterhours, arcade, arches, echo, gallery, quarters, skyline, terrazzo and tiles. pick one, or use your own picture:

```kdl
wallpaper "skyline" // or "C:\\Users\\me\\cat.jpg", or "windows" for the one picked in windows
```

## <img src="assets/icons/tile/desktop.svg" width="30" align="top" alt=""> instead of the windows desktop

memphis runs next to the normal desktop until you say otherwise. to sign in straight into memphis, open the launcher and type `:use`. no taskbar, no start menu, and no admin rights needed. it only changes your own account.

there's no tray yet, so maybe wait for that if you'd miss it.

- apps that start with windows still do, minus the ones you switched off in task manager. what didn't start is in `autostart.log`
- if memphis crashes it comes right back, with your windows where they were. if it keeps crashing, the windows desktop opens instead and your game keeps running
- <kbd>alt</kbd> + <kbd>shift</kbd> + <kbd>e</kbd> brings the windows desktop back until you sign in again. `:stop` in the launcher does it for good

one catch: windows only asks about unsaved work when its own desktop is running. memphis asks too, but only if you sign out, restart or shut down from its launcher. with <kbd>ctrl</kbd> + <kbd>alt</kbd> + <kbd>del</kbd> or the power button, save first!

ever stuck on an empty screen? press <kbd>ctrl</kbd> + <kbd>shift</kbd> + <kbd>esc</kbd>, pick "run new task" and type `explorer.exe`.

<a id="config"></a>

## <img src="assets/icons/tile/themes.svg" width="30" align="top" alt=""> making it yours

everything above lives in `%APPDATA%\memphis\config.kdl`, with a note next to each setting. shortcuts, gaps, how wide new windows are, and what should float. save the file and it applies right away. if there's a typo, memphis tells you the line and keeps going with what it had.

a little taste:

```kdl
mod-key "Alt" // or "Win"

layout {
	new-window "half" // "third", "two-thirds" or "full"
	gaps 10
}

float {
	app "steam.exe" title="Friends*"
}
```

## <img src="assets/icons/tile/import.svg" width="30" align="top" alt=""> installing

1. grab `memphis-setup.exe` from the [latest release](https://github.com/getmemphis/memphis/releases/latest)
2. run it and pick whether memphis goes next to windows or replaces the desktop
3. that's it, it can open memphis for you

windows may warn you that it doesn't know who made this. that's expected, we don't have a certificate from microsoft's list.

setup can make a restore point before it touches anything. that's the only part that needs admin permission, and you can switch it off. if restore points are turned off on your pc, it offers to turn them on.

to remove memphis, uninstall it like any other app in windows' settings. it puts the windows desktop back first, and keeps your settings if you want.

rather do it by hand? extract `memphis-x.y.z.zip` into `%LOCALAPPDATA%\memphis` and run `memphis.exe`. to remove that one, type `:stop` in the launcher if memphis is your shell, quit with <kbd>alt</kbd> + <kbd>shift</kbd> + <kbd>e</kbd>, and delete that folder and `%APPDATA%\memphis`.

## <img src="assets/icons/tile/updates.svg" width="30" align="top" alt=""> updates

memphis looks for a new release when it starts, and switches to it the next time you start it. it never swaps anything while you're playing.

every update is signed with a key that isn't stored on github, and memphis checks each file against that signature before using it. the setup or zip you download the first time isn't covered by that, so get it from the page linked above. if a new version keeps crashing, memphis goes back to the one before it. you can see how the last check went in `update.log`.

## <img src="assets/icons/tile/wallpaper.svg" width="30" align="top" alt=""> wallpapers

they're made to go with memphis, but they look good without it too. click one for the full size.

<p align="center">
  <a href="assets/wallpapers/memphis-arches.png"><img src="assets/wallpapers/svg/memphis-arches.svg" width="32%" alt="arches wallpaper"></a>
  <a href="assets/wallpapers/memphis-skyline.png"><img src="assets/wallpapers/svg/memphis-skyline.svg" width="32%" alt="skyline wallpaper"></a>
  <a href="assets/wallpapers/memphis-gallery.png"><img src="assets/wallpapers/svg/memphis-gallery.svg" width="32%" alt="gallery wallpaper"></a>
  <a href="assets/wallpapers/memphis-terrazzo.png"><img src="assets/wallpapers/svg/memphis-terrazzo.svg" width="32%" alt="terrazzo wallpaper"></a>
  <a href="assets/wallpapers/memphis-quarters.png"><img src="assets/wallpapers/svg/memphis-quarters.svg" width="32%" alt="quarters wallpaper"></a>
  <a href="assets/wallpapers/memphis-tiles.png"><img src="assets/wallpapers/svg/memphis-tiles.svg" width="32%" alt="tiles wallpaper"></a>
  <a href="assets/wallpapers/memphis-echo.png"><img src="assets/wallpapers/svg/memphis-echo.svg" width="32%" alt="echo wallpaper"></a>
  <a href="assets/wallpapers/memphis-arcade.png"><img src="assets/wallpapers/svg/memphis-arcade.svg" width="32%" alt="arcade wallpaper"></a>
  <a href="assets/wallpapers/memphis-afterhours.png"><img src="assets/wallpapers/svg/memphis-afterhours.svg" width="32%" alt="afterhours wallpaper"></a>
</p>

## <img src="assets/icons/tile/developer.svg" width="30" align="top" alt=""> building

you need rust with the `x86_64-pc-windows-gnu` target, mingw-w64, and `zip`. wine and minisign are for the full test.

```sh
cargo test              # the logic, runs on linux
tools/e2e.sh            # real updates, under wine
tools/package.sh dist/x # the exes, setup and the zip
```

`tools/vm` has checks for tiling, shortcuts, the launcher, the bar, the tray, quick settings, the wallpaper, setup and running as the shell that need a real windows.

<a id="hi"></a>

## <img src="assets/icons/tile/account.svg" width="30" align="top" alt=""> say hi

chloë & contributors, <memphis@kkaii.xyz>

how everything should look is written down in the [design language](<docs/design-language/Memphis Design Language.md>), with [mockups](docs/design-language/mockups) of what's still to come.

## <img src="assets/icons/tile/about.svg" width="30" align="top" alt=""> license

the code is [AGPL-3.0](LICENSE), the icons and logo are [CC BY-SA 4.0](assets/LICENSE), and the font in the launcher is outfit, under the [OFL](assets/fonts/OFL.txt).

<p align="center">
  <img src="assets/readme/footer.svg" width="100%" alt="">
</p>
