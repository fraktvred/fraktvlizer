---
name: app-design
description: Design judgement for Fraktvlizer's egui control window, the "Console" look. Use when designing, building or reviewing any UI in crates/ui - a new panel, widget, state, dialog or workspace layout - and before committing a visual change, to check screenshots against the Console rules and the live-performance needs of a VJ at a rave. Not for the visuals on the outputs (generators, effects) and not for web pages.
---

# App design: the Console

Fraktvlizer's control window is an instrument panel, used in a dark booth, often at 2 am, with the audience watching
the output and not the screen. The interface stays near-black, quiet and exact. Colour shows up only for what is
**on**, **picked**, **wrong**, or **not the show**. The visuals are the colourful part, never the chrome.

Judge every UI change against three things, in this order:
1. **Can a tired person act on it without misreading it?** Safety first: Blackout, what is live, what is about to fire.
2. **Does it follow the Console rules below?** Consistency beats local taste.
3. **Is it calm?** Every fill, line and colour must earn its place.

## Where the rules live

- `crates/ui/src/style.rs`: the tokens. Every colour, size and font comes from here; never a literal in a widget.
- `crates/ui/src/widgets.rs` (with `widgets/`), `menu.rs`, `meta.rs`, `icons.rs`, `dialog.rs`, `toolbar.rs`: the
  components. Reuse them; add a state there, not a look-alike at the call site.
- The CLAUDE.md "Look" decision and `crates/ui/CLAUDE.md` (UI conventions).
- The user's design system "Fraktvlizer Console" mirrors these; the code wins where they differ.

## The rules

**Colour has a job, or it is not there.**

