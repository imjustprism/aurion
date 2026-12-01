# Aurion UI: design direction and build spec

**Direction A, 2026-12-01 (governs over everything below where they differ).** The owner
approved direction A from rendered boards (P1 to P16, details D1 to D4) and asked for it built
as drawn. Sections 4 to 6 and 8 to 13 describe the build as it is now; sections 1 to 3 are
the first direction's reasoning, kept as written for its research.

- **Shell.** One window on a translucent frame (the window material, section 4.1). A 48 px
  titlebar holds only the app button (the mark, "Aurion" and a chevron; it opens the app
  menu), the sidebar's toggle, a 320 px search field centred in the window that opens the
  command palette (hint `Ctrl K`), and the window buttons. The sidebar sits on the frame with
  no panel and no edge; beside it one rounded card (radius 12, solid in the theme's centre
  colour, inset 8 px at its right and bottom) shows one page. The window manager draws the
  window's corners and its 1 px edge: the app asks it for round corners and an edge in the
  palette's `edge` tone (`material::round_window` through `aurion_hal::frame`, white at 7%
  over the frame on dark, black at 10% on light). Its round corner is 8 px, not the boards'
  14: a larger radius needs the app to draw its own shape on a window with square system
  corners, and the material's blur would still fill the square around it (section 9).
- **Sidebar** (`left.rs`, 240 px): All lights; each device (its Lucide icon and name) with its
  units indented under it while it is ready to light; a live colour dot at a row's right (the
  first LED of the unit, the one colour the hardware shows), the attention dot with a halo on
  a device waiting for its LED counts, an unplugged mark on one not driven now, nothing and a
  dim name on one Aurion cannot drive; a 24 px gap; Effects; Profiles with the shown profile's
  name quiet at the right; Settings at the foot. A selected row is the selected fill only. The
  arrows move through the lights as before; Right and Left show and hide a device's units.
  Ctrl+B or the toggle folds it away entirely, fading over 160 ms; the card then takes the
  8 px inset at its left too.
- **Lights page** (`pages/lights.rs`): the title (20/28) over one quiet line (15/22), then the
  effect list (36 px rows, the running effect on the selected fill; a click sets it) and to its
  right: on a device, one live colour bar per unit (48 px, its name under it; one bar alone for
  a one-unit device); on All lights, each device with its icon, name, effect or state and its
  units' dots, a chevron to the page of one that waits; then the chosen effect's name and one
  line on it, its control rows and, apart, Brightness. Control rows are 40 px: the label in a
  112 px column, the control in 244 px, the value 16 px after it (`params.rs`). The main
  colour is nine round presets across the control column with the hex field after them; a
  second colour a presets row; a step a slider (track 4 px on the track fill, filled and
  thumbed in the text colour); the direction a select; what it runs across a segmented
  control. A unit picked alone shows the 144 px colour ring with the presets and the hex field
  beside it when its effect takes a colour, and its line says a change there changes the whole
  device. Every device's brightness row shows the brightness its lighting holds; the window
  claims no limit the service does not report. The columns are 200, 48 and 520 px, or 184, 32 and 468 px in a card
  narrower than they need with 48 px round them (the minimum window), and the block keeps a
  436 px least height so the title stays put. That is the tallest column, a device of several
  units running Chase (bars, 16 px, the effect's name, its six rows, 8 px, brightness), so it
  fits the 442 px the smallest window leaves under the title without scrolling.
- **States** (`pages/states.rs`), each a short block in the middle of the card: no device
  (the radar picture at 200 px, "No supported device is connected" and Look again; while the
  link fails, "The lighting service isn't reachable", what it said, and Start the service,
  which links again and so starts it; while connecting, no action); a device waiting for its
  counts (its name, "Needs its LED counts" and the count form: a row per header with its
  printed label in the key face and a 112 px field, then Save counts in the attention colour);
  a device not driven now (its name, why, and Look again); one Aurion cannot drive (its name
  and why).
- **Effects page** (`pages/effects.rs`): "Effects", the list with the effect shown chosen, and
  beside it that effect running live as a 48 px band of 40 cells, its name and line, a
  Settings row naming what it sets, and a Use on row: a select of All lights and each ready
  device, and Apply, which sets the effect there.
- **Profiles page** (`pages/profiles.rs`): each saved profile as a 56 px row, the shown one on
  the control fill marked "Active" (or "Active, changed since"); a click shows another; New
  profile opens the naming popover under it. Each row's actions button (an ellipsis at its
  right) opens the profiles' menu on that profile: Save, Rename, Duplicate, Delete.
- **Layout** keeps its canvas, filling the card on the stage colour; no sidebar entry leads to
  it, Ctrl+4 and the command palette do.
- **Floating layers**: menus, selects and the palette are 12 px radius on the panel colour with
  a 1 px edge, 32 px rows with the icon 12 px before the label and the key hint in the mono
  11/16 face, groups split by 8 px of space. The app menu, 264 px wide, opens under the app button: About,
  Settings; the theme switch, reduced animation; the command palette, the sidebar; Quit. The
  command palette is 560 px wide, 120 px under the window's top, over a veil of black at 45%.
- **Settings window** (opens at 1000 x 680, as large as Zed's, clamped to the display's work
  area; at least 760 x 480, the boards' size, which the owner overruled; its left column 240 px
  as the main sidebar): its categories (Appearance, General, About, each with its Lucide icon)
  on the frame under the search field, and the chosen category's rows in a card under its
  title, top-left with 32 px round them and 32 px between the title and the first row's text.
  Every row is one component (`settings::row`, the same on Appearance, General and a search):
  the title (15/22) over its line (13/18, quiet) in a column up to 440 px, 24 px, then the
  control centred on the row against the block's right edge (selects 200 px); 16 px above and
  below, the quiet divider between rows, so a two-line row is 72 px and a row whose text wraps
  grows. The block is at most 664 px. The preferences file shows its path in full in the mono
  face when it fits (else it is cut at its end), with its state ("Saved") quiet beneath it,
  left-aligned with it.
  About shows the ring banner, a 1 px full-width line in the `border` tone at its bottom edge
  (`kit::section::divider`), the mark, "Aurion" and the version, then the facts.
