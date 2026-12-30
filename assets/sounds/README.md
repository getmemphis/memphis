# memphis sounds

23 sounds, made from scratch: a wooden mallet, an eighties electric piano, little pops and a bit of air. nothing is sampled. WAV, 16 bit, 44.1 kHz, stereo.

the ones you hear all the time (launcher, switches, volume, workspaces) are the quietest, calls and timers the loudest.

`sign-in.wav` follows the sign-in animation when the pc is ready right away. on a slow one, play it from 0.62 s in, when the door opens.

windows names go under `HKCU\AppEvents\Schemes\Apps\.Default\<name>\.Current` (`EmptyRecycleBin` is under `Apps\Explorer`).

| file | for | windows names |
| :-- | :-- | :-- |
| `sign-in.wav` | Signing in, timed to the animation | `WindowsLogon` |
| `sign-out.wav` | Signing out or shutting down | `WindowsLogoff` |
| `notification.wav` | A new notification | `Notification.Default`, `SystemNotification` |
| `message.wav` | Someone wrote to you | `Notification.IM`, `Notification.Mail` |
| `call.wav` | An incoming call, loops | `Notification.Looping.Call` |
| `timer.wav` | A timer or alarm is done | `Notification.Looping.Alarm` |
| `done.wav` | Something finished well | `SystemAsterisk` |
| `question.wav` | It needs an answer | `SystemQuestion`, `WindowsUAC` |
| `warning.wav` | Careful | `SystemExclamation`, `.Default` |
| `error.wav` | That did not work | `SystemHand`, `DeviceFail` |
| `battery-low.wav` | The battery is getting low | `LowBatteryAlarm` |
| `connect.wav` | Something was plugged in | `DeviceConnect` |
| `disconnect.wav` | Something was unplugged | `DeviceDisconnect` |
| `lock.wav` | Locking |  |
| `unlock.wav` | Unlocking | `WindowsUnlock` |
| `screenshot.wav` | Taking a screenshot |  |
| `trash.wav` | Emptying the recycle bin | `EmptyRecycleBin` |
| `open.wav` | The launcher opens |  |
| `close.wav` | The launcher closes |  |
| `toggle-on.wav` | A switch goes on |  |
| `toggle-off.wav` | A switch goes off |  |
| `volume.wav` | Changing the volume |  |
| `workspace.wav` | Going to another workspace |  |

CC BY-SA 4.0, like the rest of the artwork, inspired by Microsoft's (c) Windows(tm) 7
