# memphis cursors

`light` is white with a dark line, `dark` is the other way around. both have every cursor windows knows, 32 to 128 pixels.

## installing

1. open `light` or `dark`, right click `install.inf` and pick **Install** (on windows 11 that's under "Show more options"). it needs admin, because it copies to `C:\Windows\Cursors`.
2. go to Settings, Bluetooth & devices, Mouse, **Additional mouse settings**, Pointers, and pick **memphis light** or **memphis dark**.

## without admin

copy the files anywhere, put their paths under `HKCU\Control Panel\Cursors` and call `SystemParametersInfoW(SPI_SETCURSORS, 0, NULL, 0)`. an empty value means the windows default.

| file | value |
| :-- | :-- |
| `arrow.cur` | `Arrow` |
| `help.cur` | `Help` |
| `working.ani` | `AppStarting` |
| `wait.ani` | `Wait` |
| `precise.cur` | `Crosshair` |
| `text.cur` | `IBeam` |
| `pen.cur` | `NWPen` |
| `no.cur` | `No` |
| `size-ns.cur` | `SizeNS` |
| `size-we.cur` | `SizeWE` |
| `size-nwse.cur` | `SizeNWSE` |
| `size-nesw.cur` | `SizeNESW` |
| `move.cur` | `SizeAll` |
| `up.cur` | `UpArrow` |
| `hand.cur` | `Hand` |
| `place.cur` | `Pin` |
| `person.cur` | `Person` |

CC BY-SA 4.0, like the rest of the artwork.
