//! The one key table, in three tiers (Keys board):
//! - **Live keys** are mappings. The app ships some as built-in rows of the mapping table (B, T,
//!   1–8, ⇧Esc, R / F / ⇧1–8 in Jam, see `controls::BUILTINS`); they fire in every workspace and can be changed or
//!   turned off like the user's own.
//! - **Edit commands** (⌘ / Ctrl + a key, `EDIT`) are fixed. They never become control inputs, so
//!   Learn cannot take them and no mapping can take Save or Undo.
//! - **Context keys** (`CONTEXT`: arrows, ⌫, Esc, Tab, ↵, Space, F, S, L, /) go to whatever owns
//!   them where they are pressed: a focused control, an open menu, the canvas of the workspace
//!   (`App::owns`). Anywhere else a mapping on them fires.
//!
//! A key reaches the mappings as `Source::Key` with its modifiers in front: "B", "Shift+Escape",
//! "Alt+1" (`source_name`). `?` opens the keyboard overview from anywhere.
use crate::controls::Mapping;
use crate::info::{self, Info};
use crate::style::*;
use crate::{App, Workspace};
use control::Source;
use eframe::egui::{self, Align2, Color32, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

/// Keys that belong to the focused control, the open menu or the workspace's canvas first.
pub const CONTEXT: [Key; 13] = [
    Key::ArrowUp,
    Key::ArrowDown,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::Delete,
    Key::Backspace,
    Key::Escape,
    Key::Tab,
    Key::Enter,
    Key::Space,
    Key::F,
    Key::S,
    Key::L,
];

/// What a context key does where it is owned, for the warning under a mapping on it.
pub fn context_caption(name: &str) -> Option<&'static str> {
    Some(match name {
        "Up" | "Down" | "Left" | "Right" => "nudges the picked point or node in Patch and Output",
        "Delete" | "Backspace" => "deletes the picked node in Patch",
        "Escape" => "cancels and closes",
        "Tab" => "moves the keyboard focus, so this mapping never fires",
        "Enter" | "Space" => "presses the focused control",
        "F" => "fits the view in Patch and Output",
        "S" => "snaps points in Output",
        "L" => "tidies the patch in Patch",
        "Slash" => "goes to the search in Patch",
        _ => return None,
    })
}

/// The edit commands: fixed, ⌘ on macOS, Ctrl elsewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    New,
    Open,
    Save,
    SaveAs,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    MapMode,
    SelectAll,
    EditOnOutput,
    Lock,
    CopyWarp,
    PasteWarp,
    MediaManager,
    Group,
    Ungroup,
    AddLayer,
    Deck(usize),
    BypassNode,
    Dice,
    Mutate,
    Zoom100,
    Settings,
}

/// The keyboard overview's list of edit commands, as the Keys board names them.
pub const EDIT: [(&str, &str); 16] = [
    ("New, Open, Save", "⌘N ⌘O ⌘S"),
    ("Save as", "⇧⌘S"),
    ("Undo, Redo", "⌘Z ⇧⌘Z"),
    ("Cut, Copy, Paste, Duplicate", "⌘X ⌘C ⌘V ⌘D"),
    ("Map mode", "⌘M"),
    ("Select all (layers, nodes, slices)", "⌘A"),
    ("Edit on output, Lock slice", "⌘E ⌘L"),
    ("Copy, paste warp (Output)", "⌥⌘C ⌥⌘V"),
    ("Media manager", "⇧⌘M"),
    ("Group, Ungroup (layers, slices)", "⌘G ⇧⌘G"),
    ("Add layer", "⇧⌘L"),
    ("Switch deck", "⌘1–9"),
    ("Bypass node (Patch)", "⌘B"),
    ("Dice, Mutate (clip, node, patch)", "⌘R ⇧⌘R"),
    ("Zoom 100% (canvas)", "⌘0"),
    ("Settings", "⌘,"),
];

/// The live keys with ⌥ or ⇧, for the overview.
pub const MODS: [(&str, &str); 2] = [("Stop all", "⇧Esc"), ("Move layer", "⌥↑ ⌥↓")];

/// The edit command a key press is, if ⌘ / Ctrl is held.
pub fn command(key: Key, modifiers: Modifiers) -> Option<Command> {
    if !modifiers.command {
        return None;
    }
    let (shift, alt) = (modifiers.shift, modifiers.alt);
    Some(match key {
        Key::N => Command::New,
        Key::O => Command::Open,
        Key::S if shift => Command::SaveAs,
        Key::S => Command::Save,
        Key::Z if shift => Command::Redo,
        Key::Z => Command::Undo,
        Key::Y => Command::Redo,
        Key::X => Command::Cut,
        Key::C if alt => Command::CopyWarp,
        Key::C => Command::Copy,
        Key::V if alt => Command::PasteWarp,
        Key::V => Command::Paste,
        Key::D => Command::Duplicate,
        Key::M if shift => Command::MediaManager,
        Key::M => Command::MapMode,
        Key::A => Command::SelectAll,
        Key::E => Command::EditOnOutput,
        Key::L if shift => Command::AddLayer,
        Key::L => Command::Lock,
        Key::G if shift => Command::Ungroup,
        Key::G => Command::Group,
        Key::B => Command::BypassNode,
        Key::R if shift => Command::Mutate,
        Key::R => Command::Dice,
        Key::Num0 => Command::Zoom100,
        Key::Comma => Command::Settings,
        _ => return Some(Command::Deck(digit(key).filter(|n| (1..=9).contains(n))? - 1)),
    })
}

