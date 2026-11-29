# Aurion development rules, for every contributor and coding agent. The agent
# files (CLAUDE.md, AGENTS.md) are exact copies of this file and
# scripts/check/agents.py keeps them so: edit this file, then copy it.
# Valid YAML. Sections run most critical first. A rule naming a tool is
# enforced by it.

about: 'Aurion is an open-source, free RGB lighting engine for PCs: native drivers it owns (Lian Li hubs, motherboard ARGB controllers, GPUs, then the rest), an effect engine that evaluates colour at each LED''s place in the room, a headless per-user service that keeps lighting alive with the window closed, and a GPUI app over it. Windows first, Linux next. Never bridge to another RGB program as a backend, never embed a browser engine, never ship WinRing0.'
critical:
  simplicity:
  - Fewest lines that work. Same behaviour in less code wins; nothing clever, nothing cute.
  - 'No abstraction without a second user: no trait, generic, wrapper or layer that only forwards. The Driver trait has many users; a trait for one device does not.'
  - Search before writing (rg for the name and the shape). Use std or the existing helper; the second copy of any logic becomes a shared helper in the module that owns that concern.
  - Smallest change that solves the problem. No drive-by refactors, no speculative options.
  - Delete dead code. No commented-out code, compatibility shims or dead feature flags.
  - Functions stay within 80 code lines and files within 800 (scripts/check/sizes.py; entries in sizes.tsv may shrink, never grow). Duplicated code may shrink, never grow (scripts/check/dupes.py counts clones as jscpd would, against dupes.tsv).
  hardware_safety:
  - A device is real hardware the owner paid for. Never send a byte whose meaning is not written down in docs/protocols/ with its source; unknown commands are never tried on a real device "to see".
  - Never scan a bus. SMBus and GPU I2C talk only to the one address a known device lives at, and only after its PCI or USB ids match an entry in the driver's id table (OpenRGB issue 4888 froze whole machines probing a 9070 XT).
  - Never write to device flash or persistent storage unless the user asked for that action in so many words; the default is volatile state only.
  - Every driver declares its limits (max frame rate, min gap between reports, LED and brightness caps) as consts, and the transport enforces them, not the caller.
  - On exit, crash or device loss, each device is put back in a defined state (its hardware effect or off), never a frozen frame. Drop handles that, and the service installs a panic hook that runs it.
  - 'A protocol fact (report id, byte layout, delay) comes from the owner''s own capture or reverse engineering of the vendor software, or from a source whose licence allows it, and docs/protocols/ names the source. Code is never copied from GPL or unlicensed sources (OpenRGB, liquidctl, SignalRGB plugins); facts are written fresh.'
  correctness:
  - Never claim more than the hardware shows. A device whose reply does not parse is reported as such, never guessed into a model.
  - Determinism where it costs nothing - effects are pure functions of (time, inputs, layout, parameters); the clock is read and slept on only in aurion-hal's pacing module and passed down as a value (clippy.toml disallowed-methods).
  - Never guess a crate API; read docs.rs or ~/.cargo/registry first.
  - Done means a command says done. Check the command's own exit status, never a pipe's.
  - Never edit a test to pass; report the wrong one. Every fix comes with a test that fails without it.
  - 'Push back on a wrong idea, whoever it comes from: say why, then do the right thing or ask.'
  untrusted_input:
  - Bytes from a device, a profile file, a plugin or the IPC pipe may be malformed or hostile. Every read is bounds-checked against that record's own slice, every loop capped. Fed garbage, Aurion errors; it never panics, hangs or balloons.
  - No unwrap, expect, panic!, unreachable!, todo! or unimplemented! outside tests (clippy, deny). Arithmetic on values from outside is checked, saturating or wrapping.
  - Every parser (device replies, profiles, IPC messages, device definitions) has a hostile-input test, and a fuzz target once fuzz/ exists.
  - unsafe lives only in aurion-hal (the OS and driver calls) and tests, each block under a `// SAFETY:` line naming the invariant (unsafe_code, undocumented_unsafe_blocks). A function whose safety depends on its caller is `unsafe fn` with a `# Safety` section.
  realtime:
  - 'Threads have owners: the engine thread renders, one I/O thread per physical device writes, the UI thread only paints. No lock is held across I/O, a sleep, a callback into plugin code, a log line or a render.'
  - The engine hands a frame to a device through a single-slot mailbox; the newest frame wins and nothing queues. A slow device drops frames, it never slows the others.
  - A driver diffs against the last frame it actually sent and skips unchanged reports. Nothing animates means 0 Hz on the wire and the engine thread parked, not polling.
  - No allocation in the steady-state frame path (render, diff, encode, write); buffers are sized once per layout change. A perf change shows benches before and after.
  - 'Bars: service idle under 0.5% CPU and 30 MB RAM; a 60 Hz effect over every owner device under 2% of one core; frame-to-wire latency under one frame; UI first frame under 300 ms (benches/, gate).'
  workflow:
  - 'Work on a `type/topic` branch, one concern per commit; main only moves by fast-forward from a green branch. Before landing, run the review pipeline (logic, security, performance and design reviewers, then a verifier) and fix or answer every P0 and P1.'
  - Parallel agents never share a working tree and never use git stash.
  - 'Commit titles: `type: summary`, lowercase, imperative, plain ASCII, at most 72 characters, no scope, no period; only Co-Authored-By trailers below. Types: add, fix, improve, refactor, perf, docs, test, chore, revert (scripts/check/commits.py).'
  - One commit, one concern, green at every commit. Never commit build output or ignored files.
  gate:
  - '`python scripts/gate.py` is the termination test; green before every commit, or say gate not run. It runs, in order: rules copies, format, comments, typos, sizes, dupes, clippy (all targets, -D warnings), tests, docs (-D warnings), cargo-deny, commits. `--fast` skips tests and docs.'
  - Never silence a lint. Fix it, or put `#[expect(lint, reason = "...")]` on the one site; `#[allow]` is denied (allow_attributes).
  - 'Lint levels live in Cargo.toml [workspace.lints]: lints that flag a bug deny, style warn (an error under the gate''s -D warnings). Tool settings live in clippy.toml, rustfmt.toml, deny.toml, typos.toml, .jscpd.json and .editorconfig. Every crate has `[lints] workspace = true`.'