- **Window buttons** are drawn as Windows 11 draws its own: 46 px wide and the titlebar's
  height, flush to the corner, 10 px glyphs from Segoe Fluent Icons (else Segoe MDL2 Assets;
  found once at start, nothing bundled), close red with a white glyph under the pointer. The
  titlebar's parts sit side by side (`titlebar::PARTS`) with the drag area between the
  buttons: gpui answers Windows' hit test with the first caption area in paint order that
  holds the pointer, so a drag area under the buttons would make every press a window move.
  The search field lies over the drag area and blocks the pointer from it.
- **What left.** The inspector and its Details tab, the stage with its fan drawing (`hardware`,
  `rings`, `pages/stage`, `pages/fit` and the rings bench), the docks' resize handles, the
  rail, the profile select at the sidebar's foot, "Apply to" (copying one device's lighting to
  all), the header's facts line, and the accent that followed the selected lights' colour.

How to read the rest: section 3 is the first direction's reasoning, sections 4 to 6 the spec,
section 7 the list a reviewer checks the build against, section 9 what was not verified.

---

## 1. Critique of the current build

Reviewed: `target/ui-shots/devices.png`, `target/ui-shots/detail.png`, and
`crates/aurion-ui/src/` (theme, titlebar, sidebar, banner, device_card, detail, controls,
led_preview, app).

First impression, two seconds: the eye lands on the "Your setup" banner and its violet button,
not on the lights. The screen reads as a SaaS dashboard template that happens to contain LED
drawings. Every pattern below is one a reader has seen on a hundred generated pages, which is
why the whole reads as generated even though each piece is tidy.

| # | Pattern in the build | Where | Why it reads as generated |
|---|---|---|---|
| 1 | Violet accent on blue-violet tinted black, plus a violet-to-teal gradient | `theme.rs` (`VIOLET`, `TEAL`, `aurora()`), logo square, nav indicator, banner wash | The single most recognised tell. The palette says nothing about lights or hardware; it is the default one. |
| 2 | Hero banner: big "Your setup", a summary line, one primary button | `banner.rs::hero` | A landing-page pattern inside a tool. It spends 100 px of height on a sentence, and the same sentence is also in the titlebar chip and on the cards. |
| 3 | Everything is a rounded card, in a grid | `device_card.rs`, the sidebar "Preview data" box, the zone box, the preview box in the panel | Uniform cards with picture, title, subtitle, pill, meta. The graphics card gets a 156 px stage to show one bar. Cards are nested in a rounded panel that is nested in the window: three radii (8, 12, 16) stacked. |
| 4 | Status pills everywhere | card pill, panel pill, titlebar chip, sidebar dot | "Connected" in green is stated three times although it is the normal state. Tinted-fill pill with a coloured dot is the stock badge. Effect choices are also pills. |
| 5 | Glow | `led_preview.rs` (`BoxShadow`, `GLOW_BLUR`), banner gradient wash | Blurred halos and a gradient wash are the "make it pop" defaults. They also smear the one thing the user came to judge: the LED colour. |
| 6 | Sidebar with four destinations, three of them empty | `sidebar.rs`, `app.rs` | Effects, Layout and Settings show promise copy ("Your effect library will live here: build, layer and save lighting…"). Navigation to nothing is fake breadth. The active row has a gradient bar on its left edge, itself a named tell, and each row has a generic icon (a CPU for "Devices"). |
| 7 | Floating rounded content panel inset in the window | `app.rs` shell | The "app inside a rounded sheet" shell. It costs margin on every side and adds a fourth nesting level. |
| 8 | Invented data and dead controls | `sample.rs`, `detail.rs`, `devices.rs` | The motherboard draws 72 orange LEDs from an assumed 24 per header. The graphics card accepts changes that "only show in the preview". "Set up" is a button whose tooltip says "Available soon". Each change raises a toast, "Colour applied to the preview". This breaks the repository's own rule: never claim more than the hardware shows. |
| 9 | One voice of type | all screens | Segoe UI at 12 to 15 px, regular or semibold, everywhere; the only large type is the banner. Size, weight and spacing step evenly, so nothing leads. |
| 10 | Low density | Devices screen | A 1180 x 760 window shows three devices and about a dozen facts. A tool for a rig should show the whole rig at once with room to spare. |
| 11 | Filler copy | banner, pills, placeholders | "Your setup", "Review setup", "Driver coming", "…will live here". Words that fill a slot instead of saying a fact. |

What works and is kept:

- Plain device names with the model as a second line ("Lian Li fan hub", "UNI HUB SL-Infinity").
- The preview follows the real topology: two rings per fan, a row per strip, one bar for a
  single-colour device.
- The needs-setup sentence explains what to do in the user's terms.
- Every colour and size is a named token in one file; accessibility labels, focus handles and
  keyboard activation are already wired. The rebuild keeps that discipline and swaps the values.

Accessibility of the current build: text contrast was handled (muted text was lifted to 4.5:1).
The misses are structural: status is carried by colour plus a word in a pill (fine) but the
selected card differs from an unselected one mainly by a violet border, and the violet focus
ring is the same colour as selection, so keyboard focus and selection cannot be told apart.

---

## 2. Research findings

Method and limits. I searched for what designers identify as generated-looking UI and read the
pages marked "read" below; items marked "search summary" were seen only as search-result
summaries. I measured the owner's reference screenshot directly (pixel samples). For the
hardware-control apps I found little first-hand design writing; what I could source is cited,
and the paragraph headed "from general knowledge" is not verified this session.

### 2.1 What reads as generated, and the stated fix

- Kosta Canatselis, "Spot the slop: a UI designer's guide to fixing AI defaults" (read):
  typography with no opinion (Inter plus system fallback); the decorative purple-to-blue
  gradient; headlines that could describe any product; uniform padding, radius and card height;
  only the happy path designed; motion that is absent or identical everywhere; everything
  visible at once; the coloured line on a panel's left edge. Fixes: one face with personality
  and one for body; colour used by function; break uniformity so the primary thing is larger or
  heavier; design the empty, loading and error states.
  https://world.hey.com/kostac/spot-the-slop-a-ui-designer-s-guide-to-fixing-ai-defaults-4c448c9c
- Anthropic, "Prompting for frontend aesthetics" cookbook (read): names Inter, Roboto, Arial,
  Open Sans, Lato, system fonts and Space Grotesk as converged-on defaults; purple gradients;
  "timid, evenly distributed palettes"; predictable layouts; scattered micro-interactions.
  Recommends one distinctive font used decisively, a cohesive theme with a dominant colour and
  sharp accents, and layouts designed for the specific context.
  https://platform.claude.com/cookbook/coding-prompting-for-frontend-aesthetics