fn digit(key: Key) -> Option<usize> {
    [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9]
        .iter()
        .position(|k| *k == key)
}

/// How a key press reaches the mappings: its name with ⇧ and ⌥ in front. None for an edit command.
pub fn source_name(key: Key, modifiers: Modifiers) -> Option<String> {
    if modifiers.command || modifiers.ctrl || modifiers.mac_cmd {
        return None;
    }
    let mut name = String::new();
    if modifiers.shift {
        name.push_str("Shift+");
    }
    if modifiers.alt {
        name.push_str("Alt+");
    }
    name.push_str(key.name());
    Some(name)
}

/// `text` with the Mac key symbols the boards use (⌘ ⌃ ⌥ ⇧ ⌫) written as this system names its
/// keys: unchanged on macOS, "Ctrl+Shift+Z" for "⇧⌘Z" elsewhere, where the keyboards say Ctrl,
/// Alt and Shift. Every key shown to the user goes through it (menus, Info View, status bar,
/// keyboard overview), so the texts themselves stay in the boards' Mac notation.
pub fn os(text: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(target_os = "macos") { text.into() } else { spelled(text).into() }
}

/// `os` for a system other than macOS, on every system, so it can be tested anywhere.
fn spelled(text: &str) -> String {
    if !text.contains(['⌘', '⌃', '⌥', '⇧', '⌫']) {
        return text.to_string();
    }
    // the overview's own "⌘ / Ctrl" would read "Ctrl / Ctrl"
    let chars: Vec<char> = text.replace("⌘ / Ctrl", "Ctrl").chars().collect();
    let modifier = |c: char| matches!(c, '⌘' | '⌃' | '⌥' | '⇧');
    let mut out = String::with_capacity(text.len() + 16);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        if c == '⌫' {
            out.push_str("Backspace");
            continue;
        }
        if !modifier(c) {
            out.push(c);
            continue;
        }
        // a run of modifiers in the Mac's order (⌃⌥⇧⌘), written in the PC's (Ctrl+Alt+Shift+)
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        let mut m = c;
        loop {
            match m {
                '⌥' => alt = true,
                '⇧' => shift = true,
                _ => ctrl = true,
            }
            match chars.get(i) {
                Some(&n) if modifier(n) => (m, i) = (n, i + 1),
                _ => break,
            }
        }
        let names: Vec<&str> = [(ctrl, "Ctrl"), (alt, "Alt"), (shift, "Shift")].iter().filter(|(on, _)| *on).map(|(_, n)| *n).collect();
        out.push_str(&names.join("+"));
        // what follows decides whether it is a combination: "⇧⌘Z", "⌘,", "⌥↑", "⌥-drag",
        // "⇧ Esc", "⇧ Click" are; "⇧ fine", "hold ⇧" and a modifier at the end are not
        match (chars.get(i), chars.get(i + 1)) {
            (None, _) => {}
            (Some('-'), Some(n)) if !n.is_whitespace() => {
                out.push('+');
                i += 1;
            }
            (Some(' '), Some(n)) if n.is_uppercase() => {
                out.push('+');
                i += 1;
            }
            (Some(n), _) if !n.is_whitespace() => out.push('+'),
            _ => {}
        }
    }
    out
}

/// A key's name as the boards print it: "⇧ Esc", "⌥1", "↓", "⌫" (on macOS; through `os` elsewhere).
pub fn pretty(name: &str) -> String {
    os(&mac_name(name)).into_owned()
}

fn mac_name(name: &str) -> String {
    let (mut out, mut rest) = (String::new(), name);
    while let Some((modifier, tail)) = rest.split_once('+').filter(|(m, _)| matches!(*m, "Shift" | "Alt")) {
        out.push_str(if modifier == "Shift" { "⇧" } else { "⌥" });
        rest = tail;
    }
    let key = match rest {
        "Escape" => " Esc",
        "Backspace" => "⌫",
        "Delete" => "⌦",
        "Enter" => "↵",
        "Up" => "↑",
        "Down" => "↓",
        "Left" => "←",
        "Right" => "→",
        "Slash" => "/",
        "Minus" => "-",
        "Equals" => "=",
        "Comma" => ",",
        "Period" => ".",
        "Semicolon" => ";",
        "Quote" => "'",
        "OpenBracket" => "[",
        "CloseBracket" => "]",
        "Backslash" => "\\",
        other => other,
    };
    if out.is_empty() { key.trim_start().to_string() } else { out + key }
}