important:
  layering:
  - 'Crates depend only downward: aurion-core <- aurion-drivers, aurion-hal <- aurion-engine <- aurion-service; aurion-proto is shared by service and ui; aurion-ui talks to the service only over IPC. A lower layer knows nothing of an upper one, in comments too.'
  - aurion-core and aurion-drivers are pure - no I/O, no threads, no OS calls, no clock. Drivers encode and parse packets; aurion-hal moves them. This keeps every protocol testable with written-out bytes.
  - Platform code sits behind cfg(windows) / cfg(target_os = "linux") in aurion-hal only; every other crate builds on every platform.
  - 'The service owns devices and state; the UI is a view. The UI never derives a fact of its own and never touches a device.'
  - aurion-ui pins one GPUI snapshot (gpui-pre or a Zed revision) and one gpui-component release together; a bump is its own commit with the gate green.
  types:
  - 'Values of one type but different meaning get distinct newtypes: VendorId, ProductId, UsagePage, ReportId, LedIndex, ChannelId, DeviceId, Millis, Hz. Struct fields too. No bare u8/u16/usize crossing a module boundary with a domain meaning.'
  - Parse at the boundary into typed structs, then trust them. Constructors validate (Port::new returns Option or Result); invalid states are unrepresentable. Enums over bools, Option over sentinels.
  - 'A width conversion says what it keeps: From, try_from, a named helper; never an integer `as` (cast lints).'
  - Match Aurion's own enums exhaustively; a wildcard arm only over a foreign enum. Never keep a hand-written list of all variants (use strum-style iteration or a const array checked by a test).
  - Code whose safety or correctness depends on call order says so in its type (a typestate or builder), not only in a comment.
  - Check what is assumed unique (device ids, LED ids, profile names) is unique, at the boundary.
  errors:
  - 'Every outcome has a name: a thiserror enum per crate boundary, one variant per cause, carrying the context (device, report id, expected vs got). No bare Option for a failure with several causes, no String errors in libraries; anyhow only in binaries.'
  - Never drop a Result that matters with `let _ =` or .ok(). A refusal the user would not otherwise see is logged once (tracing), not per frame.
  performance:
  - Borrow; never clone to calm the borrow checker. Iterators over index loops, no needless collect, with_capacity when the size is known.
  - No lookup by scanning a list inside a loop over input; index once into a map or set (FxHashMap / IndexMap).
  - 'Bound work in time, not only memory: every wait has a timeout, every retry a cap.'
  portability:
  - Windows x64 first; Linux x64 builds and passes CI from M4. No host-endian byte conversions (host_endian_bytes); protocol bytes use to_le_bytes / to_be_bytes as the spec says. Paths go through Path.
  testing:
  - 'cargo test --workspace runs in the gate. Driver tests are pure: hand-built frames in, expected bytes written out literally, never computed by the code under test.'
  - 'Fixtures differ where the code must not confuse them: inner vs outer ring colours, R vs B vs G (a test with r == g == b proves nothing about colour order), port 0 vs port 3.'
  - One test per kind of failure (too short, wrong report id, bad checksum, out-of-range count).
  - Hardware tests live behind `--features hardware` and `#[ignore]`, never run in CI, and say what device they need.
