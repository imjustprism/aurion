# Aurion UI: design direction and build spec

Updated 2026-11-29 several times at the owner's request. In order: sidebar navigation in place of
the table and inspector; an own palette ("Aurum"); a Zed-style docked workspace (left dock, centre
tabs, right Lighting dock, status bar); no glow at all, flat LEDs and outline fans; themes as
data, with a Vercel-like Dark default, a Light theme and user TOML themes; a left dock that folds
to an icon rail, with timed hover fades of our own; no marker bars or nav fills, thinner and
crisper icons; and a component kit with a denser layout. Sections 1 to 3 are kept as written and
describe the first direction; sections 4 to 8 describe the build as it is now and govern.

**K6, 2026-11-30 (round six, governs over every round below where they differ).** The
owner approved the K6 renders (hub, port, All lights, minimum window, empty state EM6,
About AB5) and asked for them built as drawn:

- **Shell.** The 40 px titlebar sits on the window's frame (`window`); under it one
  container with a 1 px `border` edge, radius 4, inset 4 px from the frame on its sides and
  bottom, holds the sidebar, the stage and the inspector, split by hairlines. Popovers are
  not clipped by it.
- **Window material.** Settings > Appearance has Window material (Opaque, Blurred,
  Transparent, Mica; default Blurred) and Transparency (Subtle, Default, Strong). See-through,
  the frame is painted at 90, 85 or 81 % and the container over it so the two together are
  96.5, 94.5 or 92.5 % solid (`material::alphas`); the stage at 96 %. Opaque paints all three
  solid. Both are kept in the preferences (`material`, `transparency`); an unknown word keeps
  the default. The blur is the system's (`WindowBackgroundAppearance`); nothing inside the
  app blurs, glows or fades in a gradient.
- **Titlebar.** The mark and "Aurion" (the app menu's button), the drag area, then the page
  icons (Devices, Effects, Layout) and the inspector toggle, 28 px buttons with 16 px icons,
  2 px apart and 10 px between groups, then the window buttons. One state language: the
  shown page or open panel is the same glyph in `text` with no box, the others `text_3`, a
  faint hover tone under the pointer.
- **Sidebar.** The device tree, 30 px rows: chevron and name, zones indented by name only.
  No type icons and no dot on a healthy device; a device that needs setup shows the warn
  triangle and "Setup" in `warn`; one Aurion cannot drive has its name in `text_3`. The
  profile chooser fills the sidebar's foot; its menu and popovers are drawn by the window's
  root, so they open with the sidebar folded too. The tree has no All lights row; All lights
  is a click on the stage's ground, the command palette's "Select All lights", and where
  Look again returns.
- **Frames.** Each window runs its own chain of display ticks (`live::Chains`), so closing
  or minimising the settings window never stalls the main window's animation.
- **Stage.** No page title. Fans are drawn as hardware (`hardware.rs`): a rounded square
  frame with four screws, seven blades in two greys round a hub, and two LED bands at the
  layout's radii, the outer and the hub's. LED `k` of `n` fills the `1 / n` turn centred
  `k / n` clockwise from 12 o'clock, as the layout and the engine place it, with a flat
  darker step on the band's inner edge at 37.5 % of its colour (`rings.rs`). Each LED is one
  sprite: a picture of LED 0's segment, rasterised once per size, turned into place, so the
  sample hub's 12 fans are 240 primitives a frame and the frame allocates nothing
  (`cargo bench -p aurion-ui --bench rings`: 2.2 us of work a frame, against 9,636 dots and
  177 us before, on 2026-11-30). The bodies are painted by the workspace, their blades as two
  pictures built once; a still effect asks for no frames. An undriven graphics card is drawn
  as a dim card with three fans; an undriven hub or board only as its outline. A hub shows its
  ports as named rows (K6); a picked port shows its fans alone (K6p); All lights shows
  every device bare (K6a), sized by `pages::fit` from 40 to 240 px a fan, scrolling below
  the minimum window's All lights stage. A board waiting for its counts shows its headers
  and "LED counts not set" with Set LED counts; a device with no driver is a dim card.
- **Inspector.** A Lighting | Details switch; "All lights" above it only while nothing is
  picked. The effect select has no label. Rows: a 84 px label in `text_2`, the control,
  values right-aligned in tabular figures with a space before the unit ("80 %"). No
  headings and no boxes; parts are 14 px apart.
- **Empty and About.** With no device the stage shows the dither picture
  (`assets/art/empty-panel.png`, 428 px, laid out at its own size so it and the stage's
  padding fit the minimum window with both panels open; past 100 % display scale the window
  scales it with everything else), "No supported device is connected"
  and Look again (EM6). Settings > About is its own page: the banner
  (`assets/art/hero-banner.png`, cropped to 214 px and centred on its ring), the mark on a
  48 px tile, in the stage palette's text so it shows in every theme, beside "Aurion" in
  the Display face, then the facts as key and value (AB5).
- **Window material.** Under Opaque the Transparency row says it has no effect instead of
  offering a control that does nothing. Leaving Mica for another material does not clear
  the Mica backdrop until the app restarts: GPUI sets Mica through a DWM attribute it never
  resets, and the app makes no OS call of its own.
- **What moved.** The palette, sidebar toggle, Settings, About, theme switch, reduced
  animation and profile actions live in the app menu, the command palette and their
  shortcuts (Ctrl+Shift+P, Ctrl+B, Ctrl+,); the sidebar's footer strip and nav rows are
  gone, and the "Sample devices" label left the titlebar for Settings > About (Devices:
  Samples). Nothing was dropped.

**Shell, 2026-11-30 (round five and its follow-up, governs over round four where they
differ).** The owner asked for a calmer shell with more icons top and bottom, then for Zed's
density (slim icon rows, an app menu, a settings window of its own), and then for every
control to sit where its scope is. Aurion takes the structure, not their assets or words:

- **One surface, a rounded window.** The titlebar, sidebar, page and inspector are one
  continuous surface on the window's tone (`panel`); areas are told apart by space, not by
  an inner sheet, edge or tone of their own (an inner rounded sheet was tried and removed:
  the owner meant the whole app to be one rounded shape). The rounding is the window's own:
  Windows 11 rounds all four corners of the window natively, with gpui's custom titlebar
  (the window keeps its caption and sizing frame styles), checked on the real desktop
  (`m8-corner.png`); no code or OS call was needed. The lights and the Layout canvas fill the
  page body edge to edge on the stage colour (`centre::body_in` gives its size).
- **Where a control lives: its scope.** Window-level things sit in the titlebar: the app
  menu's button at the left; at the right, before the window buttons, the page shortcuts
  (Devices, Effects, Layout), the panel toggles, the command palette (`titlebar::top`).
  App-level preferences sit in the sidebar's footer: Settings and About, the theme switch
  and reduced LED animation, the profile menu (`left::footer_actions`). What acts on the
  page shown sits in its header (today only the frame rate with `--fps`); what acts on the
  selection sits in the inspector (its Lighting and Details tabs). No action is in two
  strips; the app menu and the command palette may list anything.
- **Inside a strip** (`kit::icon_button::strip`): navigation, then toggles, then tools;
  24 px buttons with 16 px icons, 2 px apart in a group and 12 px between groups; the same
  6 px from the window's edge at both ends of the titlebar and 12 px in from the sidebar's
  edges in the footer, which wraps into the icon column on the rail. A button shows in the
  selected tone while its page is shown, its panel, popover or window is open, or its
  setting is on (`Action::state`); no marker bar. Every button, row and tooltip reads its
  icon, words and shortcut from the action table (`actions.rs`).
- **Menus and option rows.** One 28 px row height; icon and label at the left, the shortcut
  as small muted text at the right (`kit::kbd::shortcut`, in menus and the command palette;
  tooltips keep the key cap); related items grouped and split by one hairline; destructive
  or exit items last (Delete in the profile menu, Quit in the app menu). The app menu: About
  and Open settings (Ctrl+,); the theme switch and reduced animation; the command palette
  and the profile menu; the panel toggles; Quit Aurion, which writes what is due first.
- **Settings window** (`settings.rs`), replacing the Settings page and its navigation entry:
  its own window (760 x 560, at least 600 x 420) with the same titlebar treatment, a search
  field and the categories (Appearance, General, About) at the left and, at the right, each
  setting as a row: title, a muted line on what it does, its control or value at the right,
  a soft hairline under it. The rows are one table (`settings::Setting`); a blank search shows
  the chosen category, a query shows every row whose title or line holds it, ignoring case,
  its first 64 characters looked at (`settings::shown`). The controls run the same commands as
  before, so the preferences keep one writer; the preferences row shows the file and whether
  the last write took. Ctrl+, , the footer, About and the app menu open it or bring it to the
  front; there is never a second one, and closing the main window closes it.
- **Pages.** Devices, Effects and Layout (Ctrl+1 to Ctrl+3); every page has the inspector.
  A preferences file naming the old `settings` page opens All lights.
- **The mark** beside "Aurion" is one file, `crates/aurion-ui/assets/mark.svg`, drawn in the
  text colour (`icons::MARK`); replacing it is one file change. The executable embeds the app
  icon (`build.rs`).

**Restyle, 2026-11-30 (round four, governs).** The owner found the docked build too like the
Zed editor and asked for something "more modern and minimal but clean", then "more greyish,
like a brighter colour palette". The workspace is now a calm product app, not an editor:

- **No tabs, no status bar.** The centre shows one page at a time (`workspace::Doc`); the left
  navigation (Devices, Effects, Layout, Settings, Ctrl+1 to Ctrl+4) and selecting a device or
  zone in the list choose it. There is no back, forward or close, and no tab history. The
  status bar's jobs moved: the LED count to the page header, the version to Settings > About
  only, the frame rate to the page header and only with `--fps`, the sample marker to a quiet
  "Sample devices" label in the titlebar shown while there are devices, the two panel toggles
  to the titlebar (Ctrl+B, Ctrl+Alt+B), and a refused change to the header's facts line, in
  red, until a change is taken.
- **One calm header per page** (64 px): the page or device name in the Page face (Sans 600,
  18/24), under it the facts line in text 3 (`centre::crumb`), the details and pause buttons at
  the right; no line under it.
- **Panels, not docks.** The window is one tone (`panel`); the titlebar, sidebar and inspector
  sit on it with no border lines. The page's body is a card inset 16 px (`theme::GUTTER`) on
  its sides and bottom, radius 12 (`theme::RADIUS_CARD`): on the stage colour for the lights,
  the `center` colour for every other page, in every theme. Sections are separated by space
  and small muted labels; the inspector, sidebar and Settings have no dividers. The resize
  handles stay, unseen until the pointer is over them.
- **A plain device list.** All lights, then each device: chevron, its quiet live or status dot,
  its name, and at the right its LED count while it can light; zones open as indented plain
  rows with their header id and count. No indent guides, no boxed badges.
- **Type and shape.** Mono only for hex and ids (USB id, header names such as `D_LED1`); every
  other number uses the sans faces' tabular figures. One radius scale: 6 small (badges, key
  caps, swatches, segments), 8 controls, 12 cards, menus and popovers. Rows and fields are 28.