/// The screen whose output window had the last key typed on it, plus one; 0 for the control window.
/// Set by the window loop (`Windows::window_event`), which forwards those keys to the control window.
pub static TYPED_ON_SCREEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl App {
    /// Whether a bare context key belongs to something other than the mappings here and now.
    pub fn owns(&self, ctx: &egui::Context, key: Key) -> bool {
        if !CONTEXT.contains(&key) && key != Key::Slash {
            return false;
        }
        // Esc cancels Learn in every workspace
        if key == Key::Tab || (key == Key::Escape && self.learning.is_some()) {
            return true;
        }
        let focused = ctx.memory(|memory| memory.focused()).is_some();
        if focused
            && matches!(key, Key::Space | Key::Enter | Key::Escape | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight)
        {
            return true;
        }
        match self.workspace {
            Workspace::Patch => crate::patch::editor_key(key, Modifiers::NONE),
            Workspace::Output => crate::mapping::editor_key(key, Modifiers::NONE),
            Workspace::Perform => match key {
                Key::Escape => self.map_mode || self.cue.is_some() || self.clip_picked.is_some(),
                Key::Delete | Key::Backspace => self.clip_picked.is_some(),
                Key::Slash => true,
                _ => false,
            },
            // the arrows nudge the frame
            Workspace::Capture => matches!(key, Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight),
            // the canvas's keys as Output's; B and ⇧B stay live
            Workspace::Lights => crate::mapping::editor_key(key, Modifiers::NONE),
            // ⌫ removes the tree's picked row, else deletes the picked source; ↵ renames that source
            Workspace::ThreeD => match key {
                Key::Delete | Key::Backspace => self.three.picked.is_some(),
                Key::Enter => self.three.child.is_none() && self.three.picked.is_some(),
                _ => false,
            },
            Workspace::Control => false,
        }
    }

    /// The screen whose output fills the display the control window stands on, if one does.
    fn output_over_controls(&self, ctx: &egui::Context) -> Option<usize> {
        let (rect, scale) = ctx.input(|input| (input.viewport().outer_rect, input.viewport().native_pixels_per_point));
        // egui gives the window's place in points of its zoomed UI; back to the window's pixels
        let middle = rect?.center() * ctx.pixels_per_point();
        self.output.as_ref()?.borrow().covering((middle.x as f64, middle.y as f64), scale? as f64)
    }

    /// This frame's key presses: `?`, the edit commands, then the live keys, in the order typed.
    /// Nothing while a text field is typed in or a menu is open (its letters are its own).
    pub fn keys(&mut self, ctx: &egui::Context, show: &mut engine::Show, setup: &mut output::Setup) {
        // Lights › Aim's ⇥ stores and goes on: egui hands focus out as widgets draw, so it is held here
        self.rigging.hold_tab(ctx, self.workspace == crate::Workspace::Lights);
        // Esc on a fullscreen output window, or on the control window while an output covers it,
        // makes that output a window again: nothing else gets back to the control window. The keys
        // stay with the control window while an output is in front, so asking only the window typed
        // on missed it (2026-11-22). Before everything else, since a popup or text field on the
        // hidden control window must not keep the key.
        // An output Esc took out of full screen before this frame could run (`Output::escape`)
        // is written into the setup here, and the key it came with is spent.
        let windowed = self.output.as_ref().map(|output| output.borrow_mut().take_windowed()).unwrap_or_default();
        for index in windowed {
            if let Some(screen) = setup.screens.get_mut(index)
                && screen.display.is_some()
            {
                (screen.display, screen.display_name) = (None, None);
                self.say(Ok(format!("{} is a window again", screen.name)));
                ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
            }
        }
        if ctx.input(|input| input.key_pressed(Key::Escape)) {
            let fullscreen = |index: &usize| setup.screens.get(*index).is_some_and(|screen| screen.display.is_some());
            let typed_on = TYPED_ON_SCREEN.load(std::sync::atomic::Ordering::Relaxed).checked_sub(1).filter(fullscreen);
            if let Some(screen) = typed_on.or_else(|| self.output_over_controls(ctx)).and_then(|index| setup.screens.get_mut(index))
                && screen.display.is_some()
                && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
            {
                (screen.display, screen.display_name) = (None, None);
                self.say(Ok(format!("{} is a window again", screen.name)));
            }
        }
        // Esc on a floating window that fills its display makes it a window again; its keys are typed
        // into this window (start.rs), so which one had them is asked of the last frame
        if let Some(focused) = self.floating.focused
            && let Some(float) = self.floating.open.iter_mut().find(|float| float.id_is(focused) && float.kept.full)
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            float.kept.full = false;
        }
        crate::lfo_editor::typed_here(ctx);
        // Esc cancels Learn even while a menu still counts as open: the one Map to control was picked
        // in may, and then every Esc went to closing menus first (user, 2026-12-03: 3-4 presses)
        if self.learning.is_some()
            && !ctx.text_edit_focused()
            && ctx.input(|input| input.key_pressed(Key::Escape) && input.modifiers.is_none())
        {
            self.cancel_learning();
            return;
        }
        if ctx.text_edit_focused() || crate::colour_picker::popup_open(ctx) {
            return;
        }
        let events: Vec<egui::Event> = ctx.input(|input| input.events.clone());
        for event in events {
            let egui::Event::Key { key, physical_key, pressed, repeat: false, modifiers } = event else { continue };
            // egui names a key by the character the layout gives it, so with Shift or Alt the number
            // row is "!" (Shift+1 on a PC) or "/" (Shift+7 on a German keyboard): name it by the
            // digit, so "Shift+Alt+1" and every Shift+digit mapping work on any layout
            let key = match physical_key {
                Some(digit_key) if (modifiers.shift || modifiers.alt) && digit(digit_key).is_some() => digit_key,
                _ => key,
            };
            // only a typed "?": Slash with Shift is "/" itself on a German keyboard
            if key == Key::Questionmark {
                if pressed {
                    self.keyboard = !self.keyboard;
                }
                continue;
            }
            if self.keyboard {
                if pressed && key == Key::Escape {
                    self.keyboard = false;
                }
                continue;
            }
            if pressed && key == Key::Escape && modifiers.is_none() && self.learning.is_some() {
                self.cancel_learning();
                continue;
            }
            if let Some(command) = command(key, modifiers) {
                if pressed {
                    self.command(command, show, setup);
                }
                continue;
            }
            if self.workspace == Workspace::Perform && modifiers.alt && !modifiers.shift && matches!(key, Key::ArrowUp | Key::ArrowDown) {
                if pressed && !show.layers.is_empty() {
                    self.act(crate::deck::Act::MoveLayer(self.selected, key == Key::ArrowUp), show);
                }
                continue;
            }
            let bare = !modifiers.shift && !modifiers.alt;
            if bare && self.owns(ctx, key) {
                continue;
            }
            if let Some(name) = source_name(key, modifiers) {
                let _ = self.feed.send(control::Event {
                    device: "Keyboard".into(),
                    ..control::Event::new(Source::Key(name), if pressed { 1.0 } else { 0.0 })
                });
            }
        }
    }

    /// Run an edit command. Commands of features not built yet do nothing.
    pub fn command(&mut self, command: Command, show: &mut engine::Show, _setup: &mut output::Setup) {
        // Patch and Output read ⌘Z and ⌘D themselves, for their own histories and their own picks
        let perform = self.workspace == Workspace::Perform;
        match command {
            Command::New => self.ask(crate::files::Ask::New, show),
            Command::Open => self.pick_show(show),
            Command::Save => self.ask_save(crate::edit::Save::Here),
            Command::SaveAs => self.ask_save(crate::edit::Save::As),
            // ⌘M in the 3D tab maps the value or eye under the pointer, else the picked row's first value
            Command::MapMode if self.workspace == Workspace::ThreeD && self.three.hovered.is_some() => {
                if let Some(target) = self.three.hovered {
                    self.map_to(target, show);
                }
            }
            Command::MapMode if self.workspace == Workspace::ThreeD && self.three.child.is_some() => self.three.map = self.three.child,
            Command::MapMode => self.map_mode = !self.map_mode,
            Command::Deck(index) => {
                if index < crate::structure::deck_names(show).len() {
                    self.act(crate::deck::Act::SwitchDeck(index), show);
                }
            }
            Command::AddLayer if perform => self.act(crate::deck::Act::AddLayer, show),
            Command::Group if perform => self.act(
                if self.also_selected.is_empty() {
                    crate::deck::Act::GroupWithBelow(self.selected)
                } else {
                    crate::deck::Act::GroupSelected
                },
                show,
            ),
            Command::Ungroup if perform => {
                if let Some(group) = show.layers.get(self.selected).and_then(|layer| layer.group) {
                    self.act(crate::deck::Act::Ungroup(group), show);
                }
            }
            // every layer, the selected one staying the anchor, as if ⌘-clicked one by one
            Command::SelectAll if perform && !show.layers.is_empty() => {
                self.also_selected = (0..show.layers.len()).filter(|layer| *layer != self.selected).collect();
                self.inspect = crate::view::Inspect::Layer;
            }
            Command::Duplicate if perform && self.clip_picked.is_none() => self.act(crate::deck::Act::DuplicateLayer(self.selected), show),
            Command::MediaManager => self.media_manager = !self.media_manager,
            Command::Settings => self.settings_open = !self.settings_open,
            // in Jam, Undo is Back: the look before the last pick comes in through the transition
            Command::Undo if perform && self.jam.on && !self.jam.trail.is_empty() => self.jam_back(show),
            Command::Redo if perform && self.jam.on && !self.jam.ahead.is_empty() => self.jam_forward(show),
            Command::Undo | Command::Redo if perform || self.workspace == Workspace::ThreeD => {
                self.perform_undo(show, command == Command::Redo)
            }
            Command::BypassNode if self.workspace == Workspace::ThreeD => self.three_toggle(show),
            // a picked row of the tree first, else the source
            Command::Duplicate if self.workspace == Workspace::ThreeD => self.three_duplicate(show),
            Command::Cut | Command::Copy | Command::Paste | Command::Duplicate if perform => self.clip_command(command, show),
            Command::Dice if perform && self.jam.on => self.jam_reroll(show),
            Command::Dice | Command::Mutate if perform => match self.clip_picked {
                Some(at) => self.dice_clip(show, at, command == Command::Mutate),
                None => self.refuse("Pick a clip first: click it in the deck"),
            },
            _ => {}
        }
    }

    pub(crate) fn perform_undo(&mut self, show: &mut engine::Show, redo: bool) {
        let mut kept = crate::edit::Saved::of(show);
        let stepped = self.edits.history.step(&mut kept, redo);
        if stepped {
            self.replace_show(show, kept.show().clone(), crate::edit::Cause::Undo);
        }
        self.say(Ok(match (stepped, redo) {
            (false, false) => "Nothing to undo",
            (false, true) => "Nothing to redo",
            (true, false) => "Undone",
            (true, true) => "Redone",
        }
        .into()));
    }

    /// ⌘X ⌘C ⌘V ⌘D on the picked clip.
    fn clip_command(&mut self, command: Command, show: &mut engine::Show) {
        use crate::clips;
        let Some(at) = self.clip_picked else { return self.refuse("Pick a clip first: click it in the deck") };
        match command {
            Command::Cut => self.clipboard = clips::clear(show, at),
            Command::Copy => self.clipboard = clips::clip(show, at).cloned(),
            Command::Paste => {
                if let Some(clip) = self.clipboard.clone() {
                    clips::put(show, at, clip);
                }
            }
            _ => match clips::duplicate(show, at) {
                Some(copy) => self.clip_picked = Some(copy),
                None => self.refuse("No empty slot on this layer to duplicate into"),
            },
        }
    }

    /// The keyboard overview on `?`: every key coloured by what it does now.
    pub fn keyboard_overview(&mut self, ctx: &egui::Context) {
        if !self.keyboard {
            return;
        }
        let window = ctx.content_rect().size();
        // 1280 at most (it was the window less 40, up to 1440: a band across the app, user 2026-11-22),
        // which keeps one-word captions ("Blackout") whole; the list still goes beside the keyboard from 1000
        let width = (window.x - 40.0).min(1280.0);
        let note = if width >= 700.0 { "? opens and closes it anywhere" } else { "" };
        // the strip and its cross stay outside the scroll, so a small window can always close it
        let shown = crate::dialog::Dialog::window("keyboard overview", "Keyboard").width(width).note(note).show(
            ctx,
            crate::dialog::Footer::<()>::new(),
            |ui| {
                // as tall as the contents were last frame, up to the window: inside the modal's area the
                // scroll area otherwise stayed at about 400 and cut the Info View and the ⌘ list off
                let most = window.y - 40.0 - 24.0;
                let id = egui::Id::unique("keyboard overview contents");
                let tall = ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(most);
                let contents = egui::ScrollArea::vertical()
                    .max_height(most)
                    .min_scrolled_height(tall.min(most))
                    .auto_shrink([false, true])
                    .show(ui, |ui| overview(ui, &self.mappings))
                    .content_size
                    .y;
                ui.data_mut(|data| data.insert_temp(id, contents));
            },
        );
        if shown.cancelled {
            self.keyboard = false;
        }
    }
}