details:
  docs:
  - Every item has rustdoc (missing_docs, missing_docs_in_private_items, cargo doc -D warnings).
  - 'Line 1 is one third-person sentence (`Returns ...`, `Encodes ...`). Then, only those that apply, in order: prose; `# Errors` for a Result; `# Panics` when reachable (a bug); `# Safety` for unsafe; `# Examples` as a doctest on public entry points.'
  - Fields, variants and consts get one line - meaning, unit, invariant. Identifiers are backticked and items intra-doc linked (doc_markdown).
  - No `//` or `/* */` comments except `// SAFETY:` on unsafe (scripts/check/strip_comments.py); the rest belongs in rustdoc or is not written.
  - Each device protocol has docs/protocols/<vendor>-<device>.md - ids, byte tables, timings, sources, open questions.
  style:
  - Prefer ?, let-else, matches!, map_or, combinators and destructuring. Infer locals; annotate public signatures.
  - From and TryFrom for conversions, #[must_use] on builders and results, derived traits over hand-written ones, pub(crate) by default, one responsibility per module, no magic numbers (named consts with a doc line saying where the value comes from).
  - rust-toolchain.toml pins the toolchain and rust-version moves with it. A new dependency needs a reason no existing one covers (cargo-deny checks bans, licences, sources, advisories).
  workspace:
    crates/aurion-core: 'shared types: ids, colours, positions, layouts, frames, reports.'
    crates/aurion-drivers: 'device protocols: pure packet encoders and reply parsers, one module per device family, each with its id table and limits.'
    crates/aurion-hal: 'OS access: HID enumeration, hotplug and transfers, GPU I2C through the vendor driver library; the only crate with unsafe or OS calls.'
    crates/aurion-probe: 'the M0 hardware spike: a CLI to list devices, read their state and drive the first targets.'
    scripts: 'the gate (gate.py) and its checks under check/.'
    docs/protocols: 'one file per device protocol, the clean-room reference drivers are written from.'
  prefer:
  - avoid: let _ = fallible();
    use: fallible()?;
  - avoid: x as u16
    use: u16::try_from(x)?
  - avoid: fn set(port u8, led usize, on bool)
    use: fn set(port Port, led LedIndex, state Power)
  - avoid: a Mutex<Vec<Frame>> queue between engine and device
    use: a single-slot mailbox, newest frame wins
  - avoid: sleeping 20 ms in the driver because the hub needs it
    use: a MIN_REPORT_GAP const on the driver that the transport enforces