- **A brighter grey Dark.** Neutral greys, no tint; the built-in Black theme keeps the first
  Dark's near-black values exactly (Midnight is the blue-tinted theme, not that look).


Status: direction chosen by the owner on 2026-11-29. This document replaces the first brief
("Aurion Ink", violet-to-teal aurora, hero banner, card grid). Treat everything built from that
brief as disposable. The reference the owner picked is the look of the opencode.ai console page:
neutral near-black, hairline rules, a mono face doing the branding, square corners, flat dense
rows, almost no colour. Aurion takes that language, not that page: no logo, wordmark, layout or
copy of theirs is reused.

How to read this: section 3 is the direction to keep in your head, sections 4 to 6 are the spec,
section 7 is the list a reviewer checks the build against, section 8 is the order to build in.
Where a GPUI or gpui-component capability was not verified, it says so, and section 9 collects
those points.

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

A theme is a `Palette`: a base (dark or light), a stage frame (edge to edge or inset) and twenty
colours by role. The active palette is app state; every view reads it through `pal(cx)` and
nothing else.

| Role | Dark (default, K6) | Light |
| --- | --- | --- |
| window (the frame) | `#0A0A0A` | `#F0F0F0` |
| centre (cards, popovers), stage | `#171717`, `#080808` | `#FFFFFF`, `#0A0A0A` |
| panel (the container), field | `#111111`, `#171717` | `#FAFAFA`, `#FFFFFF` |
| elevated (hover), selected | `#1C1C1C`, `#242424` | `#F2F2F2`, `#EBEBEB` |
| border, border soft, border strong | `#252525`, `#1E1E1E`, `#383838` | `#EAEAEA`, `#EAEAEA`, `#D4D4D4` |
| control | `#7A7A7A` | `#8F8F8F` |
| text, text 2, text 3, off | `#EDEDED`, `#A8A8A8`, `#8F8F8F`, `#5A5A5A` | `#171717`, `#4D4D4D`, `#6B6B6B`, `#A8A8A8` |
| ok, warn, red | `#3DD68C`, `#F5A623`, `#FF6166` | `#1F8A4C`, `#A35200`, `#CB2A2F` |
| primary on primary | `#EDEDED` on `#0A0A0A` | `#171717` on `#FFFFFF` |

