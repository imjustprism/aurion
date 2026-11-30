# Aurion lighting service

`aurion-service` is a per-user process (not a Windows service) that owns the devices, renders the effects and serves clients over a pipe. The window (`aurion`) starts it from beside itself when it is not running; closing the window leaves the lighting running. This file is the first slice: three devices, one colour per unit, no profiles on disk.

## Threads

| Thread | Owns | Waits on |
|---|---|---|
| main | the stop | the stop being asked (Ctrl+C, console close, log off, shut down) |
| `aurion-device-N`, one per device | the device's link (HID handle or ADL session) and its driver | its mailbox |
| `aurion-engine` | a copy of the state and the renderer | the model's bell, or the frame period while an effect moves |
| `aurion-pipe` | the pipe listener | a client, 250 ms at a time |
| `aurion-client`, one per client, at most 4 | one pipe connection | the next request, 500 ms at a time |

No lock is held across I/O, a sleep, a render or a log line: the model's lock is held only to apply a `Command` or copy the state; a mailbox's lock only to move one frame in or out.

## Frame path

1. A client sends a `Command`; `Model::apply` runs `DeviceList::apply`, the one mutation path, and moves the state's version on when something changed.
2. The engine thread wakes, copies the state, renders every device with `aurion_engine::render::Renderer`, and reduces each device to one colour per zone (`engine::unit_colours`, the mean of the zone's rendered LEDs). Every device the service drives has one zone of one light per unit (port, header, card), placed where the unit is, so the reduction is the effect's colour at that unit's place. While an effect moves it renders at 10 Hz (the fastest any driver takes); a still effect is rendered once per change and the thread is parked.
3. Each frame goes into the device's single-slot mailbox. A frame not yet taken is replaced: the newest wins and nothing queues, so a slow device drops frames and never slows another.
4. The device thread takes it; the driver's `Encoder` compares it with the frame last committed and encodes only the units that changed (nothing for an unchanged frame); `Paced::send_frame` waits out the driver's frame period and each packet's gap, then sends. The frame is recorded as sent only when every packet went.

## Limits (consts in `aurion-drivers`, enforced by `aurion-hal`'s `Paced`)

| Device | Units | Max frame rate | Min gap | Caps |
|---|---|---|---|---|
| Lian Li SL-Infinity (0CF2:A102, FF72:A1) | 4 ports | 10 Hz | 5 ms | R + G + B at most 460 per LED |
| Gigabyte IT5711 (048D:5711, FF89:CC) | 3 headers, D_LED1 to D_LED3 | 10 Hz | 2 ms | 256 LEDs per header (direct mode, unused) |
| Sapphire NITRO+ RX 9070 XT (1002:7550 1DA2:E489) | 1 card | 10 Hz | 5 ms | provisional white balance 15/25/255 |

The rates and the IT5711 and card gaps are Aurion's cautious choices, not measured. Every HID transfer waits at most 1 s and is cancelled after; a transfer that fails or times out marks the device lost.

## What each device is sent

All reports are padded with zeros to the device's report length. "Frame" waits at least 100 ms after the previous frame began.

- **Hub, start:** feature `E0 10 61 00` (lighting to software). **Each frame:** for each port whose colour changed (all four on the first frame), port p = 0..3: output `E0 30+2p` then 32 inner LEDs as R, B, G (capped), feature `E0 10+2p 01 02 00 00`, output `E0 31+2p` then 48 outer LEDs, feature `E0 11+2p 01 02 00 00`, 5 ms apart. White is sent as `99 99 99` per LED (153, the cap). **Exit:** the same 16 reports with every LED `00 00 00`: lights off as the static effect.
- **Board, start:** feature `CC 60 00`, a feature read of the info reply (nothing else is sent if it does not parse), the controller reset (`CC 20 00 00` .. `CC 27 00 00`, `CC 90 00 00` .. `CC 92 00 00`, `CC 28 FF 07`), then `CC 48 00` when the firmware takes it, `CC 31 00`, `CC 32 00`, and 50 ms. **Each frame:** the static effect of each header that changed, `CC 25|26|27 20|40|80 00 00 00 00 00 00 00 00 01 FF 00 B G R 00`, then `CC 28` and the changed headers' zone mask (`E0` for all three), 2 ms apart. **Exit:** the three static effects in `00 00 00` and `CC 28 E0`: lights off, still as the board's own effect. Calibration and the flash save are never sent.
- **Card, start:** reads 0x10, 0x0F, 0x1A, 0x1B, 0x1C, 0x3E at 0x28 on the OEM line, after the four PCI ids matched; nothing is written if they do not parse. **First frame:** `0F <- 00`, `10 <- 06`, `1A`, `1B`, `1C` with the colour balanced (white is `0F 19 FF`). **Later frames:** `1A`, `1B`, `1C` only. **Exit:** the colour read at start into `1A`, `1B`, `1C`, then `0F <- 00` and `10 <-` the mode read (with external control on: the mode, then `0F <- 01`; mode `FF` is never written). `0x3E` is never written.

The service starts every device solid white at full brightness, the last lighting the owner asked for.

## Pipe and messages (`aurion-proto::wire`, `message`)

`\\.\pipe\aurion-<user SID>`, byte mode, remote clients refused (`PIPE_REJECT_REMOTE_CLIENTS`), one ACE granting the user (`D:P(A;;GA;;;<SID>)`), first instance exclusive so a second service fails before touching a device. Clients open it with identification-level impersonation only.

A frame is a `u32` little-endian length, then the version (1), a tag, the body and an end byte `A5`. Requests are capped at 4 KiB, replies at 1 MiB; text at 64 bytes, devices at 64, zones at 32, LEDs in a list at 65 536; every value goes through its type's own check. Requests: `Hello`, `ListDevices`, `Apply(Command)`, `Watch { since }`. Replies: `Welcome`, `State { version, devices }`, `Applied { version }`, `Refused(CommandError)`, `Refusal(HelloFirst | Malformed | Busy)`. A watch answers once the version passes `since`, or after 5 s with the state as it is. A request that does not decode gets `Malformed` and the connection ends.

## Faults

A device that does not start is listed as `Control::Faulted`: `NotOpened` (the system refused it; another program may hold it), `UnknownReply` (it answered in a form Aurion does not know; nothing was written), `NoAnswer` (it did not start within 10 s), `Lost` (a transfer failed while driven; the restore is tried once and the thread ends). The window says the fault in plain words.

## Stopping

Ctrl+C, a console close, log off and shut down call the console handler, which asks the stop and waits up to 4 s. The main thread stops the model (the engine and clients end), tells every device thread to put its device back, and waits up to 3 s in all. A panic on any thread runs the hook: the usual message, the panicking thread's own device put back when it is not mid-transfer, then every other device thread's, waiting up to 2 s, before the process aborts.

## Not verified

- Nothing here has run on the owner's hardware; the coordinator runs it.
- The 1 s HID transfer limit and the overlapped `IOCTL_HID_SET_FEATURE` / `IOCTL_HID_GET_FEATURE` path replace `HidD_SetFeature` / `HidD_GetFeature` the probe proved; the bytes are the same.
- Console events reach a process started with `CREATE_NO_WINDOW`; log off and shut down without a console handler call are not handled.
- An ADL call cannot be bounded in time; a stuck one holds only the card's own thread.
- A panic inside a transfer on a device thread cannot put that device back (its link is in use).
- Another user's process could create this user's pipe name first; the client does not yet check the pipe's owner.