/// What a key on the overview is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Live,
    User,
    Context,
    Free,
    Modifier,
    Overlap,
}

/// The keyboard of the Keys board: cap, width, the egui name it stands for ("" for a modifier).
pub(crate) const ROWS: [&[(&str, f32, &str)]; 5] = [
    &[
        ("Esc", 1.3, "Escape"),
        ("1", 1.0, "1"),
        ("2", 1.0, "2"),
        ("3", 1.0, "3"),
        ("4", 1.0, "4"),
        ("5", 1.0, "5"),
        ("6", 1.0, "6"),
        ("7", 1.0, "7"),
        ("8", 1.0, "8"),
        ("9", 1.0, "9"),
        ("0", 1.0, "0"),
        ("-", 1.0, "Minus"),
        ("=", 1.0, "Equals"),
        ("⌫", 1.6, "Backspace"),
    ],
    &[
        ("Tab", 1.6, "Tab"),
        ("Q", 1.0, "Q"),
        ("W", 1.0, "W"),
        ("E", 1.0, "E"),
        ("R", 1.0, "R"),
        ("T", 1.0, "T"),
        ("Y", 1.0, "Y"),
        ("U", 1.0, "U"),
        ("I", 1.0, "I"),
        ("O", 1.0, "O"),
        ("P", 1.0, "P"),
        ("[", 1.0, "OpenBracket"),
        ("]", 1.0, "CloseBracket"),
        ("\\", 1.3, "Backslash"),
    ],
    &[
        ("Caps", 1.9, ""),
        ("A", 1.0, "A"),
        ("S", 1.0, "S"),
        ("D", 1.0, "D"),
        ("F", 1.0, "F"),
        ("G", 1.0, "G"),
        ("H", 1.0, "H"),
        ("J", 1.0, "J"),
        ("K", 1.0, "K"),
        ("L", 1.0, "L"),
        (";", 1.0, "Semicolon"),
        ("'", 1.0, "Quote"),
        ("↵", 2.0, "Enter"),
    ],
    &[
        ("⇧", 2.4, ""),
        ("Z", 1.0, "Z"),
        ("X", 1.0, "X"),
        ("C", 1.0, "C"),
        ("V", 1.0, "V"),
        ("B", 1.0, "B"),
        ("N", 1.0, "N"),
        ("M", 1.0, "M"),
        (",", 1.0, "Comma"),
        (".", 1.0, "Period"),
        ("/", 1.0, "Slash"),
        ("⇧", 2.5, ""),
    ],
    &[
        ("fn", 1.0, ""),
        ("⌃", 1.0, ""),
        ("⌥", 1.0, ""),
        ("⌘", 1.3, ""),
        ("Space", 5.6, "Space"),
        ("⌘", 1.3, ""),
        ("⌥", 1.0, ""),
        ("←", 1.0, "Left"),
        ("↑", 1.0, "Up"),
        ("↓", 1.0, "Down"),
        ("→", 1.0, "Right"),
    ],
];

