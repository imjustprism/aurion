# Aurion lighting service

`aurion-service` is a per-user process (not a Windows service) that owns the devices, renders the effects and serves clients over a pipe. The window (`aurion`) starts it from beside itself when it is not running; closing the window leaves the lighting running. The crate is a library (`aurion_service`, whose `family` module `aurion-probe` uses, so the probe proves the service's own bytes) and a thin binary. This file is the first slice: three devices, one colour per unit, no profiles on disk.

## Start, in order

1. Take this user's pipe. A second service of the same user fails here, before it touches a device.
2. Install the panic hook, the console stop handler (Ctrl+C, close) and the hidden session window (log off, shut down).
3. Start the engine thread and serve the pipe, with no devices yet, so a client is answered at once.
4. Scan: take the machine-wide device claim (`Global\aurion-service-devices`), list every HID interface once and every display adapter, keep the ones in the drivers' id tables, and start each device on its own thread. A slow device does not hold up the others.

## Threads

| Thread | Owns | Waits on |
|---|---|---|
| main | the stop | the stop being asked |
| `aurion-device-N`, one per device | the device's link (HID handle or ADL session) and its driver | its frame period, then its mailbox |
| `aurion-start`, one per scan | the start line of the devices it started | each device's start, 10 s in all |
| `aurion-engine` | a copy of the state and the renderer | the model's bell, or the frame period while an effect moves |
| `aurion-pipe` | the pipe listener, held until the devices are put back | a client, 1 s at a time |
| `aurion-client`, one per client, at most 4 | one pipe connection | the next request, 1 s at a time; a client quiet for a minute is let go |
| `aurion-session` | the hidden top-level window | its messages |

No lock is held across I/O, a sleep, a render or a log line: the model's lock is held only to apply a change or hand out the shared list, a mailbox's lock only to move one frame in or out. Each change of the state makes one shared copy of the device list, which the engine and every watcher read.

## Devices and ids

A device's id is the FNV-1a hash of its own identity: its HID interface path, or its PCI instance id. It is the same on every run whatever else is plugged in; two devices with one id are reported and the second is left out. HID devices are opened unshared, so no other program, and no second service, writes to them while this one does. Only the service that holds the machine-wide claim opens devices; another (another user's) lists them as driven elsewhere.

The IT5711 is given its three headers only when its info reply names the owner's controller (`IT5711-GIGABYTE V1.0.19.6`); any other controller is listed with no headers and is sent nothing after that read.

Zones come from each driver's units: the hub's 4 ports, the board's 3 headers, the card's 1. The card carries a caveat the window shows: its white balance is provisional, so reds and greens show dim.

## Frame path