- Why purple (search summary): Tailwind's indigo defaults and years of gradient-on-dark shots
  became the statistical middle that models reproduce.
  https://dev.to/alanwest/why-every-ai-built-website-looks-the-same-blame-tailwinds-indigo-500-3h2p
- Ban lists that agree on cards-by-default, pill badges, nested cards and three-card grids
  (search summary): https://github.com/Laith0003/ux-skill/wiki/Anti-AI-slop-ban-list

A caution that follows from the same sources: a neutral-black page with a white button and
uppercase mono labels is also a recognisable style. It stops being a costume only if the
structure is the product's own. So Aurion takes the reference's surface language and applies it
to a layout no landing page has: a table of physical lights with the LEDs drawn in the rows.
Uppercase mono is used where it labels a column, a section or a control, and never as an
"eyebrow" line above a heading.

### 2.2 What makes regarded tools feel designed

- Linear, "How we redesigned the Linear UI" (read): the stated goals were to reduce visual
  noise and "increase the hierarchy and density of navigation elements"; they limited blue in
  the chrome for "a more neutral and timeless appearance", built themes from three variables
  (base, accent, contrast), cut icons where they had multiplied, and aligned labels, icons and
  buttons across the sidebar. Lesson for Aurion: neutral chrome, few icons, alignment and
  density over decoration. https://linear.app/now/how-we-redesigned-the-linear-ui
- Wooting, "Wootility v5: what you told us" (read): 6,378 responses, 4.5 of 5 overall; visual
  design, ease of use and stability scored highest; feature explanation and discoverability
  scored lowest, and Wooting's response is in-context guidance. Lesson: a hardware tool can be
  dark and spare and still be liked, but it must say what a control does where the control is.
  https://wooting.io/post/wootility-v5-what-you-told-us
- SignalRGB, "Navigating SignalRGB" (read): the sidebar holds Discover, Shop, Library,
  Lighting, Devices, Cooling, Macros, Monitoring and Settings, with a persistent effect player.
  Lighting, devices and layout are three separate places. Lesson: the competitor is broad and
  store-shaped; Aurion's advantage is one screen where you see every light and change it.
  https://docs.signalrgb.com/quick-start/understanding-the-dashboard/
- SignalRGB layouts (search summary of its docs): a layout is a canvas where each device is a
  labelled box, new devices start stacked in the centre, and the documented workflow is to hide
  everything and unhide devices one at a time. A user on the ROG forum asks for the Layouts
  page to be "more easily managed". Lesson: a spatial canvas is the right tool for arranging
  and a poor one for everyday control, so it is its own mode, not the home screen.
  https://docs.signalrgb.com/guides/device-configuration/about-layouts/
  https://rog-forum.asus.com/t5/downloads-for-software/software-signalrgb/td-p/921452
- OpenRGB (search summary): described by users as lean and functional with a harder setup;
  its interface is a stock widget toolkit. Lesson: plain is acceptable to this audience; the
  gap to fill is clarity during setup, not polish for its own sake.
  https://alternativeto.net/software/openrgb/about/
- Zed (source read in the cargo registry, plus a secondhand note): GPUI's Windows default UI
  font is Segoe UI (`gpui-pre-windows/src/direct_write.rs`); Zed itself ships IBM Plex Sans and
  Lilex so that metrics are the same on every platform. Lesson: bundling the fonts is the
  normal way to get a stable look in GPUI, and IBM Plex is proven in this renderer.
  https://github.com/penso/arbor/pull/36

From general knowledge, not verified this session: Ableton Live and Bitwig keep a flat,
borderline-severe device panel where every pixel is a control or a reading; the Stream Deck
app's main object is a picture of the hardware's key grid that you manipulate directly; Things
and Raycast earn their feel from spacing discipline and a keyboard path, not ornament. The
common thread with the sourced items: a clear primary object that mirrors the real thing,
density, restraint, and one justified idea of identity. Logitech G HUB, NZXT CAM, Elgato Wave
Link, Philips Hue and Nanoleaf were not studied; no claim is made about them.

### 2.3 The reference, measured

Pixel samples from the owner's screenshot (lossy WebP, so values are within a step or two):

| Element in the reference | Sampled |
|---|---|
| Page background | `#0C0C0C` |
| Outlined button fill | `#111111` |
| Horizontal and vertical rules | `#1F1F1F` to `#242424` |
| Table header fill | `#242424` |
| Table outer border, small icon tiles | `#333333` to `#3B3B3B` |
| Heading and solid button | `#FFFFFF` |
| Table cell text | `#F7F7F7` |
| Body text | about `#AFAFAF` |
| Uppercase label, column header | about `#8A8A8A` to `#959595` |
| Amber tag: text on fill | about `#988B6B` on `#25231D` |
| Toggle, on | about `#4A649C`, white thumb |

A second batch of twelve screenshots of the same site (pricing, limits table, teams, the nested
console view, sign-in) added these:

| Element in the reference | Sampled | Taken into Aurion as |
|---|---|---|
| Segmented-control tray | `#161616` | `TRAY` |
| Selected segment, active nav item | `#1F1F1F` fill, text goes near-white; no accent colour | `SELECTED` |
| Table header band | `#181818`, corners about 3 px, no rule under it | `BAND` |
| Search field | `#242424` fill, no border, small icon, sans placeholder | `FIELD` |
| Inline value chip ("$1,000") | `#2F2F2F` fill, 3 px corners | `CHIP` |
| Plain panel / highlighted panel | `#131313` / `#1F1F1F`, no visible border | not used: Aurion has no panels-as-boxes |
| Thin data bars, 4 px, on a `#1A1A1A` track | steel `#7497B9`, sand `#BFAE88` | the bar shape and track; see 4.1 for colour |
| Other data hues (gauge chart) | lavender `#857CA6`, teal `#7EA6AF`, sage `#8AAE95`, clay `#BA937C` | reserved data palette |
| Status chips | green text on `#163F26`; sand text on `#4A4124`; "Pending" as amber text alone | tags, for abnormal states only |
| Sign-in page ground | `#080808` | not used; one ground, `#0C0C0C` |