/// The overview keyboard's bottom row on a PC keyboard, in place of the Mac's (`ROWS`' last).
const PC_BOTTOM: &[(&str, f32, &str)] = &[
    ("Ctrl", 1.3, ""),
    ("Win", 1.0, ""),
    ("Alt", 1.3, ""),
    ("Space", 5.6, "Space"),
    ("Alt Gr", 1.3, ""),
    ("Ctrl", 1.3, ""),
    ("←", 1.0, "Left"),
    ("↑", 1.0, "Up"),
    ("↓", 1.0, "Down"),
    ("→", 1.0, "Right"),
];

/// The context caption on a key cap, from the Keys board.
fn cap_caption(name: &str) -> &'static str {
    match name {
        "Escape" => "Cancel, close",
        // a slot is cleared, everything else deleted (the verb rule in crates/ui/CLAUDE.md)
        "Backspace" => "Delete, clear",
        "Tab" => "Next control",
        "S" => "Snap (Output)",
        "F" => "Fit (Patch, Output)",
        "L" => "Tidy (Patch)",
        "Enter" => "Press focused",
        "Slash" => "Search",
        "Space" => "Press focused control",
        "Up" | "Down" | "Left" | "Right" => "Nudge",
        _ => "",
    }
}

/// What a key does now, and its caption: the targets of the mappings on it, else its context use.
fn classify(name: &str, mappings: &[Mapping], show_labels: impl Fn(&Mapping) -> String) -> (Kind, String) {
    if name.is_empty() {
        return (Kind::Modifier, String::new());
    }
    let on: Vec<&Mapping> = mappings.iter().filter(|m| m.source == Some(Source::Key(name.to_string()))).collect();
    let context = context_caption(name).is_some() || name == "Slash";
    let caption =
        if on.is_empty() { cap_caption(name).to_string() } else { on.iter().map(|m| show_labels(m)).collect::<Vec<_>>().join(", ") };
    let kind = match (on.is_empty(), context, on.iter().all(|m| m.builtin.is_some())) {
        (true, true, _) => Kind::Context,
        (true, false, _) => Kind::Free,
        (false, true, _) => Kind::Overlap,
        (false, false, true) => Kind::Live,
        (false, false, false) => Kind::User,
    };
    (kind, caption)
}