A theme file without `window` frames in its `panel` colour. The fan's own greys (frame,
edge, blades, hub) are stage constants in `theme.rs`, not theme fields. The palette test
checks the
pairs of the contrast rule below for every built-in theme and passes. The built-in Black
theme (`palette::BLACK`, listed after Dark, its name taken like every built-in's) keeps the
first Dark's near-black values exactly, so that look stays one choice away; Midnight is the
blue-tinted theme.

- **The stage is dark in every theme**, the page body on the stage colour. Everything drawn on the stage or the Layout canvas (placeholders,
  messages, the count form, device blocks, badges) is built with the stage palette
  (`palette::on_stage`, `palette::stage_palette`): a dark theme's own, and on a light theme
  "Dark" on the theme's stage colour, so no light card glares on the dark ground. The stage's own colours (`LED_OFF #1A1A1A`, `STAGE_LINE #3A3A3A`) and the
  Windows close-button red (`#C42B1C`) are constants, not theme fields.
- **The accent is the selected lights' colour**, darkened toward black (Light) or lightened
  toward white (Dark) in 32 steps until it reaches 3:1 on the centre fill (`palette::readable`).
  Several colours give the text colour; no lit colour gives the palette's accent.
- **Built-in themes.** Dark, Black and Light are constants in `palette.rs`; Midnight (blue-black),
  Ember (warm dark), Contrast (high-contrast dark) and Paper (soft light) are theme files in
  `crates/aurion-ui/themes/`, bundled with `include_str!` and parsed as a user theme is.
- **Choosing a theme.** Settings > Appearance > Theme is a select: System, then the built-ins,
  then user themes, each row with four preview chips (centre, panel, text, second text; System's
  are those of the theme the system setting gives now). System follows the Windows setting live.
  The choice applies at once and is kept by name in the preferences (section 10); the choice is
  a `ThemeId` while the app runs.
- **User themes.** `.toml` files (the extension in any case) in a `themes` folder next to the
  executable, read at start: `name`, `base` (`dark` or `light`) and any palette field as
  `"#RRGGBB"`; unset fields come from the base. Whether the theme is light or dark (which way
  its accent is kept readable, and whether its stage is inset) follows its centre colour, not
  its base. The name keeps the shared name rules (`names.rs`): trimmed, 1 to 32 characters,
  plain ASCII letters, digits, spaces and punctuation only, so no lookalike or invisible
  character passes for another name; "System" and every built-in name are taken. Of the first 4096 entries the folder lists,
  the first 32 `.toml` files by name are read, in name order (never the first the file system
  happens to list),
  each a plain file of at most 16 KiB; more files are reported once. A refused file is skipped
  and reported once on stderr with its cause (not a plain file, too large, not UTF-8, not TOML,
  unknown field, bad colour, duplicate name, bad name), as is a folder that cannot be listed;
  quoted file text and paths are escaped. `crates/aurion-ui/themes/slate.toml` is the
  example, on purpose not bundled, so the list shows only what a user installed: to install a
  theme, copy its file into a `themes` folder beside `aurion.exe` (for a release build,
  `target/release/themes/`) and start the app; it is listed after the built-ins and can be
  chosen by name in the preferences (checked on 2026-11-30 with Slate).
- **Contrast.** A test iterates the built-in themes, the bundled files included: text and
  text 2 at least 4.5:1 on every fill, text 3, warn and red at least 4.5:1 on the centre, panel
  and elevated fills, and the control colour and accent at least 3:1 on the centre, panel and
  field fills.
- **Swatches near the panel.** A swatch whose colour has less than 1.6:1 against the panel
  (white on Light or Paper, black on a dark theme) gets a 1 px strong-border edge.

### 4.2 Type

IBM Plex Sans and IBM Plex Mono (Regular and Medium only), bundled with `OFL.txt`; tabular
digits everywhere. The main window uses two sizes, 13 and 12, and two weights, 400 and 500,
in sentence case; the one size past them is Display, on the settings window's About only.

| Face | Family, weight, size/line | Colour | Use |
| --- | --- | --- | --- |
| Display | Sans 500, 20/26 | text | "Aurion" on Settings > About |
| Strong | Sans 500, 13/18 | text | the brand, "All lights", button labels |
| Ui | Sans 400, 13/18 | text | rows, settings, typed words and counts |
| Small | Sans 400, 12/16 | text 2 | the header's facts, details, counts, fps |
| Heading | Sans 500, 12/16 | text 3 | the few group names left, sentence case |
| Badge | Sans 500, 12/16 | per badge | badges, key caps |
| Data | Mono 400, 12/16 | text 2 | slider values, hex colours and ids |

### 4.3 Size, space, shape, motion

- **Heights.** Titlebar 32, page header 64, the inspector's header 64 (its control on the title's line); rows (list, menu,
  option) 28; key-value rows and section headers 24; compact buttons and icon buttons 24; form
  buttons 28; inputs, select triggers and segmented controls 28; badges and key caps 18.
- **Icons.** One style, "B1", chosen by the owner: a thin rounded line, 1.2 unit stroke, round
  caps and joins, on a 16 unit grid, `currentColor`, straight lines on pixel centres and few
  inner details. Every icon the app shows is an original drawing for Aurion in
  `crates/aurion-ui/assets/icons`: the sixteen B1 glyphs by the designer agent (settings is
  drawn as sliders, devices as a chip, profile as stacked layers) and the rest drawn after
  them. `icons.rs` serves each under the name of the icon it stands for, so `IconName` stays
  the one table; the component bundle (Lucide, ISC, its stroke served at 1.5) is only reached
  by icons the toolkit draws by itself. One size: 16 px everywhere.
- **Space.** 2, 4, 6, 8, 12, 16, 24. At least 6 px between two controls; 12 px section
  padding; the 16 px gutter in the page header; 8 px panel insets.
- **Radii.** One scale: 6 for badges, key caps, swatches and segments; 8 for buttons, icon
  buttons, inputs, selects, segmented trays, rows and tooltips; 12 for cards, menus, popovers
  and stage blocks.
- **Lines.** Every border, divider and focus outline is 1 px. Focus is shown only for keyboard
  focus, as a 1 px strong-border outline.