What the batch confirms: hairlines run the full width and height of the page as a visible grid;
the active navigation item is a lighter fill, not a colour; every accent is desaturated and
appears only inside data; buttons are white-solid or hairline-outlined with uppercase mono
labels; lists are flat rows with right-aligned numbers. Three things in it are deliberately not
taken. The pricing and provider **cards**: Aurion's rows carry the same content flat. The green
**"Connected" chip**: in Aurion a working device is unmarked (principle 4), because on a rig
where nearly everything is connected the chip would repeat on every row. The **bottom fade** on
clipped lists and the **dotted texture**: the list scrolls instead, and the texture would cost
a quad per dot on every repaint while an effect animates, so the Lights screen has none.

Its typeface is reported by third-party write-ups to be Berkeley Mono, a paid font (not
confirmed from the site's own CSS). Aurion uses an open-licence family instead; see 4.2.

---

## 3. Direction

**In one paragraph.** Aurion is a lighting console, drawn like a technical sheet: a neutral
near-black window divided by one-pixel rules into a table of your lights on the left and the
controls for the selected light on the right. There are no cards, no gradients, no glow, no
shadows and no brand colour; corners are square or two pixels. A mono face (IBM Plex Mono)
carries the name, the labels and every number; a plain sans (IBM Plex Sans) carries names and
sentences. The only strong colour on screen is the LEDs themselves, drawn as small flat squares
in the layout the hardware really has, and an unlit or unknown LED is drawn as exactly that.
Status is silent when things work and one small tag when they do not.

**Principles.**

1. **Colour is data.** Chrome is grey. A hue on screen is either an LED's colour or one of three
   rare signals (amber: needs you; red: failed; blue: a switch is on, or keyboard focus).
   Anything else coloured is a bug.
2. **Draw the hardware, and only what is known.** Fans are two rings, strips are rows, a
   single-colour card is one bar, in the device's real order and count. A count Aurion does not
   know is shown as unknown, never guessed. A device Aurion cannot drive shows no controls.
3. **Rules, not boxes.** Structure comes from alignment and hairlines between regions and rows.
   Nothing floats, nothing nests, nothing has a shadow. If two things need separating, a
   one-pixel line or 16 px of space does it.
4. **Silence is the normal state.** A working device has no badge, no green, no toast. The
   lights changing is the feedback. Words appear when the user must act or something broke, and
   then they say what happened and what to do.
5. **One screen for the job.** Seeing every light and changing it happens on one screen with one
   mechanism: select a row, use the panel. A destination exists in the navigation only when it
   works.

---

## 4. Tokens

Every size, radius and space is a named constant in `crates/aurion-ui/src/theme.rs`; every
colour is a field of the active `Palette` in `crates/aurion-ui/src/palette.rs`. A view file holds
no hex value. Contrast ratios are WCAG 2.1 relative-luminance ratios, computed by a test.

### 4.1 Colour: themes as data

A theme is a `Palette`: a base (dark or light) and colours by role. The active palette is app
state; every view reads it through `pal(cx)` and nothing else. Controls and selections are not
palette colours but fills over what they lie on (`palette::fill`): white at 5, 9 and 13% on a
dark theme, black at 4.5, 7.5 and 11% on a light one, for a control, a selected row and a
slider's track; so a selected sidebar row on the translucent frame and a selected effect on
the card read alike, in every theme.

| Role | Dark (default) | Light |
| --- | --- | --- |
| window (the frame) | `#0D0D0D`, painted at the material's alpha | `#F0F0EE` |
| centre (the card), panel (floating layers) | `#161616`, `#1D1D1D` | `#FFFFFF`, `#FFFFFF` |
| stage (the layout canvas) | `#080808` | `#0A0A0A` |
| elevated (badges), field (the toolkit's muted fill) | `#222222`, `#222222` | `#F4F4F4`, `#F4F4F4` |
| border (floating layers' edge), border strong (focus) | `#343434`, `#3D3D3D` | `#E6E6E6`, `#CFCFCF` |
| edge (the window's own edge, drawn by the window manager) | `#1E1E1E` | `#D8D8D6` |
| control | `#7A7A7A` | `#8A8A8A` |
| text, text 2, text 3, off | `#EDEDED`, `#A3A3A3`, `#898989`, `#5A5A5A` | `#171717`, `#5C5C5C`, `#6D6D6D`, `#A8A8A8` |
| ok, warn, red | `#3DD68C`, `#F5A623`, `#FF6166` | `#1F8A4C`, `#A35200`, `#CB2A2F` |
| primary on primary | `#EDEDED` on `#141414` | `#171717` on `#FFFFFF` |
| attention on attention | `#F25C38` on `#1A0A04` | the same |

The boards' third text is `#757575` on dark and `#8C8C8C` on light; those reach 3.9:1 and
3.4:1 on the card, under the 4.5:1 the contrast test holds, so the palette keeps the nearest
greys that reach it. The attention colour is the one hue of the chrome: the dot of a device
that needs the user and the single action button of that state (Save counts, Start the
service), never anything else.

- **Built-in themes.** Dark, Black and Light are constants in `palette.rs`; Midnight, Ember,
  Contrast and Paper are theme files in `crates/aurion-ui/themes/`, bundled with
  `include_str!` and parsed as a user theme is. Black keeps the first Dark's near-black values.
- **The stage is dark in every theme**: the layout canvas is built with the stage palette
  (`palette::on_stage`, `palette::stage_palette`).
- **Choosing a theme.** Settings > Appearance > Theme is a select: System, then the built-ins,
  then user themes, each with four preview chips. System follows the Windows setting live.
- **User themes.** `.toml` files in a `themes` folder next to the executable, read at start:
  `name`, `base` (`dark` or `light`) and any palette field as `"#RRGGBB"`; unset fields come
  from the base. Whether the theme is light or dark (which way its fills tint, and whether its
  stage takes the Dark palette) follows its centre colour, not its base. The name keeps the
  shared name rules (`names.rs`); of the first 4096 entries the folder lists, the first 32
  `.toml` files by name are read, each a plain file of at most 16 KiB; a refused file is
  skipped and reported once with its cause. `themes/slate.toml` is the example, not bundled.
- **Contrast.** A test iterates the built-in themes: text and text 2 at least 4.5:1 on every
  fill, text 3, warn and red at least 4.5:1 on the centre, panel and elevated fills, and the
  control colour at least 3:1 on the centre, panel and field fills.
- **Swatches near the card.** A swatch whose colour has less than 1.6:1 against the card gets a
  1 px edge.

### 4.2 Type

IBM Plex Sans (Regular and Medium) and IBM Plex Mono (Regular), bundled with `OFL.txt`;
tabular digits everywhere, sentence case. A percentage is written with no space before the
sign, as the boards write it: "80%", in the window and in this document alike
(`params::percent_words`).

| Face | Family, weight, size/line | Colour | Use |
| --- | --- | --- | --- |
| Display | Sans 500, 20/28 | text | a page's title, "Aurion" on About |
| Strong | Sans 500, 15/22 | text | the brand, button labels, an effect's name, a profile's name |
| Ui | Sans 400, 15/22 | text | rows, labels, sentences, a page's line under its title |
| Small | Sans 400, 13/18 | text 2 | an effect's line, a unit's name, a setting's line |
| Heading | Sans 500, 13/18 | text 3 | the few group names left |
| Badge | Sans 500, 13/18 | text 2 | badges |
| Data | Mono 400, 13/18 | text | slider values, hex colours, the version |
| Key | Mono 400, 11/16 | text 3 | key hints (`Ctrl K`, shortcuts written with spaces), header labels |

### 4.3 Size, space, shape, motion

- **Heights.** Titlebar 48; rows (sidebar, menus, palette) and controls (buttons, fields,
  selects, segmented controls) 32; effect list rows 36; control rows 40; setting rows 56;
  colour bars 48; key caps 18.
- **Icons.** Lucide (ISC, `assets/icons/LICENSE`), the files as Lucide publishes them, served
  by `icons.rs` under their `IconName`, 16 px. At rest an icon is the palette's `icon` grey
  (`#6A6A6A` on Dark, 3.59:1 on the frame, 3.35:1 on the card, 3.12:1 on floating layers;
  `#858585` on Light), dimmer than the words beside it; hovered or selected it is the text
  colour; on a row Aurion cannot act on it is the off colour (`kit::ink::IconState`). They
  keep Lucide's own 2 unit stroke: GPUI rasterises an svg at twice its device size and draws
  it down (`SMOOTH_SVG_SCALE_FACTOR` in gpui-pre's `window.rs`), so the 1.5 stroke of the
  boards landed as 1 px lines on fractional pixels and smeared; at 2 units the line is 1.33 px
  at 100% and 2 whole device pixels at 150%. Glyphs too detailed for 16 px give way to
  simpler Lucide ones: `wind` for a fan hub, `cpu` for a motherboard, `monitor` for a graphics
  card, `waves-horizontal` for Effects; `lightbulb` for All lights, `layers` for Profiles,
  `settings`, `palette`, `sliders-horizontal` and `info` as drawn. Most files come from
  lucide-static 0.469.0; copy, pencil, save, trash, wind and waves-horizontal from the Lucide
  files gpui-kit-assets 0.11.0 bundles. The app's mark stays the tri-arc, `assets/mark.svg`.
- **Space.** A 4 px base: 4, 8, 12, 16, 24, 32, 48 (2 only inside a chip).
- **Radii.** 12 for the card and every floating layer, 8 for controls and rows, 4 for chips
  and segments; swatches, dots and slider thumbs are round.
- **Lines.** No borders on the card, fields or rows; a 1 px edge only on floating layers, a
  1 px strong-border outline for keyboard focus, and red round a refused entry.
- **Motion.** Timed transitions of our own (`fade.rs`): hover and selection fades, 140 ms; each
  popover fading in over 140 ms; the sidebar's fold, 160 ms. Each asks for frames only while
  it moves, and all end at once under the system's reduced motion (`fade::Transitions`).
- **LED animation.** Every live colour (the sidebar's dots, the colour bars, the Effects page's
  band, the layout canvas) is a slot of the live layer (`live.rs`), rendered by the engine at
  the frame's time; a still effect asks for no frames, and the frame cap (`live::ask_frame`,
  `pace::Pacer`) holds animation to 60 frames a second, 30 under reduced LED animation.

---

## 5. Screens

The window, the sidebar, the pages, the states and the floating layers are described in
Direction A at the top of this file. What follows is what that list leaves out.

- **Window material.** Settings > Appearance has Window material (Opaque, Blurred,
  Transparent, Mica; default Blurred) and Transparency (Subtle, Default, Strong). See-through,
  the frame is painted at 85, 75 or 65% (`material::frame`), so the blurred desktop shows
  through the sidebar and the titlebar; the card is solid. 65% is the floor: over a white
  desktop the frame's text keeps 5.3:1 there (11.1 and 7.7:1 at 85 and 75%). An icon at rest
  on the frame keeps 3:1 over that worst desktop by stepping from the icon grey toward the text
  colour only as far as it must (`material::glass_icon`: `#7E7E7E`, `#999999`, `#B7B7B7` on
  Dark; `#707070`, `#5F5F5F`, `#4B4B4B` on Light, whose worst desktop is black). The blur is
  Windows' own and draws only while Settings > Personalisation > Colours > Transparency
  effects is on; with it off, as on the machine this was built on, Windows fills behind the
  window with a solid colour and the frame looks opaque at any alpha. The component
  toolkit's root fills the window with the theme's background before any view draws; that
  background is transparent (`theme::ROOT_GROUND`), since an opaque one under the frame hid
  every material even with the setting on. Opaque paints
  the frame solid. Under Opaque the Transparency row says it has no effect. Leaving Mica does
  not clear the Mica backdrop until the app restarts: GPUI sets it through a DWM attribute it
  never resets.
- **Device menu.** Right-click a device in the sidebar: Open, Set LED counts (devices with
  strips), Copy USB id (devices with one), from `actions::of_device`, which the palette lists
  too.
- **Refusals.** A command the model or the service refused is said in red under the page's
  title until a command is taken or the page changes (`centre::head`).
- **Keyboard.** Every shortcut is in the action table of `actions.rs`: Ctrl+1 to Ctrl+4 go to
  All lights, Effects, Profiles and Layout; Ctrl+, opens the settings window; Ctrl+B folds the
  sidebar; Ctrl+K or Ctrl+Shift+P opens the command palette. Tab and Shift+Tab move the focus.
  In the sidebar's lights, Up and Down move the selection, Right and Left show and hide a
  device's units. A select opens with Enter, Space, Up or Down; the presets take the arrows;
  a slider takes the arrows, Home and End, and Shift with an arrow moves brightness by ten.
- **Kit page.** `--kit` shows every component in its states.

---

## 6. Components

Every control comes from the kit, `crates/aurion-ui/src/kit/`, one module per component, styled
only from the palette and the constants in 4.3. The review page shows every component in its
states: run with `--kit`.

| Component | Module | Sizes and look | Used in |
| --- | --- | --- | --- |
| Button | `button` | 32 form (24 compact in floating layers), no border; primary (text colour), attention (the attention colour), secondary (selected fill), ghost; optional 16 px leading icon; radius 8; Strong face | Save counts, Start the service, Look again, New profile, Apply |
| Icon button | `icon_button` | 24 x 24, radius 8, ghost, icon 16; cannot be built without its `Tip` | the kit page |
| Badge | `badge` | 18 tall, radius 4, 6 px sides, optional 6 px dot; neutral, warn, info, code (an id, mono); `for_status` maps a device status to one | a device's state on the layout canvas, the kit page |
| Select | `select` | 32 trigger on the control fill with no border, value, an optional trailing piece and chevron; a popover of 32 px rows with a check on the chosen one, scrolling past ten rows; keyboard and type-ahead | direction, Use on, theme, material, transparency |
| Menu | `menu` | the popover opened from an `Anchor`: under a press, or at the app button; rows with a 16 px leading icon and the key hint; groups split by 8 px | device menu, app menu, profiles menu |
| Tooltip | `tooltip` | panel fill, 1 px border, radius 8, Small face, optional key cap | every icon-only control, swatches, header labels, effect rows |
| Key cap | `kbd` | 18 tall, Key face, keys written with spaces, 1 px strong border, radius 4 | tooltips |
| Segmented control | `segmented` | 32 tall, control-fill tray with 4 px padding, chosen segment on the track fill, radius 4 segments, 13/18 labels | Run across, the kit page |
| Text and number input | `input` | 32 tall on the control fill, no border but a strong-border hairline while focused and red when refused; hex in Data, words and counts in Ui; the number input steps on Up, Down and the wheel | hex colour, LED counts, profile names |
| Search field on the frame | `input::frame_search` | 32 tall, radius 8, no border, the Lucide magnifier at the left (the icon grey at rest, the text colour when held); the frame fill at rest (white at 3% on dark, black at 2.7% on light, about half the control fill, which reads too bright on the see-through frame) and the control fill while focused or hovered, never a ring; the placeholder in the quiet text tone, raised only as far as 4.5:1 against the field over the worst desktop needs (`material::glass_placeholder`) | the titlebar's search, the settings window's search |
| Switch | `switch` | 28 x 16, the text colour when on | Reduce LED animation |
| Slider | `slider` | 4 px track on the track fill, filled in the text colour up to a 14 px thumb, 16 px while dragged | step and Brightness rows |
| Swatch, colour dot | `swatch` | 20 px round swatch, a text-colour ring with a 1 px gap when chosen; round 8 px dots | presets; live colours in the sidebar |
| Section header, section, key-value row | `section` | header 24 tall, Heading face, optional right action; key-value rows 24 | the kit page |
| Colour ring | `ring` | 144 px wheel of hues with the current colour in its middle; a press or a drag that began on it sets the hue | a unit's page |
| List row, menu row | `row` | 32 tall, radius 8, icon 16, 12 px to the name, trailing slot; the selected fill when chosen | sidebar, settings categories, menus |
| Popover | `popover` | radius 12, 1 px border, panel fill, 4 px padding; fades in over 140 ms each time it opens | select, menus, palette, profile popovers |
| Empty state | `empty` | one line and one quiet button, left-aligned | the layout canvas with no devices, a palette query nothing matches |
| State colours | `ink` | `lit` reports hover to a fade and returns its level; `label_ink` mixes the second text colour to the text colour; `icon_colour` gives an icon's colour for its `IconState` (rest, hover, selected, disabled) and `icon_ink_on` mixes rest to hover by the fade on its ground | every row, icon button and segment |

### 6.1 Effects and parameters

Effects are data in `aurion-core` (`EffectKind`, `EffectParams`, `ParamSpec`) and pure
functions in `aurion-engine`; every preview in the app (the sidebar's dots, the colour bars,
the Effects page's band, the layout canvas) is evaluated by the engine, never by maths of the
UI's own. Each effect lists its parameters as descriptors: its label in this effect (a comet's
size is its Tail) and its default, a `Param` that carries both which parameter it is and its
value, so a value can never be given to a parameter of another type. The parameter's range
(`ParamId::range`, each step type with its own `MIN` and `MAX`) decides the control:

| Parameter | Control |
| --- | --- |
| Colour | the presets and the hex field; on a unit's page, the colour ring beside them |
| Any other colour (Colour 2) | a row of presets beside its label (To, Gap, Second) |
| Any step parameter (Speed, Size, Density) | a slider over its own range (1 to 10 today) with the step at the right |
| Direction | a select: Forward and Reverse (the forward run mirrored LED by LED) along each device; across the whole layout also Down, Up, Diagonal down and Diagonal up (a direction across the layout runs along a device as `Direction::along_device` says) |

**Run across.** Each lighting runs along each device (each ring and strip from its own first
LED) or across the whole layout: then an LED sits at its device's place plus its offset in the
device's box, measured across the box around every ready device. Rainbow, Wave, Gradient,
Comet, Chase and Aurora change with it; Solid, Breathing, Colour cycle and Twinkle do not, and
show no control for it.

Switching effects keeps every value as it is: a lighting holds every parameter whatever its
effect, so a colour set before a rainbow (which takes none) is the colour again when the
device goes back to solid. An effect's own defaults (a chase's black gap, an aurora's green)
are what a lighting made for it starts with (`Lighting::of`). Adding an effect is one `EffectKind` variant with its descriptors and one engine
function; the pages need no change.

Every popover (select menus, context menus, the command palette, the profiles'
popovers) occludes the pointer, so a press on it never reaches a control under it; the colour
ring answers only a press its own hitbox receives. A select's menu takes its trigger's width.

### 6.2 Commands

Every change a view makes to the device model is one `aurion_proto::Command` sent through
`Lights::apply`, which runs `DeviceList::apply`: set the effect, a parameter, the brightness or
what the effect runs across on one device or every ready device (`Target`), set the whole
lighting at once (`SetLighting`, which profiles use), set a device's strip counts, move it in
the layout, place every device afresh (`ResetLayout`), or give every ready device one device's
lighting (`ApplyToAll`, which the window no longer offers). A command either changes everything it asks for or nothing; taken, it returns each
device it changed with what that device held before (`Change` and `Was`: its lighting, its
place or its strip lengths), so "modified", undo and tool results can be built on it. A
refused command changes nothing and names why (`CommandError`: unknown device, not drivable,
counts not set, no device ready for an all-devices command, a parameter the targeted effect
does not take, or the model's own refusal such as a count over a named header's limit; a value
of the wrong type cannot be written, since `SetParam` carries a `Param`); the UI says a refusal in plain words that name the device and header
(`model::refusal`), never an id, under the page's title until a command is taken. No view
changes a device any other way. Linked to the service, `Lights::apply` also sends each command
it took to the service (`service.rs`), which applies the same command to its own state; the
state the service sends back replaces the window's copy (section 13). The one other write is
Look again (`Lights::look_again`): with the samples it loads them afresh; linked, it links
again. An assistant will send the same commands.

---

## 7. Never do

A reviewer rejects the build if any of these appear.

1. Any gradient on chrome, any shadow or glow; translucency anywhere but the window's frame
   and the command palette's veil.
2. A colour, size, radius or space that is not in section 4; a hex value in a view file; the
   attention colour anywhere but a needs-you dot and that state's one button.
3. A control drawn by hand where the kit has one.
4. A coloured bar beside a row or navigation item; anything but the selected fill on a
   selected row; a border on the card, a field or a row.
5. A focus ring on a mouse click; a focus ring other than the 1 px strong border.
6. More than one badge on a row; a badge or message saying a device works.
7. A navigation entry or control that does nothing.
8. Helper text that repeats a label, or a sentence where a badge or a word does.
9. LEDs that are not real: a guessed count, a placeholder colour, a preview for a device Aurion
   cannot drive.
10. A timed transition that keeps asking for frames after it ends, or decorative motion.
11. Uppercase labels, emoji, exclamation marks, filler such as "Welcome".

---

## 8. Review shots

Direction A shots are in `target/ui-shots/a-*.png` of the worktree that built it (ignored by
git), taken of the window on the sample devices (`--samples`, a scratch `--config-dir`), at
100% display scale, Dark unless named: `a-all.png` (P2), `a-hub.png` (P1), `a-board.png`
(P4), `a-card.png` (unsupported card, the state P5's card takes with the samples),
`a-effects.png` (P6), `a-profiles.png` (P7, no profiles saved),
`a-empty.png` (`--no-devices`, P12's layout), `a-fold.png` (P14), `a-min.png` (P15,
1040 x 680), `a-light.png` (P16), and the 300% crops `a-zoom-sidebar.png` and
`a-zoom-caption.png`. Earlier rounds' shots described a window that no longer exists.

## 9. Not verified

- **150% display scale.** The icons' and caption buttons' crispness was checked on
  screenshots at 100% only; 150% is a Windows setting this session did not change. The
  argument for 150% is geometric (section 4.3).
- **Window corners and edge.** The boards draw a 14 px radius and a 1 px edge; the window's
  rounding and border are Windows 11's own (8 px), since gpui draws no window shape of its own.
- **Pages reached by a click.** The palette, the app menu, the device menu and the profile
  popovers were not captured after this round's restyle: driving the window with synthetic
  input on the owner's busy desktop could send keys to other programs, so only pages the
  preferences can open were captured. Their code paths are the kit's, which the captured pages
  use.
- **The service.** The window was run on the sample devices only; P3's own-colour port, P5's
  driven card, P12's failed link and P13's lost hub were not seen live (the samples have no
  such device), though their code paths and words are tested.
- **Live System theme switching**, **Linux**, and **animation cost** of this round were not
  measured.
- **IBM Plex file names and weights**, the bundled Sans Regular and Medium and Mono Regular,
  were checked when first bundled.

---

## 10. Preferences, profiles and the action table

- **Config folder.** `%APPDATA%\Aurion`, else `$XDG_CONFIG_HOME/aurion`, else
  `$HOME/.config/aurion` (`prefs::config_dir`, absolute paths only); `--config-dir <path>`
  replaces it, which every screenshot and test run uses.
- **Preferences.** `preferences.toml`: the theme by name, LED animation, whether the sidebar
  shows (`sidebar`), where the user is (`page`: `all`, `device:<id>`, `effects`,
  `effect:<word>`, `profiles`, `layout`; the navigation's highlight follows from it and is
  not kept; any other word is passed over and gives All lights; the docks' keys of earlier
  versions are ignored), the profile shown, and the window's bounds and whether it was
  maximised. The file is read capped at 64 KiB; every value is checked and held to its range
  (the window to 1040 x 680 up to 16384), a value that is not one keeps its
  default, unknown keys are ignored, and a file that is not UTF-8 TOML gives the defaults and
  one line on stderr. A page whose device is gone gives All lights, a theme no longer on offer is
  reported and Dark used, and a window whose titlebar has less than 64 x 16 px on any display
  opens centred. The file is written whole through a file beside it and a rename, 500 ms after
  the last change (so a run of changes writes once), from a task, never while painting; a
  write due when the window closes is made then.
- **Profiles.** A profile is a name and, per device, its place and its lighting (effect, every
  parameter, brightness, what it runs across). It lives as `profiles/profile-N.toml`, the name
  inside the file, so a name never becomes a file name. Files are read capped (64 KiB each, 64
  files, 64 devices each); each value goes through its type's own check (`Speed::new`,
  `Brightness::new`, `colour::from_hex`, the words of `EffectKind`, `Direction` and
  `RunAcross`), and a file with any value that is not one, a duplicate device or a taken name
  is refused whole and reported once. Applying one sends a `SetLighting` and a
  `SetLayoutPosition` per device that is here (a device that needs its counts is only moved); a
  device it names that is gone is kept in the file and reported. The Profiles page lists them
  (Direction A); the profiles' menu (Save as new profile; Save, Rename, Duplicate; Delete)
  opens from the palette's "Profile actions" under the app button, on the profile shown, and
  from each row's actions button on that row's profile; its naming and delete popovers open
  where the menu or New profile did; a failed change is said under the page's title.
- **The action table.** `actions.rs` holds every action: go to a page, fold the sidebar, open the
  palette or the settings window, About, reduce LED animation, the profile menu, select All
  lights or a device, set an effect, choose a theme, show a profile, quit. The actions with
  shortcuts are those whose `Action::keys` name any (`Action::bound`), matched by
  `Action::of_keystroke`; the app menu reads its icons, words and key hints from it; the
  command palette lists it. The palette (`finder.rs`) opens 120 px under the window's top,
  560 px wide over a veil: a query, then the actions it matches (letters in order, word starts
  and runs scoring more; at most 64 query characters and 50 rows), each with its icon and key
  hint. Up, Down, Enter and Escape drive it.

## 11. How to add

- **A device kind.** Add the `DeviceKind` variant in `crates/aurion-proto/src/lib.rs` and its row
  in `kind_facts` in `crates/aurion-ui/src/model.rs` (name, short word, icon); the sidebar,
  the pages, the palette and refusals read it from there.
- **A topology.** Add the `Topology` variant in `crates/aurion-core/src/device.rs` with its LED
  count and places, and its `Lane` variant in `crates/aurion-core/src/layout.rs` (a lane holds
  its zone's counts, so a lane never pairs with a zone of another shape, and `Lane::leds` gives
  every LED's offset), then its painter in `pages/layout.rs`; the compiler lists every match
  that must take it. The Layout page draws every LED at `Lane::leds`, fans' bodies at
  `Lane::fan_centre`.
- **An effect.** Add the `EffectKind` variant with its descriptors in
  `crates/aurion-core/src/effect.rs`, and in `crates/aurion-engine/src/effects.rs` its `Now`
  arm (what every LED shares at a time, worked out once a frame) and its function of a spot;
  say in `EffectKind::animates` and `spatial` what it does, which a test checks against the
  function. The pages, the palette and profile files need no change.
- **A parameter.** Add the `ParamId` and `Param` variants (and for a step, its `steps!` type
  with its range) and its field in `EffectParams` in `crates/aurion-core/src/effect.rs`; the
  compiler lists every match. The lights page gives a step parameter a slider and a colour one
  a presets row from its range alone (`lighting::step_params`, `lighting::colour_params`); a
  profile file needs its key in `crates/aurion-ui/src/profiles.rs`.
- **A page.** Add the `Nav` variant in `crates/aurion-ui/src/nav.rs` (name, icon), its
  shortcut in `Action::keys` in `actions.rs`, a `Doc` variant in `workspace.rs` with its
  entry's page in `workspace::page_of` and its page function, matched in `centre::card`; its
  word in `prefs::doc_word` (`prefs::doc_of` reads the words of every entry's page; a page
  whose word is missing is never restored); its entry in `Doc::nav`; its row in `left.rs` if
  the sidebar shows it. The palette lists every entry by itself.
- **A theme field.** Add the field to the `palette!` list in `crates/aurion-ui/src/palette.rs`
  and its value in `DARK` and `LIGHT`; theme files can set it at once.
- **A command.** Add the `Command` variant in `crates/aurion-proto/src/command.rs` and its arm
  in `DeviceList::apply`, returning the `Change` records; give it an `Action` in `actions.rs`
  when the user can ask for it directly.
- **A device action.** Add the `Action` variant in `actions.rs` (icon, words, what it runs) and
  its row in `actions::of_device`; the device menu and the palette both show it.

## 12. Open decisions for the owner

- **The UI and the engine.** CLAUDE.md's crate graph says aurion-ui talks to the service only
  over IPC, and puts aurion-engine under the service. The UI depends on aurion-engine directly
  for its previews: the device renderer now lives once in `aurion_engine::render`, shared with
  the service's engine thread, and the window renders the service's state on GPUI's frame
  clock (`live.rs`), since an effect is a pure function of time and state. So aurion-engine
  depends on aurion-proto (the device list it renders), and aurion-ui on aurion-hal for the
  pipe, starting the service and the pacing clock, nothing that touches a device; the gate's
  `ui hal` step (`scripts/check/ui_hal.py`) fails when the app names any other part of it.
  Since direction A the app also names `aurion_hal::frame`, two window manager attributes
  (round corners, the edge colour) on its own windows; that too is an exception to the graph
  as written, for your call. The device itself shows
  less than the preview: one colour per port, header or card (section 13). These edges are
  outside the graph as written; this needs your call, and the rules were not edited.

## 13. The service link

The window starts linked to the lighting service (`docs/design/service.md`); `--samples` shows
the sample devices with no service, for work on the window and the review shots, and
`--no-devices` the empty state. The link threads are in `link.rs`, the window's end in
`service.rs`.

- **Reaching it.** A link thread opens this user's pipe; when no service runs it starts
  `aurion-service` from beside `aurion` (no window), then tries again for up to 10 s. A second
  connection watches the state and ends with its window. The control connection says hello
  after 20 s with nothing to send, so the service, which lets a client quiet for a minute go,
  keeps it. The card with no devices says what is true: "Connecting to the lighting service",
  "The lighting service isn't reachable" with what it said and Start the service, or, linked,
  "No supported device is connected". Settings > About says where the devices come from (Samples, or the lighting
  service and whether it is connecting, reachable or not).
- **Look again.** Linked, it asks the service to rescan: new devices are listed and devices
  that are not driven (lost, not opened, not answering) are tried again. With the link failed,
  it links again; with the samples, it loads them afresh.
- **Changes.** A command is applied to the window's copy at once, so the controls answer without
  a round trip, and sent to the service. A state from the service is shown only once every
  command is answered, and never when it is older than the last command or rescan the service
  took, so a slider never jumps back. A command the service refuses shows its refusal under
  the page's title, and the service's next state is what the window shows. When the link fails, the
  window drops the service's devices, whose state it no longer knows, and sends nothing more.
- **What the window says of a device.** The devices are the service's, as it found them: the
  hub's four ports, the board's three headers (`D_LED1` to `D_LED3`, only once its controller
  is known to be the owner's) and the card, each one zone of one light. The line under a
  device's title says how much the device itself shows ("4 ports, one colour each", "3
  headers, one colour each", "One colour for the whole card", `model::units_line`), and what
  the service says of it besides: for the card, that its white balance is provisional and reds
  and greens show dim. A device the service has a driver for but does not drive now carries
  the unplugged mark in the sidebar and its page says why, with the cause ("The Gigabyte
  motherboard is not driven: it stopped answering while Aurion drove it (...)"), with Look
  again; it keeps its lighting for when it is driven again.
- **Profiles.** A profile saves each device's kind with its lighting, and shows a lighting only
  on a device of the same kind; a file from before kinds were saved only moves devices.
- **Not verified.** The link has not run against the real service on the owner's machine; the
  GPUI side of it (the task that hands events to the window) has no automated test.