fn what(kind: Kind) -> &'static str {
    match kind {
        Kind::Live => "Live, built-in: works in every workspace. A row in the mapping table, so it can be changed or turned off.",
        Kind::User => "Live, your mapping: works in every workspace.",
        Kind::Context => "Context: goes to the focused canvas, field, control or open menu first. A mapping on it fires everywhere else.",
        Kind::Free => "Free: nothing uses it; map anything to it.",
        Kind::Modifier => "Modifier.",
        Kind::Overlap => "Overlap: your mapping fires, except where the focused canvas or control takes the key.",
    }
}

fn style(kind: Kind) -> (Color32, Color32, Option<Color32>) {
    const CONTEXT_KEY: Color32 = Color32::from_rgb(0x2c, 0x36, 0x44);
    const CONTEXT_TEXT: Color32 = Color32::from_rgb(0xdf, 0xe6, 0xee);
    match kind {
        Kind::Live => (on(), Color32::WHITE, None),
        Kind::User => (focus_band(), FG, Some(focus())),
        Kind::Context => (CONTEXT_KEY, CONTEXT_TEXT, None),
        Kind::Free => (PANEL, FAINT, Some(LINE_FAINT)),
        Kind::Modifier => (WELL, FAINT, None),
        Kind::Overlap => (CONTEXT_KEY, CONTEXT_TEXT, Some(ORANGE)),
    }
}