- **Motion.** Timed transitions of our own (`fade.rs`): the hover, focus and selection colour
  fade, 140 ms ease-out (cubic) in linear light; every popover (select menus, context menus,
  the command palette, the profile chooser's popovers) fading in over the same 140 ms each
  time it opens (`Fades::opening`); and both docks' open and close, 160 ms ease-out: the left
  dock between its rail and its width, its list and its rail buttons cross-fading through
  the middle, and the right dock clipped from nothing to its width with its controls whole,
  the centre following both. Each asks for frames only while it moves. When Windows asks for
  reduced motion (Accessibility > Visual effects > Animation effects off, read once at start
  before the components' own motion is turned off) every one of them ends at once
  (`fade::Transitions`). Component motion (popover and tooltip slides) is off app-wide.
- **LED animation.** The workspace is a cached view, rebuilt only when its state changes. Every
  LED drawing, live colour dot and effect preview is a slot of the live layer (`live.rs`): the
  workspace lays the slot out, naming the device it reads, and the layer, drawn over it,
  renders the effects of only the devices the slots read at the frame's time and paints each
  slot that can be seen. Rendering keeps each device's LED spots (`render::Renderer`) until its
  place, zones or run change, and works out what a lighting shares at a time once a frame
  (`aurion_engine::Frame`), so a frame allocates nothing; `cargo bench -p aurion-engine`
  times it (a 1024-LED strip: 15.5 ns per LED on average over the effects with the spot and
  time worked out per LED, 8.5 ns with both kept, on 2026-11-30). An animation frame rebuilds only the layer, and
  the layer asks for frames only while a slot in view moves: a still effect, a device scrolled
  out of view or a page with nothing moving asks for none. A block drawn over a slot (a device
  dragged onto another on the Layout page) leaves that slot painted still under it. The frame
  rate in the page header (with `--fps`) is painted by the layer too, from the gap between frames averaged
  (a tenth of each new gap), its text rebuilt only when the number changes.
- **Frame cap.** GPUI offers a frame at every display tick and caps no window in use, so
  every animation (the live layer, the fades, the dock) asks through one helper
  (`live::ask_frame`): at each tick it asks `pace::Pacer::due` whether a frame is due, 1/60 s
  after the last on a fixed schedule with half a tick of slack, and only then notifies the
  views that asked; a skipped tick costs a callback and no draw. A 60 Hz display draws every
  tick, a 240 Hz one every fourth, a 144 Hz one every second or third tick (60 on average);
  reduced LED animation keeps 1/30 s.

---

## 5. Screens

### 5.1 Window

A 32 px titlebar (the app menu's button, the mark in the accent, "Aurion", the profile
chooser of section 10, the quiet "Sample devices" label while there are devices, the drag
area, the palette and the two panel toggles, the window buttons), then the sidebar on the
window's tone and, on the same surface, the centre and the right "Lighting" inspector.
Panels resize by dragging their inner edge (left 200 to 420, right 260 to 460), the handle
seen only under the pointer.

### 5.2 Left dock

- **Open (248 px).** Devices, Effects and Layout, a gap, the shown list, and the footer's icon
  strip (Settings, the theme switch) at the bottom. No list carries a label of its own (the navigation names it). The Devices
  list: All lights, each device (chevron, its live
  or status colour as a quiet dot, name, its LED count at the right while it can light) and,
  when open, its zones as indented plain rows (name, header id, count, `—` while unset).
- **Closed (48 px rail).** The same icons in the same places, 32 x 32 hit areas, names in
  tooltips with their shortcuts; under them one button per device with its live colour as a
  dot at the corner.
- **Toggling.** The titlebar's toggle and Ctrl+B; the width fades over 160 ms, the labels with
  it, and the list and the rail buttons cross-fade through the middle (`left::body_at`).
  Dragging the edge stays instant.
- **States.** Icons and labels are dim by default (text 3, text 2) and fade to the text colour
  while hovered, focused or selected; nothing else changes on navigation rows. A selected tree
  row also keeps a faint elevated fill.
- **Device menu.** Right-click a device row: Open, Set LED counts (devices with strips), Copy USB
  id (devices with one). The rows are the device's own actions from the action table
  (`actions::of_device`), which the palette lists too ("Set LED counts: Gigabyte
  motherboard"), so the two never differ.

### 5.3 Centre

One page at a time, under its header: the title, then what the title does not say
(`centre::crumb`): on All lights the devices, the LEDs that can light (`model::lit_leds`: only
ready devices count) and how many devices wait for their counts; a device's model, zones and
LEDs or the zone picked; on Effects whom a click sets, from the Lighting dock's real target and
each device's readiness (`centre::effects_line`); an effect's options. Since round five the
header holds no buttons (see the top of this file). Whether the preferences are kept is
said in the settings window's preferences row: the file, the account's folders shown as
`%APPDATA%` or `%USERPROFILE%` (`prefs::shown_path`), and under it "Saved", "Not written
yet" (also while a change waits to be written) or "Not saved:" and the cause; with no
config folder one line says so. A failed write is tried again on the next change and when
the app closes, which also writes any change no render has queued yet. Each write goes
to a file of its own beside the target, and a write overtaken by a newer one is dropped
(`files::write_newest`).
Bodies, on the window's one surface since round five:

- **Stage** (All lights or one device): the selected lights drawn flat. A device that lights is
  drawn from its zones, whatever its kind: a column per zone of fans with its real number of
  fans, side by side, and under them a labelled row per strip (its dots) and per single light
  (a bar). A device that does not light is a dashed placeholder with its name and the badge
  saying why: one that needs setup takes the pointer cursor, fills under the pointer and opens
  its count form when pressed; one Aurion cannot drive is inert (`pages::stage::reach`). On All lights the devices with fans sit side by side and the others go beside,
  under in a row, or under in a column; the fan size is the largest whole pixel from 48 to 120
  at which every block, sized as drawn, fits. When nothing fits even at 48 (wide docks on a
  small window), the arrangement says so and the stage scrolls with its scrollbar always
  shown, so nothing is clipped unseen; content smaller than the stage stays centred. A device
  that needs LED
  counts shows the count form (one number input per header, with its printed label as a count
  badge, empty with the header's range as its placeholder until a count is entered, so saving
  never records a count nobody typed; Up, Down and the wheel step within the header's range).
  A refusal is said under the form, one line per cause.
- **Effects** (Ctrl+2): a gallery, every effect as one row at least 48 px
  tall: a live 16-LED strip, its name over one line on what it looks like (wrapping, never cut,
  on a narrow window), and a check on the effect the selected lights run, whose row is filled
  (`lists::running`: none while they differ). A row brightens and fills under the pointer;
  clicking it sets its effect on the selection through the same command as the Lighting dock.
  The left dock's effects list opens an effect's page instead; its rows carry no icon and the
  same check. Only a ready device's effect is marked (`lighting::shown_of`).
- **Effect**: a live preview on a fan and a strip, a badge saying how many devices use it, one
  line on what it looks like, and Apply to all devices; the name is the header's.
- **Layout**: the canvas is the page body itself, one dark surface on the stage palette in
  every theme, with the line and Reset layout in a quiet footer on it; the canvas fills the
  card less its 12 px padding and that footer; the
  layout space (560 x 400 units, grown on a side only to hold a device box larger than that,
  such as a zone of sixteen fans; `DeviceList::space`) is scaled to the largest that fits it with 16 px round it and
  room for a name under it, keeping its shape, centred, never under half size, and its dot grid
  marks the space. Each device, scaled with it, is drawn live at its place from `aurion_core::layout` (fans as columns, strips and single
  lights as rows under them), with its name and, when it does not light, its status badge,
  in a block as wide as its drawing (a name and badge wider than that wrap, so a block near
  the space's right edge is never cut off); a
  device that does not light (one Aurion cannot drive, or one that needs its LED counts) is
  drawn in outline, still, as the stage draws it unlit, and its LEDs are not rendered.
  Dragging moves the device in whole units; the model keeps the whole box inside the space on
  every move, and a device with no place (a new one, or every device when the list is replaced)
  gets a place: a list given no places is spread over a grid of the space (as many columns as
  the square root of the count rounds up to, each box centred in its cell), and a later device
  gets the first free place 60 units clear of the others. A device the space has no free place
  for is put at a staggered corner place and named under the canvas until it is moved; it is
  never stacked silently. Clicking a device picks it (a strong-border outline); the arrows nudge
  it one unit, ten with Shift. Under the canvas sit Set LED counts (for a picked device with
  strips; it opens the count form over the canvas's top right) and Reset layout, which places
  every device afresh. The line under the canvas says what
  to do and whether the current effect runs across the whole layout, so the lights show the
  result while a device is dragged.
- **Settings** is a window of its own since round five (see the top of this file).

### 5.4 Right dock

A segmented control (Lighting | Details) in a 64 px header, centred on the page title's line.

- **Lighting**: Effect (a select: the trigger shows the effect's name and its strip running
  live, or Mixed while the devices differ; the menu shows each effect's name and strip and
  scrolls past ten rows), then the chosen effect's parameters, drawn from its descriptors alone (6.1):
  Colour when it takes one (a 128 px hue ring, nine swatches, the hex input, and under them the
  second colour's swatches with its label when it takes two), Options (one 28 px row per step
  or direction parameter: its label in a 64 px column, then a slider with its value or a
  segmented control; then Run across, Each device or Whole layout, for an effect where an LED's
place changes its colour), Brightness (a row like the options': its label in the 64 px column, the slider, then its value; every
  slider row's value is right-aligned in one 36 px column, so slider ends and values line up), and, while a device is selected, Apply to
  (a select: This device or All devices; choosing All devices gives every ready device this
  device's lighting and sends later changes to all). An effect that takes no colour shows no
  Colour section. At 1180 x 760 an effect with up to three options shows without scrolling;
  the dock scrolls past that.
- **Not ready**: the status badge and one line saying what to do; with no device ready to
  light (All lights with none, or a device that is gone), only that line.
- **Details**: key-value rows, and Set LED counts for a ready device with strips.

### 5.5 Keyboard

Every shortcut is in the action table of `actions.rs` (section 10): Ctrl+1 to Ctrl+3 go to
Devices, Effects, Layout; Ctrl+, opens the settings window; Ctrl+B folds the left dock and Ctrl+Alt+B the right one;
Ctrl+Shift+P or Ctrl+K opens the command palette. Tab and Shift+Tab move the focus through the
titlebar, the left dock, the centre and the right dock in that order. In the
tree, Up and Down move the selection, Right and Left open and close a device. A select opens with
Enter, Space, Up or Down; Up and Down move, Enter or Space choose, Escape and Tab close, and a
letter jumps to the next option starting with it (letters typed within a second build one
search). The swatches take the arrows; the slider takes the arrows and Home and End.

---

## 6. Components

Every control comes from the kit, `crates/aurion-ui/src/kit/`, one module per component, styled
only from the palette and the constants in 4.3. The review page shows every component in its
states: run with `--kit`.

| Component | Module | Sizes and look | Used in |
| --- | --- | --- | --- |
| Button | `button` | 24 compact, 28 form; primary, secondary (1 px strong border), ghost; optional 14 px leading icon; radius 8; Label face | Save counts, Apply to all devices, Set LED counts, Look again |
| Icon button | `icon_button` | 24 x 24, radius 8, ghost, icon 16; cannot be built without its `Tip` | Show details, Reduce LED animation, the sidebar and inspector toggles, profile actions |
| Badge | `badge` | 18 tall, radius 6, 6 px sides, optional 6 px dot; neutral, warn, info, code (an id, mono); `for_status` maps a device status to one | header ids in the count form, Needs setup and Not supported yet on the stage and in the Lighting dock, uses of an effect |
| Select | `select` | 28 trigger with value, an optional trailing piece (the effect strip) and chevron; a popover under it of 28 px rows with the same trailing piece and a check on the chosen one, scrolling past ten rows; keyboard and type-ahead; options are values, not indices | theme, Apply to, the Lighting dock's effect, the kit page |
| Menu | `menu` | the popover opened from an `Anchor`: a row under a press (so it opens below the row, unless the window's bottom pushes it up), or under the button from the keyboard; rows with a 14 px leading icon | device row context menu, profile actions |
| Tooltip | `tooltip` | panel fill, 1 px border, radius 8, Small face, optional key cap | every icon-only control, swatches, header labels, effect rows |
| Key cap | `kbd` | 18 tall, Badge face, 1 px strong border, radius 6 | tooltips of the navigation and the panel toggles |
| Segmented control | `segmented` | 28 tall, field tray radius 8, chosen segment elevated, radius 6 segments | Lighting / Details |
| Text and number input | `input` | 28 tall, field fill, its `Script` choosing the face (words and counts in Ui, hex in Data), 1 px border, strong border while focused, red when refused; the number input steps on Up, Down and the wheel; `parse_count` and `stepped` hold the typed range | hex colour, LED counts, profile names, the command palette's query |
| Switch | `switch` | 28 x 16, the accent when on | Reduce LED animation |
| Slider | `slider` | 4 px track in the accent, 12 px thumb, 14 px while dragged | option and Brightness rows (`params::slider_row`) |
| Swatch, colour dot | `swatch` | 16 px swatch, radius 6, text-colour ring with a 1 px gap when chosen; round dots 6 or 10 | presets; live colours in the list and on the rail |
| Section header, section, key-value row | `section` | header 24 tall, Heading face, optional right action; section padding 12 by 10 (`padded`); key-value rows 24, an id's value in mono (`key_code`); no dividers between sections | the Lighting dock, Details, Settings |
| List row, menu row | `row` | 28 tall, radius 8, icon 16, name, trailing slot; indent 16, no guide | device, effects, layout and settings lists, Lighting effect rows, menus |
| Popover | `popover` | radius 12, 1 px border, centre fill, no shadow; fades in over 140 ms each time it opens, keyed by `Popover` | select, menu, palette, profile popovers |
| Empty state | `empty` | one line and one quiet button, left-aligned | no devices, unsupported devices, a device that is not ready |
| State colours | `ink` | `lit` reports hover to a fade and returns its level; `icon_ink` and `label_ink` mix dim to bright | every row, navigation item, icon button and segment |

### 6.1 Effects and parameters

Effects are data in `aurion-core` (`EffectKind`, `EffectParams`, `ParamSpec`) and pure
functions in `aurion-engine`; every preview in the app (the stage, the effect strips in the
lists, the Effects page and an effect's page) is evaluated by the engine, never by maths of the
UI's own. Each effect lists its parameters as descriptors: its label in this effect (a comet's
size is its Tail) and its default, a `Param` that carries both which parameter it is and its
value, so a value can never be given to a parameter of another type. The parameter's range
(`ParamId::range`, each step type with its own `MIN` and `MAX`) decides the control:

| Parameter | Control |
| --- | --- |
| Colour | the hue ring, the presets and the hex input |
| Any other colour (Colour 2) | a row of presets under its label (To, Gap, Second) |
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
function; the dock and the pages need no change.

Every popover (select menus, context menus, the command palette, the profile chooser's
popovers) occludes the pointer, so a press on it never reaches a control under it; the colour
ring answers only a press its own hitbox receives. A select's menu takes its trigger's width.

### 6.2 Commands

Every change a view makes to the device model is one `aurion_proto::Command` sent through
`Lights::apply`, which runs `DeviceList::apply`: set the effect, a parameter, the brightness or
what the effect runs across on one device or every ready device (`Target`), set the whole
lighting at once (`SetLighting`, which profiles use), set a device's strip counts, move it in
the layout, place every device afresh (`ResetLayout`), or give every ready device one device's
lighting. A command either changes everything it asks for or nothing; taken, it returns each
device it changed with what that device held before (`Change` and `Was`: its lighting, its
place or its strip lengths), so "modified", undo and tool results can be built on it. A
refused command changes nothing and names why (`CommandError`: unknown device, not drivable,
counts not set, no device ready for an all-devices command, a parameter the targeted effect
does not take, or the model's own refusal such as a count over a named header's limit; a value
of the wrong type cannot be written, since `SetParam` carries a `Param`); the UI says a refusal in plain words that name the device and header
(`model::refusal`), never an id, in the page header until a command is taken. No view
changes a device any other way. Linked to the service, `Lights::apply` also sends each command
it took to the service (`service.rs`), which applies the same command to its own state; the
state the service sends back replaces the window's copy (section 13). The one other write is
Look again (`Lights::look_again`): with the samples it loads them afresh; linked, it links
again. An assistant will send the same commands.

---

## 7. Never do

A reviewer rejects the build if any of these appear.

1. Any gradient on chrome, any shadow, glow, blur or translucent overlay.
2. A colour, size, radius or space that is not in section 4; a hex value in a view file.
3. A control drawn by hand where the kit has one.
4. A coloured bar beside a row or navigation item; a fill on a navigation row.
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

`target/ui-shots/`, 1180 x 760, Dark unless named: `ws-all.png`, `ws-hub-solid.png`,
`ws-hub-rainbow.png`, `ws-setup.png`, `ws-effects.png`, `ws-layout.png`, `ws-settings.png`,
`ws-select.png` (theme select open), `ws-menu.png` (device menu open),
`ws-sidebar-expanded.png`, `ws-sidebar-collapsed.png`, `ws-sidebar-hover-mid.png` (a hover
fade mid-way), `ws-kit.png`; `ws-settings-light.png`, `ws-hub-solid-light.png`;
`ws-hub-solid-slate.png`, `ws-sidebar-collapsed-slate.png`; and `icons-zoom.png` (icons at 400%,
before and after the 1.5 stroke).

---

Round five follow-up shots are `target/ui-shots/m8-*.png`, 1180 x 760 unless named `min`
(1040 x 680), Dark unless named: `m8-dark-all.png`, `m8-black-all.png`, `m8-light-all.png`,
`m8-paper-all.png`, `m8-min-dark-all.png`, `m8-sidebar-collapsed.png`, `m8-app-menu.png`,
`m8-profile-menu.png` (opened from the footer), `m8-settings-window.png` (opened by Ctrl+,),
`m8-settings-theme-open.png` (the theme select open in it), `m8-main-settings.png`,
`m8-icons.png` (titlebar, navigation and footer at 400%) and `m8-corner.png` (the window's
four corners on the real desktop, Dark above, Light below).

Round five (shell) shots are `target/ui-shots/m7-*.png`, 1180 x 760 unless named `min` (1040
x 680), Dark unless named: `m7-dark-all.png`, `-device.png` (the hub), `-effects.png`,
`-layout.png`; `m7-black-all.png`, `m7-light-all.png`, `m7-paper-all.png`,
`m7-min-dark-all.png`, `m7-sidebar-collapsed.png`, `m7-inspector-hidden.png`,
`m7-app-menu.png`, `m7-settings-window.png` and `m7-light-settings-window.png` (760 x 560),
`m7-settings-search.png` ("led" typed), `m7-main-with-settings.png`, `m7-light-settings.png`,
and `m7-icons.png` (the titlebar, navigation, header and footer icons at 400%, round four's
above, round five's below).

Review round five shot: `target/ui-shots/m6-black-all.png`, the built-in Black theme on All
lights.

Restyle round four shots are `target/ui-shots/m4-*.png`, 1180 x 760 unless named `min` (1040 x
680), in the new grey Dark unless named: `m4-dark-all.png`, `-device.png` (the hub selected),
`-effects.png`, `-layout.png`, `-settings.png`, `-select.png` (effect select open) and
`-palette.png`; `m4-device-menu.png`, `m4-no-devices.png`, `m4-setup.png` (count form),
`m4-light-all.png`, `m4-light-effects.png`, `m4-paper-all.png`, `m4-midnight-all.png` (the
blue-tinted theme), `m4-min-dark-all.png`, `m4-min-dark-effects.png`,
`m4-sidebar-collapsed.png` and `m4-inspector-hidden.png`.

Polish round three shots are `target/ui-shots/p3-*.png`, 1180 x 760 unless named `min` (1040
x 680): `p3-dark-all.png`, `-effects.png` (the gallery, a row under the pointer),
`-settings.png`, `-select.png` (effect select open), `-palette.png` and `-layout.png`;
`p3-device-menu.png`, `p3-no-devices.png`, `p3-light-all.png`, `p3-light-effects.png`,
`p3-paper-effects.png`, `p3-min-dark-all.png` and `p3-min-dark-effects.png`.

Fix round two shots are `target/ui-shots/f2-*.png`, 1180 x 760 unless named `min` (1040 x
680, the smallest window): for each of Dark, Light and Paper `f2-<theme>-all.png`,
`-select.png` (effect select open), `-layout.png`, `-effects.png`, `-settings.png` and
`-palette.png`; `f2-min-<theme>-all.png`, `-setup.png` (count form on the stage) and
`-layout.png`; `f2-min-scroll.png` (docks at their widest: the stage scrolls with its bar);
`f2-light-solid.png`, `f2-light-profile.png`, `f2-device-menu.png`, `f2-palette-query.png`,
`f2-no-devices.png`, `f2-no-devices-layout.png`, `f2-kit.png` and `f2-slate-installed.png`.

Round two shots are `target/ui-shots/r2-*.png` at 1180 x 760: `r2-palette.png`,
`r2-palette-query.png`, `r2-profile-chooser.png`, `r2-t7.png` (delete confirm),
`r2-theme-<name>.png` for each new theme on the Devices page, `r2-layout.png` (spread defaults),
`r2-layout-counts.png`, `r2-light-swatches.png`, `r2-settings-themes.png`, `r2-no-devices.png`,
`r2-no-devices-layout.png`, `r2-direction.png` and `r2-kit.png`.

## 9. Not verified

- **The reference's exact values and font.** Colours were sampled from a lossy screenshot; the
  typeface (Berkeley Mono) is from third-party write-ups. Aurion's tokens are close, not copies.
- **IBM Plex file names and weights.** The licence (OFL 1.1) was confirmed on the project page;
  the exact static file names in the release archive are from memory. Confirm when
  downloading. Only the weights the faces use are bundled: Sans Regular and Medium, and Mono
  Regular.
- **gpui-component shapes.** Whether the slider thumb and the switch can be made rectangular
  with radius 2 was not checked; the fallback is stated in section 6. The colour picker, select,
  switch, slider, tooltip, tag, table and status-bar modules exist in 0.11.0 (seen in the
  registry source); their styling hooks were not read.
- **Later reference screenshots.** Values in the second table of 2.3 are from lossy WebP
  samples: the most common pixel in a small region, possibly off by a step. The reference's
  borderless input fill does not meet 3:1 as a boundary; the spec compensates with a required
  value or placeholder and a hover outline.
- **Letter-spacing.** Not found in `gpui-pre` 0.3.14's style code; the spec does not use it.
- **Clickable items in the titlebar.** (Kept from the first direction.) Tabs in the titlebar
  were assumed to receive clicks on Windows, as Zed's titlebar buttons do. If they do not, the tabs
  move to the left end of a 28 px row under the titlebar with the same styling.
- **Fan LED order and start angle.** Which physical LED is index 0 on each SL-Infinity ring is
  not documented here; the drawing starts at 12 o'clock.
- **Animation cost.** Measured on 2026-11-30 by the process's CPU cycles
  (`QueryProcessCycleTime`, 10 s samples), release build, window focused at 1180 x 760: Rainbow
  on All lights took about 25% of one 4.7 GHz core with the whole window rebuilt every frame
  (about 1.3 ms a frame at 190 frames a second) and about 15% with the live layer (0.5 to
  0.9 ms a frame at 170 to 280 frames a second); Solid idles at 0.6% both ways, asking for no
  frames. What is left per frame is mostly GPUI drawing and presenting the window; the frame
  cap of 4.3 now holds animation to 60 frames a second (see "Frame cap cost" below). The process times Windows reports by clock tick
  read 40% and 2% for the same runs and are not to be trusted at these loads.
- **Hardware-control apps.** G HUB, NZXT CAM, Wave Link, Stream Deck, Hue and Nanoleaf were not
  examined; Ableton, Bitwig, Things and Raycast are cited from general knowledge only.
- **Hover fade at other scales.** The fade and icon crispness were checked at 100% scale only;
  150% was not tried: gpui-pre 0.3.14 has no scale override (the window takes its display's
  DPI), and changing the Windows display scale is a system setting.
- **Live System theme switching.** The window-appearance observer is wired; flipping the Windows
  setting while the app runs was not tried, since it is a system setting, and
  `App::set_window_appearance` is a no-op on Windows, so it cannot stand in.
- **Round two cost.** Measured on 2026-11-30 as above, release build, 10 s samples: Rainbow on
  All lights 13.9 to 14.8% of one core (the earlier build 13.9 to 15.6% in the same session),
  Solid 0.6%. Reduced LED animation showed 22 fps, not 30, at 3.5 to 3.8%: the 33 ms timer
  waited for the next display tick.
- **Frame cap cost.** Measured on 2026-11-30 the same way (release build, focused, 1180 x
  760, two 10 s samples each), the round-two build against the capped one: Rainbow on All
  lights 16.7 to 18.2% of one core at 144 fps before, 8.6% at 59 to 60 fps after; reduced LED
  animation 4.1 to 4.2% at 22 fps before, 4.5 to 4.6% at 30 fps after (more frames, as
  asked); Solid 0.6% both, asking for no frames. With the engine's kept spots and only shown
  devices rendered as well, the final build of that round: Rainbow 6.8 to 6.9% at 60 fps
  (the round-two build, run again in the same session, 14.3 to 14.9% at 249 fps: the display
  ran at a higher rate in that run), reduced 3.8 to 3.9% at 30 fps, Solid 0.6%. The pacer's
  tests cover 60, 144 and 240 Hz displays; only what this machine's display gave was run.
- **Polish round three cost.** Measured on 2026-11-30 the same way (release build, focused,
  1180 x 760, Rainbow on All lights, 10 s samples): 7.1 to 7.3% of one core at 60 fps; the
  round-two tip, run alternately in the same session, 7.3 to 7.5%, so the 6.8 to
  6.9% recorded above was a quieter machine, not a cheaper build. This machine has Windows'
  animation effects off, so every fade of this round was skipped (`Transitions::Skip`) in
  the shots and the measure; the fades with animation on are covered by `fade.rs`'s tests
  only.
- **Restyle round four cost.** Measured on 2026-11-30 the same way, two runs each alternately:
  Rainbow on All lights 6.0 to 6.3% of one core on this build, 6.9 to 7.3% on the round-two
  build; Solid 0.6% both, asking for no frames. The fades (popovers, docks) were not measured
  with animation on: this machine has Windows' animation effects off, so the app skips them.
  Each popover open or dock toggle rebuilds the cached workspace per frame for the fade (about
  ten renders); that cost stays unmeasured.
- **Click-through.** That a press on a menu row no longer reaches a control under it was checked
  in the app (picking Wave over the Direction control left it at Forward). The decisions are
  tested as pure functions (`right::pressed_hue`, `lighting::dragged_hue`,
  `pages::stage::stage_click`); the event wiring around them is not, since that needs GPUI's
  test-support build, which pulls crates the gate does not build today.
- **Window-button tooltips and dragging on Linux.** Not tried.

---

## 10. Preferences, profiles and the action table

- **Config folder.** `%APPDATA%\Aurion`, else `$XDG_CONFIG_HOME/aurion`, else
  `$HOME/.config/aurion` (`prefs::config_dir`, absolute paths only); `--config-dir <path>`
  replaces it, which every screenshot and test run uses.
- **Preferences.** `preferences.toml`: the theme by name, LED animation, each dock's width and
  open or closed state, the right dock's tab, where the user is (`page`: `all`,
  `device:<id>`, `effects`, `effect:<word>`, `layout`; the navigation's highlight follows
  from it and is not kept; any other word, `settings` from before round five included, and
  the tab bar's old keys are passed over and give All lights), the profile
  shown, and the window's bounds and whether it was maximised. The file is read capped at
  64 KiB; every value is checked and held to its range (dock widths to the dock's range, the
  window to 1040 x 680 up to 16384), a value that is not one keeps its
  default, unknown keys are ignored, and a file that is not UTF-8 TOML gives the defaults and
  one line on stderr. A page whose device is gone gives All lights, a theme no longer on offer is
  reported and Dark used, and a window whose titlebar has less than 64 x 16 px on any display
  opens centred. The file is written whole through a file beside it and a rename, 500 ms after
  the last change (so dragging a dock edge writes once), from a task, never while painting; a
  write due when the window closes is made then.
- **Profiles.** A profile is a name and, per device, its place and its lighting (effect, every
  parameter, brightness, what it runs across). It lives as `profiles/profile-N.toml`, the name
  inside the file, so a name never becomes a file name. Files are read capped (64 KiB each, 64
  files, 64 devices each); each value goes through its type's own check (`Speed::new`,
  `Brightness::new`, `colour::from_hex`, the words of `EffectKind`, `Direction` and
  `RunAcross`), and a file with any value that is not one, a duplicate device or a taken name
  is refused whole and reported once. Applying one sends a `SetLighting` and a
  `SetLayoutPosition` per device that is here (a device that needs its counts is only moved); a
  device it names that is gone is kept in the file and reported. The chooser at the foot of
  the sidebar is a select ("No profile" while none is shown) with a dot while the lights
  differ from the profile shown; its menu (Save as new profile; Save, Rename, Duplicate;
  Delete) opens from the app menu or the palette, under the titlebar's left end, and its
  naming and delete popovers open where the menu did; a failed change is said in the page
  header.
- **The action table.** `actions.rs` holds every action: go to a page, toggle a dock, open the
  palette or the settings window, About, reduce LED animation, the profile menu, select All
  lights or a device, set an effect, choose a theme, show a profile, quit. The actions with
  shortcuts are those whose `Action::keys` name any (`Action::bound`), matched by
  `Action::of_keystroke`; the titlebar's strip, the app menu and their tooltips
  read their icons, words and key caps from it; the command palette lists it. The palette
  (`finder.rs`) opens 72 px under the window's top, 520 px wide: a query, then the actions it
  matches (letters in order, word starts and runs scoring more; at most 64 query characters and
  50 rows), each with its icon and key cap. Up, Down, Enter and Escape drive it.

## 11. How to add

- **A device kind.** Add the `DeviceKind` variant in `crates/aurion-proto/src/lib.rs` and its row
  in `kind_facts` in `crates/aurion-ui/src/model.rs` (name, short word, icon); the tree, rail,
  headers, palette and refusals read it from there.
- **A topology.** Add the `Topology` variant in `crates/aurion-core/src/device.rs` with its LED
  count and places, and its `Lane` variant in `crates/aurion-core/src/layout.rs` (a lane holds
  its zone's counts, so a lane never pairs with a zone of another shape, and `Lane::leds` gives
  every LED's offset), then its painter in `pages/stage.rs` and `pages/layout.rs`; the compiler
  lists every match that must take it. The Layout page draws every LED at `Lane::leds`, fans'
  bodies at `Lane::fan_centre`; the stage draws its rings at the layout's `INNER_RADIUS` and
  `OUTER_RADIUS` (`rings::Ring::band`).
- **An effect.** Add the `EffectKind` variant with its descriptors in
  `crates/aurion-core/src/effect.rs`, and in `crates/aurion-engine/src/effects.rs` its `Now`
  arm (what every LED shares at a time, worked out once a frame) and its function of a spot;
  say in `EffectKind::animates` and `spatial` what it does, which a test checks against the
  function. The dock, the effect pages, the palette and profile files need no change.
- **A parameter.** Add the `ParamId` and `Param` variants (and for a step, its `steps!` type
  with its range) and its field in `EffectParams` in `crates/aurion-core/src/effect.rs`; the
  compiler lists every match. The dock gives a step parameter a slider and a colour one a
  swatch row from its range alone (`lighting::step_params`, `lighting::colour_params`); a
  profile file needs its key in `crates/aurion-ui/src/profiles.rs`.
- **A page.** Add the `Nav` variant in `crates/aurion-ui/src/nav.rs` (name, icon), its
  shortcut in `Action::keys` in `actions.rs`, a `Doc` variant in `workspace.rs` with its
  entry's page in `workspace::page_of` and its body function, matched in `centre.rs` with its
  title, facts line and ground; its word in `prefs::doc_word` (`prefs::doc_of` reads the
  words of every entry's page; a page whose word is missing is
  never restored); its entry in `Doc::nav`; its list in `left.rs` if it has one. The
  titlebar's strip (`titlebar::top`) and the palette list every entry by themselves.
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
  `ui hal` step (`scripts/check/ui_hal.py`) fails when the app names any other part of it. The device itself shows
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
  keeps it. The stage with no devices says what is true: "Connecting to the lighting service",
  "The lighting service is not available:" and the reason, or, linked, "No supported device is
  connected". Settings > About says where the devices come from (Samples, or the lighting
  service and whether it is connecting, reachable or not).
- **Look again.** Linked, it asks the service to rescan: new devices are listed and devices
  that are not driven (lost, not opened, not answering) are tried again. With the link failed,
  it links again; with the samples, it loads them afresh.
- **Changes.** A command is applied to the window's copy at once, so the controls answer without
  a round trip, and sent to the service. A state from the service is shown only once every
  command is answered, and never when it is older than the last command or rescan the service
  took, so a slider never jumps back. A command the service refuses shows its refusal in the
  page header, and the service's next state is what the window shows. When the link fails, the
  window drops the service's devices, whose state it no longer knows, and sends nothing more.
- **What the window says of a device.** The devices are the service's, as it found them: the
  hub's four ports, the board's three headers (`D_LED1` to `D_LED3`, only once its controller
  is known to be the owner's) and the card, each one zone of one light. The page header's facts
  line for a device says how much the device itself shows ("shows one colour per port",
  "shows one colour per header", "shows one colour for the whole card"), and what the service
  says of it besides: for the card, that its white balance is provisional and reds and greens
  show dim. A device the service has a driver for but does not drive now carries a "Not driven"
  badge and mark and says why, with the cause, in the header and the Lighting dock ("The
  Gigabyte motherboard is not driven: it stopped answering while Aurion drove it (...)"); it
  keeps its lighting for when it is driven again.
- **Profiles.** A profile saves each device's kind with its lighting, and shows a lighting only
  on a device of the same kind; a file from before kinds were saved only moves devices.
- **Not verified.** The link has not run against the real service on the owner's machine; the
  GPUI side of it (the task that hands events to the window) has no automated test.