1. A client sends a `Command`; `Model::apply` runs `DeviceList::apply`, the one mutation path, and moves the version on when something changed.
2. The engine thread wakes, renders every device with `aurion_engine::render::Renderer`, and reduces each to one colour per zone (`engine::unit_colours`, the mean of the zone's rendered LEDs). Every device the service drives has one zone of one light per unit, placed where the unit is, so the colour is the effect's colour at that unit's place. While an effect moves it renders at the fastest rate of the drivers started; a still effect is rendered once per change and the thread is parked.
3. Each frame goes into the device's single-slot mailbox: the newest wins and nothing queues, so a slow device drops frames and never slows another.
4. The device thread first waits out its driver's frame period (`Paced::turn`), then takes the newest frame, so a frame is never held a period after it was taken. The driver's `Encoder` encodes only the units that changed (nothing for an unchanged frame, not even an apply), the turn sends them a gap apart, and the frame is recorded as sent only when every packet went.

## Limits (consts in `aurion-drivers`; `aurion-hal`'s `Paced` is their one owner)

| Device | Units | Max frame rate | Min gap | Caps |
|---|---|---|---|---|
| Lian Li SL-Infinity (0CF2:A102, FF72:A1) | 4 ports | 10 Hz | 5 ms | R + G + B at most 460 per LED |
| Gigabyte IT5711 (048D:5711, FF89:CC) | 3 headers, D_LED1 to D_LED3 | 10 Hz | 2 ms | the 50 ms mode-switch settle, carried by its report |
| Sapphire NITRO+ RX 9070 XT (1002:7550 1DA2:E489) | 1 card | 10 Hz | 5 ms | provisional white balance 15/25/255 |

The rates and the IT5711 and card gaps are Aurion's cautious choices, not measured. Reads wait the gap too. Every HID transfer waits at most 1 s and is cancelled after; a transfer that fails or times out marks the device lost. The card's I2C line opens only for a card matched in the id table, and only for its one address.

## What each device is sent

All reports are padded with zeros to the device's report length.

- **Hub, start:** feature `E0 10 61 00` (lighting to software). **Solid change:** for each port whose colour changed (all four on the first frame), port p = 0..3, 5 ms apart: output `E0 30+2p` then 32 inner LEDs as R, B, G (capped), feature `E0 10+2p 01 02 00 00`, output `E0 31+2p` then 48 outer LEDs, feature `E0 11+2p 01 02 00 00`. White is `99 99 99` per LED (153, the cap). **Exit:** the same 16 reports with every LED `00 00 00`: lights off as the static effect.
- **Board, start:** `CC 60 00` and a feature read of the info reply, checked against the owner's controller (before the reset, only to know which controller it is: a request that only reads); then the controller reset (`CC 20 00 00` .. `CC 27 00 00`, `CC 90 00 00` .. `CC 92 00 00`, `CC 28 FF 07`) as `fusion-reset` sent it; then what `fusion-effect` sent: `CC 60 00` and the read again, `CC 48 00` when the firmware takes it, `CC 31 00`, `CC 32 00`, then 50 ms. **Solid change:** the static effect of each header that changed, `CC 25|26|27 20|40|80 00 00 00 00 00 00 00 00 01 FF 00 B G R 00`, then `CC 28` and the changed headers' zone mask (`E0` for all three), 2 ms apart. **Exit:** the three static effects in `00 00 00` and `CC 28 E0`: lights off, still as the board's own effect. Calibration and the flash save are never sent.
- **Card, start:** reads 0x10, 0x0F, 0x1A, 0x1B, 0x1C, 0x3E at 0x28 on the OEM line, 5 ms apart; nothing is written if they do not parse. **First frame:** `0F <- 00`, `10 <- 06`, `1A`, `1B`, `1C` with the colour balanced (white is `0F 19 FF`). **Later Solid changes:** `1A`, `1B`, `1C` only. **Exit:** the colour read at start into `1A`, `1B`, `1C`, then `0F <- 00` and `10 <-` the mode read (with external control on: the mode, then `0F <- 01`; mode `FF` is never written). `0x3E` is never written.

The service starts every device solid white at full brightness, the last lighting the owner asked for.

## Pipe and messages (`aurion-proto::wire`, `message`)

`\\.\pipe\aurion-<user SID>`, byte mode, remote clients refused (`PIPE_REJECT_REMOTE_CLIENTS`), one ACE granting the user (`D:P(A;;GA;;;<SID>)`), first instance exclusive. A client that connects and leaves before its connect is taken is cleared and the pipe listens again. If the pipe can no longer take clients, the whole service stops. Clients open it with identification-level impersonation only.

A frame is a `u32` little-endian length, then the version (2), a tag, the body and an end byte `A5`. Requests are capped at 4 KiB, replies at 1 MiB; names at 64 bytes, notes (a fault's cause, a caveat) at 255, devices at 64, zones at 32, LEDs in a list at 65 536; every value goes through its type's own check, and a frame once begun must arrive whole within 2 s (the window allows 5 s for a reply). Every enum's wire tag is written out in a test. Requests: `Hello`, `ListDevices`, `Apply(Command)`, `Watch { since }`, `Rescan`, `Stop`. Replies: `Welcome`, `State { version, devices }`, `Applied { version }`, `Refused(CommandError)`, `Refusal(HelloFirst | Malformed | Busy)`, `Stopping`. A watch answers once the version passes `since`, or after 15 s with the state as it is. A rescan answers with the version after it. A request that does not decode gets `Malformed` and the connection ends.

## Faults

A device that is not driven is `Control::Faulted { fault, lighting }`: it keeps the lighting it was asked to show, and carries its cause in the system's or the device's words, which every client sees. `NotOpened` (the system would not open it), `AlreadyDriven` (another Aurion service holds the claim), `UnknownReply` (it answered in a way Aurion does not know; nothing more was sent), `WriteFailed` (a write failed while it started), `NoAnswer` (it did not start within 10 s), `Lost` (a transfer failed while driven; the restore is tried and the thread ends). A rescan tries every faulted device whose thread has ended again.

## Stopping

A `Stop` request, Ctrl+C or a console close (console handler), and the end of the session (the hidden window's `WM_ENDSESSION`) all run the same path: ask the stop and wait up to 4 s for it. The main thread then stops the model (the engine, watchers and clients end), waits for a running rescan so no device starts after, tells every device thread to put its device back, and waits up to 3 s in all; it reports how many devices were changed and not put back, or did not end. The pipe is held until then, so no second service starts meanwhile.

A device whose start fails after a write is put back before its thread ends. A panic on any thread runs the hook: the usual message, the panicking thread's own device put back when it is not mid-transfer (else it is counted as not put back), the stop asked, then every other device thread's, waiting up to 2 s, before the process aborts.

## Open for the owner

The rules' crate graph (`aurion-core <- aurion-drivers, aurion-hal <- aurion-engine <- aurion-service; aurion-proto shared by service and ui; aurion-ui talks to the service only over IPC`) is not followed in two places, and the rule text was not changed:

1. `aurion-engine` depends on `aurion-proto`: the one renderer reads the device list, for the service's engine thread and the window's previews alike.
2. `aurion-ui` depends on `aurion-hal`, for the pipe, starting the service and the pacing clock only; the gate's `ui hal` step fails when the app names any other part of it.

`aurion-probe` depends on `aurion-service`'s library, so it proves the service's own bytes.

## Not verified

- Nothing here has run on the owner's hardware; the coordinator runs it.
- HID transfers go through overlapped `IOCTL_HID_SET_FEATURE` / `IOCTL_HID_GET_FEATURE` and `WriteFile` with a 1 s limit, opened unshared, instead of the shared `HidD_SetFeature` / `HidD_GetFeature` the first probe runs proved; the bytes are the same. An unshared open fails while L-Connect or another program holds the device.
- That the session window receives `WM_ENDSESSION` in a service started by the window with no console, and that the console handler gets Ctrl+C when there is a console.
- That another user's service sees the global claim as held (the claim is created with the default security, so another user's open may be refused rather than find it; both are taken as held).
- That the per-user pipe refuses another user's client; the client does not yet check the pipe's owner, so another user's process could take the name first.
- An ADL call cannot be bounded in time; a stuck one holds only the card's own thread.
- A stop that comes during a rescan waits for the rescan; not exercised by a test.
- The service has no log file; reports go to stderr, which a service started by the window discards. A device's fault and cause reach every client through the device list.
