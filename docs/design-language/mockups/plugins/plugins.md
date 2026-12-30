# plugins

a draft. nothing in here exists yet, `night-light` is the example.

a plugin is a folder in `%APPDATA%\memphis\plugins` with two files:

- `plugin.kdl` says who it is, what it wants and which settings it has
- `main.luau` is the code

the metadata isn't exported from the code on purpose. memphis has to know what a plugin wants *before* any of its code runs, and code could answer differently every time.

## the idea

a plugin starts with nothing. there's no `io`, `os` or `require`. what it was allowed to do shows up in the `memphis` table, and everything else isn't there at all.

each permission is as small as it can be. night light can change the screen's colours, but not see the screen. it can know when the sun sets, but not where you are.

## permissions

| name | memphis says | the plugin gets |
| :-- | :-- | :-- |
| `screen-color` | change the colours of your screen | `memphis.screen.set_warmth(kelvin, { fade = seconds })` |
| `quick-settings` | add a tile to quick settings | `memphis.quick.tile { ... }` |
| `shortcut` | react to its own shortcuts | `memphis.shortcut.on(name, fn)` |
| `sun-times` | know when the sun rises and sets, not where you are | `memphis.sun.today()` |
| `notify` | show notifications | `memphis.notify { ... }` |
| `window-titles` | see which windows are open and what they're called | `memphis.windows.list()` |
| `internet "example.com"` | talk to example.com | `memphis.http.get(url)`, only for that site |
| `screen-read` | **see everything on your screen** | `memphis.screen.capture()` |
| `clipboard-read` | **read what you copy, passwords too** | `memphis.clipboard.get()` |

the bold ones start off, even if a plugin insists. one of them together with `internet` gets an extra warning, because that's all it takes to spy on someone.

always there, no permission needed: `memphis.config`, `memphis.clock`, `memphis.every`, `memphis.on`.

never, not even with permission: running programs, reading files outside its own folder, or touching other programs from the inside.

## barriers

1. **the language.** [luau](https://luau.org), because it was made to run code from strangers. frozen built-ins and a frozen `memphis` table, 8 MB of memory, 50 ms per call.
2. **the process.** every plugin runs in its own `memphis-plugin.exe`, inside an appcontainer without any capabilities. if someone breaks out of luau, they're in an empty room. it also means a plugin can crash or run out of memory without taking memphis along.
3. **memphis.** the plugin can only send requests over a pipe. memphis checks each one against what you allowed and against sane limits, like 3400 to 6500 kelvin. the `memphis` table is only there for convenience, this check is the one that counts.

things that are easy to forget, found by trying:

- freeze the tables inside `memphis` too, not just the outer one
- remove `loadstring`, `require`, `getfenv` and `setfenv`. mlua adds some of them back
- refuse luau bytecode, only load source

## what memphis takes care of

- a plugin that stops or crashes leaves nothing behind. colours, tiles and shortcuts go back by themselves
- three crashes in a minute and it stays off until you turn it back on
- an update that wants more than before waits until you say yes. the old version keeps running
- the author's reasons are shown as a quote, so they can't pass as memphis's own words