| Colour | Job | Never |
|---|---|---|
| `on()` (#470ff4 in Violet) | a fill for what is **on** (a lit toggle, Auto, Record) | picked, hover, text, borders, decoration |
| `focus()` (#8a6cff in Violet) | focus, **picked** (2 px edge), playing, modulation, the default answer's tint, a menu's check | a large fill |
| ORANGE #ff9e66 | warning, and **the output is not the show** (Blackout, Test pattern, Edit on output) | anything routine |
| RED #ff5f52 | error, a destructive action (on DANGER_HOVER when pointed at), clipping, a missing file | emphasis |
| GEN / FX / OP / WGSL / LIVE | patch node categories, only on node edges, library swatches, add menus | anything else |

The accent (`on()`, `focus()`) is read at run time and is the user's choice (Settings › Theme), so it is never a literal; check a new UI in more than Violet (`render_the_theme_page_in_every_accent`): a tint of
it is a function in `style.rs` worked out from `focus()` (`focus_band`, `default_tint`, `default_key`, `drop_tint`).

- Text steps down FG › DIM › MUTE › FAINT. FAINT (#85807a, 4.5:1 on PANEL) is for line numbers, free keys and a
  menu's key column, never for something a person must read to act.
- A choice between Off and one thing is one toggle, never a two-way segmented row (a lit "Off" can't happen).
- Hairlines are parchment at 10 % (LINE), 28 % (LINE_STRONG) and 6 % (LINE_FAINT).
- No gradients, no glows, and one shadow (popups and floating windows only).

**Shape and space**
- Square everywhere; round only for literal dots.
- Every control is ROW (22 px) tall, with strips and menu rows at 24 px.
- Space: 4 px between controls, 7 px text inset, 10 px from a panel edge.
- Readouts side by side are split by META_GAP space or a change of colour, **never "·", "|" or "—"**.

**Type**
- Inter for words, Geist Mono for numbers that change while you watch, Russo One for the wordmark only.
- Sizes come from the scale in `style.rs`: `TYPE_TEXT` 12 (rows, buttons), `TYPE_GROUP` 11.5, `TYPE_NOTE` 11,
  `TYPE_CAPS` 10.5, `TYPE_TAG` 10 (mono), `TYPE_TITLE` 13. Older call sites still pass bare numbers; move a
  workspace's onto the tokens when you work in it.
- Nothing below 10.5 px for words (`no_words_below_the_floor` fails the build's tests on any `body`, `medium` or
  `semibold` under it).
- A readout mixing words and numbers ("Difference 2 bars") is `widgets::words_and_numbers`: Inter words, mono
  numbers. Never a whole sentence in mono.
- Capitals (`caps`, `widgets::caps_job` for painted text) for a panel's strip, a table's column heads, a menu's
  section and Control's BUILT-IN KEYS (UI refresh decision 6). Groups inside a panel (the browser's folders,
  Settings' list groups) are `group_heading` / `style::group_label`: sentence case, medium 11.5, DIM, the count in
  mono MUTE; a panel never repeats its strip's name. Tags are `tag`: mono 10, MUTE, no fill, lower case ("armed",
  "off", "2 phones"); names keep their own case (MIDI, Art-Net). Kind chips on a picture (TEXT, FX) stay capitals.

**States** come from the widget and are never redrawn at a call site:
- hover is lighter (RAISED, FG text), with no outline; a quiet button goes from no ground to CONTROL;
- pressed sinks (PANEL with a WELL line along the top);
- on is an `on()` fill;
- picked is RAISED with a 2 px `focus()` edge (`picked_tab`, `picked_row`);
- a dialog's default answer is `default_tint()` with its ↵ chip, last among the answers;
- focus is a 2 px `focus()` ring 1 px inside the control, only after the keyboard moved focus;
- disabled is 40 %, but a toggle's lamp keeps full strength; the Info View says why;
- armed is ORANGE on ARMED.

**Value boxes** fill from their default where it lies inside the range (else from the start), in FILL_QUIET at rest,
FILL_ACTIVE while dragged; at an inner default the box is empty and its value MUTE; a modulated value reads `focus()`.
Pickers are buttons (CONTROL), never wells; search fields are `search_field` (GROUND, LINE_STRONG edge, magnifier).

**Help** lives in the Info View (title, one or two plain sentences, keys), not in sentences beside the controls.

## Live-performance checks

Ask these of every screen you change:
- **Blackout** is visible from every workspace and at every window width, and can't be mistaken for an ordinary
  button.
- **What is live** reads at a glance: the playing clip, what is on, what modulation is moving.
- **Nothing hides the Program monitor.** A dialog dims the window but leaves Program and Preview lit.
- **No destructive action sits one slip from a common one.** Delete is last in a menu, in red, and stays red on hover.
- **Nothing flickers or redraws on a timer** where the user asked it not to (CLAUDE.md "Standing user preferences").
- **Narrow windows still work:** the UI tests lay every workspace out at 1440 and 720. Check 1000 px (`NARROW`) by eye.

## How to look

You can't judge a UI from its code. Look at it.
1. `cargo shot <scratchpad>/x.png [--patch|--3d|--output|--lights|--capture|--control|--settings|--keys]`, one run per
   question, as the check-a-change skill describes. States a flag can't reach (hover, a menu open, a dialog) come from
   the ignored egui_kittest render tests (`FRAKTVLIZER_SHOT=<file>.png cargo test -p fraktvlizer render_… --ignored`);
   copy one for a new state.
2. Open the PNG with Read. Screenshots are 2× (2880 × 1800 for 1440 × 900). Crop what you're judging
   (`sips -c <h> <w> --cropOffset <y> <x>`) and look at it at full size; a whole window shrunk to fit hides 1 px
   mistakes.
3. When a design board exists for the change, put your crop beside the board's frame and name every difference you
   see. Fix it, or say why the board is wrong.
4. Check contrast with numbers, not by eye: text needs 4.5:1 against what it sits on, large or bold controls 3:1.
   The usual pairs: DIM on CONTROL 10.6:1, MUTE on GROUND 6.5:1, white on Violet's `on()` 8.6:1, FAINT on PANEL 4.5:1.

## Review output

When asked to review, or before a visual commit, write findings as:
- **What:** the element, its workspace and the screenshot crop.
- **Why it matters:** which rule above, or which live-performance check.
- **Fix:** the token or widget state to use, never a new literal.

Rank them: safety, then misreadable state, then consistency, then polish. Say what works too, briefly. A rule you
think is wrong is a question for the user, not a quiet exception.

## Don't

- Re-propose settled choices: egui as the toolkit, the Console look, moving thumbnails, the toggle's lamp (chosen over
  a checkbox), heavy generators. See CLAUDE.md "Decisions" and "Standing user preferences".
- Borrow web habits: rounded cards, hover lifts, gradients, emoji, outline buttons, colour for decoration.
- Add a colour or size at a call site. A new need is a new token in `style.rs`, with a doc comment saying its one job.