/// A key's caption in at most two lines, broken only between words: a word wider than the key
/// elides the caption to one line instead (the full text is the key's hover).
fn caption_job(ui: &Ui, caption: &str, colour: Color32, width: f32) -> egui::text::LayoutJob {
    let font = body(TYPE_CAPS);
    let widest = caption
        .split_whitespace()
        .map(|word| ui.painter().layout_no_wrap(word.to_string(), font.clone(), colour).size().x)
        .fold(0.0, f32::max);
    let mut job = egui::text::LayoutJob::simple(caption.to_string(), font, colour, width);
    let fits = widest <= width;
    job.wrap.max_rows = if fits { 2 } else { 1 };
    job.wrap.break_anywhere = !fits;
    job.wrap.overflow_character = Some('…');
    job
}

/// The width of the ⌘ list and rules beside the keyboard: its longest row, "Cut, Copy, Paste,
/// Duplicate" with its keys, still fits.
const LIST: f32 = 340.0;

/// The overview's contents: the keyboard and the Info View, the ⌘ list and rules beside it (under it when narrow).
fn overview(ui: &mut Ui, mappings: &[Mapping]) {
    let label = |mapping: &Mapping| mapping.target.short();
    let full = ui.available_width();
    // in a window under about 1040 the list goes under the keyboard, which keeps the whole width:
    // beside it the keys got too narrow for their captions
    let beside = full >= 1000.0;
    let layout = if beside { egui::Layout::left_to_right(egui::Align::Min) } else { egui::Layout::top_down(egui::Align::Min) };
    ui.with_layout(layout, |ui| {
        let left = if beside { full - LIST } else { full };
        ui.vertical(|ui| {
            ui.set_width(left);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 16)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 18.0;
                    for (kind, text) in [
                        (Kind::Live, "Live (built-in)"),
                        (Kind::User, "Live (your mapping)"),
                        (Kind::Context, "Context: belongs to whatever has focus"),
                        (Kind::Free, "Free"),
                        (Kind::Overlap, "Overlap: warned at Learn"),
                    ] {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                        let (fill, _, outline) = style(kind);
                        ui.painter().rect(rect, 0.0, fill, Stroke::new(1.0, outline.unwrap_or(Color32::TRANSPARENT)), StrokeKind::Inside);
                        ui.add_space(-12.0);
                        ui.label(egui::RichText::new(text).font(body(11.5)).color(DIM));
                    }
                });
                ui.add_space(14.0);
                let width = ui.available_width();
                let bottom = if cfg!(target_os = "macos") { ROWS[4] } else { PC_BOTTOM };
                let board = [ROWS[0], ROWS[1], ROWS[2], ROWS[3], bottom];
                // labelled as the active keyboard layout types (layout.rs), else the US board
                let rows = crate::layout::rows(&board).unwrap_or_else(|| {
                    board.iter().map(|row| row.iter().map(|(cap, w, name)| (cap.to_string(), *w, name.to_string())).collect()).collect()
                });
                for row in &rows {
                    let units: f32 = row.iter().map(|(_, w, _)| w).sum();
                    let unit = (width - 4.0 * (row.len() - 1) as f32) / units;
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 52.0), Sense::hover());
                    let mut x = rect.left();
                    for (cap, w, name) in row.iter() {
                        let (cap, w, name) = (cap.as_str(), w, name.as_str());
                        let key = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(unit * w, 52.0));
                        let (kind, caption) = classify(name, mappings, label);
                        let (fill, colour, outline) = style(kind);
                        ui.painter().rect(key, 0.0, fill, Stroke::new(1.0, outline.unwrap_or(Color32::TRANSPARENT)), StrokeKind::Inside);
                        let cap = os(cap);
                        ui.painter().text(key.min + Vec2::new(6.0, 5.0), Align2::LEFT_TOP, &*cap, mono_medium(12.0), colour);
                        let small = ui.painter().with_clip_rect(key.shrink(3.0));
                        let galley = small.layout_job(caption_job(ui, &caption, colour, key.width() - 12.0));
                        let y = key.bottom() - 5.0 - galley.size().y;
                        small.galley(Pos2::new(key.left() + 6.0, y), galley, colour);
                        info::over(ui, key, || {
                            Info::new(if caption.is_empty() { cap.to_string() } else { format!("{cap}: {caption}") }, what(kind))
                        });
                        x += unit * w + 4.0;
                    }
                    ui.add_space(4.0);
                }
                ui.add_space(10.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 96.0), Sense::hover());
                info::view(ui, rect);
            });
        });
        ui.vertical(|ui| {
            ui.set_width(if beside { LIST } else { full });
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                let list = |ui: &mut Ui, title: &str, rows: &[(&str, &str)]| {
                    crate::widgets::section(ui, title);
                    for (action, keys) in rows {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::hover());
                        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE_FAINT));
                        ui.painter().text(Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER, *action, body(12.0), DIM);
                        let galley = ui.painter().layout_no_wrap(os(keys).into_owned(), mono(10.5), FG);
                        let chip = Rect::from_min_size(
                            Pos2::new(rect.right() - galley.size().x - 10.0, rect.center().y - galley.size().y / 2.0 - 1.0),
                            galley.size() + Vec2::new(10.0, 2.0),
                        );
                        ui.painter().rect_filled(chip, 0.0, RAISED);
                        ui.painter().galley(chip.min + Vec2::new(5.0, 1.0), galley, FG);
                    }
                };
                list(ui, "Edit commands with ⌘ / Ctrl (fixed)", &EDIT);
                list(ui, "Live with ⌥ / ⇧ (built-in)", &MODS);
                // only what the legend and the list titles don't already say (user, 2026-11-22: five
                // bullets were too wordy); context keys are the legend's, ⌘ being fixed the list's title
                crate::widgets::section(ui, "Good to know");
                ui.spacing_mut().item_spacing.y = 6.0;
                for note in ["Change or turn off any live key in Control.", "Learn asks before it takes a key in use."] {
                    ui.label(egui::RichText::new(note).font(body(11.5)).color(DIM));
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_key_symbols_are_spelled_out_for_pc_keyboards() {
        for (mac, pc) in [
            ("⇧⌘Z", "Ctrl+Shift+Z"),
            ("⌘S", "Ctrl+S"),
            ("⌥⌘C ⌥⌘V", "Ctrl+Alt+C Ctrl+Alt+V"),
            ("⌘,", "Ctrl+,"),
            ("⌘1–9", "Ctrl+1–9"),
            ("⌥↑ ⌥↓", "Alt+↑ Alt+↓"),
            ("⇧ Esc", "Shift+Esc"),
            ("⇧↵", "Shift+↵"),
            ("⇧ Click", "Shift+Click"),
            ("⌥-drag copies", "Alt+drag copies"),
            ("⇧ fine", "Shift fine"),
            ("hold ⇧", "hold Shift"),
            ("⌫", "Backspace"),
            ("Edit commands with ⌘ / Ctrl", "Edit commands with Ctrl"),
            ("⌘Z brings it back.", "Ctrl+Z brings it back."),
            ("no keys here", "no keys here"),
        ] {
            assert_eq!(spelled(mac), pc, "{mac}");
        }
    }

    #[test]
    fn keys_are_named_with_their_modifiers_and_commands_are_not_sources() {
        assert_eq!(source_name(Key::B, Modifiers::NONE).as_deref(), Some("B"));
        assert_eq!(source_name(Key::Escape, Modifiers::SHIFT).as_deref(), Some("Shift+Escape"));
        assert_eq!(source_name(Key::Num1, Modifiers::SHIFT | Modifiers::ALT).as_deref(), Some("Shift+Alt+1"));
        assert_eq!(source_name(Key::S, Modifiers::COMMAND), None);
        assert_eq!(
            (mac_name("Shift+Escape"), mac_name("Alt+1"), mac_name("Down"), mac_name("B")),
            ("⇧ Esc".into(), "⌥1".into(), "↓".into(), "B".into())
        );
        assert_eq!(command(Key::S, Modifiers::COMMAND), Some(Command::Save));
        assert_eq!(command(Key::S, Modifiers::COMMAND | Modifiers::SHIFT), Some(Command::SaveAs));
        assert_eq!(command(Key::V, Modifiers::COMMAND | Modifiers::ALT), Some(Command::PasteWarp));
        assert_eq!(command(Key::Num3, Modifiers::COMMAND), Some(Command::Deck(2)));
        assert_eq!(
            (command(Key::Num0, Modifiers::COMMAND), command(Key::Q, Modifiers::COMMAND), command(Key::S, Modifiers::NONE)),
            (Some(Command::Zoom100), None, None)
        );
    }
}
