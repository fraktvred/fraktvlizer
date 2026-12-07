//! File › Settings… (⌘,), after the design canvas of 2026-11-16: a list of categories on the
//! left, one view per category on the right, and a search over every setting. The categories of
//! This computer edit `files::Settings` (settings.json in the settings folder, applied and written
//! the moment they change, the same for every show); those of This show edit show-wide fields of
//! the show file, so they travel with the show and ⌘S saves them. Hover help goes to the window's
//! own Info box, as the rest of the app's does.
mod about;
mod carry;
mod computer;
mod defaults;
pub(crate) mod kinect_page;
mod plugins;
mod show;

pub use computer::DIMMEST;

use crate::App;
use crate::deck::SIZES;
use crate::info::{self, Hint, Info};
use crate::menu;
use crate::style::*;
use crate::widgets::{Button, Value, picked_row, picker, reachable, segmented};
use eframe::egui::{self, Align2, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use engine::Show;

/// The width of every setting's control, right-aligned in its row.
const CONTROL_WIDTH: f32 = 280.0;
/// The Info box under the views when Settings › Info View is Always open (its smallest size; a
/// wider window gives it more width), and the most the card takes when it rises over the views.
pub(crate) const INFO_SIZE: Vec2 = Vec2::new(454.0, 112.0);
/// The category list's width.
const NAV_WIDTH: f32 = 184.0;
/// The height of a category's view with the Info View folded to one line (Always open takes its
/// box's height from it, so the window keeps one size): the tallest fits without scrolling, so the
/// window keeps one size from category to category (it scrolls only where the screen is shorter).
/// 465 since Theme came (2026-11-23); 555 since the Info View folds (2026-11-24): the list keeps
/// About in sight with Phone remote's page, and the views show what the 112-point box hid: the
/// category list's own height (509), so no taller (user, 2026-11-24: 640 left an empty band). 580 since
/// Kinect came (2026-12-04): one row more in the list; 605 with Plugins beside it.
const PANE_HEIGHT: f32 = 605.0;
const ROW_HEIGHT: f32 = 30.0;
/// The footer's room for Reset page and Done, right of the Info View.
const FOOTER_BUTTONS: f32 = 200.0;
/// The "changed from default" legend's dot and the space after it.
const DOT_ROOM: f32 = 10.0;
const FIND: &str = "settings find";
/// The Autopilot bar's Every choices (`autopilot/bar.rs` `EVERY_CHOICES`), named.
const EVERY_BARS: [(u32, &str); 4] = [(4, "4 bars"), (8, "8 bars"), (16, "16 bars"), (32, "32 bars")];

/// A page of the Settings window. Show and Playback belong to the show, the rest to this computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    General,
    Interface,
    Theme,
    Output,
    AudioTempo,
    Inputs,
    Kinect,
    Plugins,
    Phone,
    Jam,
    Autopilot,
    Capture,
    Agent,
    System,
    Show,
    Playback,
    About,
}

impl Category {
    pub const ALL: [Category; 17] = [
        Category::General,
        Category::Interface,
        Category::Theme,
        Category::Output,
        Category::AudioTempo,
        Category::Inputs,
        Category::Kinect,
        Category::Plugins,
        Category::Phone,
        Category::Jam,
        Category::Autopilot,
        Category::Capture,
        Category::Agent,
        Category::System,
        Category::Show,
        Category::Playback,
        Category::About,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Category::General => "General",
            Category::Interface => "Interface",
            Category::Theme => "Theme",
            Category::Output => "Output",
            Category::AudioTempo => "Audio & tempo",
            Category::Inputs => "Inputs",
            Category::Kinect => "Kinect",
            Category::Plugins => "Plugins",
            Category::Phone => "Phone remote",
            Category::Jam => "Jam",
            Category::Autopilot => "Autopilot",
            Category::Capture => "Capture",
            Category::Agent => "Agent",
            Category::System => "System",
            Category::Show => "Show",
            Category::Playback => "Playback",
            Category::About => "About",
        }
    }

    /// One line under the category's name, and its Info box text while nothing is pointed at.
    fn blurb(self) -> &'static str {
        match self {
            Category::General => "What opens, when it saves, and how changes land on a playing clip.",
            Category::Interface => "The control window only. Nothing here changes what the output shows.",
            Category::Theme => "The colour of what is on, picked and in focus. Warnings and errors keep theirs.",
            Category::Output => "How the output windows draw on this computer's displays and GPU.",
            Category::AudioTempo => "Where the bands listen, and how Tap and Auto find the tempo.",
            Category::Inputs => "Control and pictures coming in from other programs and devices.",
            Category::Kinect => "Azure Kinect depth cameras, and the model that finds people for the People switch.",
            Category::Plugins => "FFGL effects other people build, from the folders Resolume reads and your own.",
            Category::Phone => "Play Jam and the picked clip from a phone's browser on this Wi-Fi.",
            Category::Jam => "How Jam learns your taste, and how much it uses it.",
            Category::Autopilot => "What Autopilot takes from the music, how often it changes, and how Classic chooses.",
            Category::Capture => "How takes and stills are written. The frame is set in the Capture workspace.",
            Category::Agent => "The Agent asks Claude through Claude Code, signed in with your account.",
            Category::System => "What this computer has installed, and the files Fraktvlizer keeps here.",
            Category::Show => "The show's name and the picture every layer draws into.",
            Category::Playback => "How the show starts, launches and mixes, and the effects over everything.",
            Category::About => "What the app is, who made it, and who made the objects, fonts and programs that come with it.",
        }
    }

    /// More words a search finds the category's settings by, past their names and texts.
    fn words(self) -> &'static str {
        match self {
            Category::General => "startup start save quit undo",
            Category::Interface => "zoom scale ui window dark booth help hints",
            Category::Theme => "colour color look appearance violet purple blue cyan green magenta",
            Category::Output => "projector screen display hdr gpu vsync tearing latency",
            Category::AudioTempo => "bpm beat kick sound microphone",
            Category::Inputs => "midi osc controller camera webcam network",
            Category::Kinect => "azure depth infrared people person body model onnx download point cloud",
            Category::Plugins => "ffgl freeframe resolume effects folder bundle",
            Category::Phone => "phone companion remote qr pairing code wifi hotspot",
            Category::Jam => "taste tiles steer learn",
            Category::Autopilot => "phrase drop music order energy column auto bars",
            Category::Capture => "record recording video take still gif replay buffer export",
            Category::Agent => "claude ai chat",
            Category::System => "files folder video codec",
            Category::Show => "composition resolution size fps",
            Category::Playback => "crossfader effects tempo bpm quantize transition",
            Category::About => "version credits licence license authors",
        }
    }

    pub fn is_show(self) -> bool {
        matches!(self, Category::Show | Category::Playback)
    }

    /// The list's heading it is under: 0 this computer, 1 this show, 2 neither (About, last).
    fn group(self) -> u8 {
        match self {
            Category::About => 2,
            category if category.is_show() => 1,
            _ => 0,
        }
    }
}

impl App {
    /// The Settings window, while it is open.
    pub fn settings_window(&mut self, ctx: &egui::Context, show: &mut Show) {
        if !self.settings_open {
            return;
        }
        // Esc with a search typed clears the search first, then closes
        if !self.settings_find.is_empty() && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            self.settings_find.clear();
        }
        // never wider than the window: at its narrowest (480) a 600 floor cut off the category list
        let width = (ctx.content_rect().width() - 40.0).min(880.0);
        // anchored by its top, where the tallest window seen would sit centred: centred, the
        // category list jumped up and down when the screen made the views scroll
        let window = crate::dialog::Dialog::window("settings", "Settings").width(width).note("⌘, opens and closes it");
        let id = window.id();
        let tallest = ctx.data(|data| data.get_temp::<f32>(id)).unwrap_or(0.0);
        let top = ((ctx.content_rect().height() - tallest) / 2.0).max(16.0);
        let shown = window.area(egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, Vec2::new(0.0, top))).show(
            ctx,
            crate::dialog::Footer::<()>::new(),
            |ui| {
                self.settings_contents(ui, show);
                ui.min_rect().height() + 24.0
            },
        );
        let height = shown.inner;
        if height > tallest {
            ctx.data_mut(|data| data.insert_temp(id, height));
        }
        if shown.cancelled {
            self.settings_open = false;
        }
    }

    fn settings_contents(&mut self, ui: &mut Ui, show: &mut Show) {
        ui.spacing_mut().item_spacing.y = 0.0;
        // narrow, the category list becomes a picker over the views: beside them it left no room
        // for a row's name next to its 280-point control
        let narrow = ui.available_width() < 600.0;
        // folded into the footer beside Done, showing what is pointed at there: nothing rises over the
        // rows and nothing is cut (user, 2026-11-24); narrow, the box stays open, as on the stacked page
        let folded = !narrow && self.prefs.info_view == crate::files::InfoView::Rises;
        // as tall as the entry shown needs (user, 2026-11-24: no empty reserve); the views give it the
        // height, so the window, anchored by its top, keeps its size and the rows stay put
        let line_width = ui.available_width() - 40.0 - FOOTER_BUTTONS - 16.0;
        let (info_height, height) = if folded {
            let ctx = ui.ctx();
            let shown = info::line_height(ctx, &info::current(ctx), line_width).max(ROW);
            (shown, PANE_HEIGHT - (shown - ROW))
        } else {
            (INFO_SIZE.y, PANE_HEIGHT - (INFO_SIZE.y - ROW))
        };
        // the views scroll when the window is short (or the interface large), so Done and the Info box stay in view
        let room = ui.ctx().content_rect().height() - 108.0 - info_height;
        let (body, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height.min(room).max(160.0)), Sense::hover());
        let nav = if narrow {
            Rect::from_min_size(body.min, Vec2::new(body.width(), ROW + 16.0))
        } else {
            Rect::from_min_size(body.min, Vec2::new(NAV_WIDTH, body.height()))
        };
        let pane = if narrow { Rect::from_min_max(nav.left_bottom(), body.max) } else { Rect::from_min_max(nav.right_top(), body.max) };
        let words = search_words(&self.settings_find);
        let mut view = ui.new_child(
            egui::UiBuilder::new().max_rect(pane.shrink2(Vec2::new(20.0, 14.0))).layout(egui::Layout::top_down(egui::Align::Min)),
        );
        view.spacing_mut().item_spacing.y = 0.0;
        let counts = if words.is_empty() { None } else { Some(self.search_view(&mut view, show, &words)) };
        if counts.is_none() {
            self.category_view(&mut view, show);
        }
        self.settings_nav(ui, nav, counts.as_ref(), narrow);
        ui.painter().hline(ui.min_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, LINE));
        egui::Frame::new().inner_margin(egui::Margin { left: 20, right: 20, top: 12, bottom: 16 }).show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), info_height), Sense::hover());
            let buttons = Rect::from_min_max(Pos2::new(rect.right() - FOOTER_BUTTONS, rect.bottom() - ROW), rect.max);
            let info = Rect::from_min_max(rect.min, Pos2::new(buttons.left() - 16.0, rect.bottom()));
            if folded {
                info::line(ui, info, &info::current(ui.ctx()));
            } else {
                info::view(ui, info);
            }
            let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(buttons).layout(egui::Layout::right_to_left(egui::Align::Center)));
            bar.spacing_mut().item_spacing.x = 6.0;
            if Button::new("Done").width(72.0).show(&mut bar).clicked() {
                self.settings_open = false;
            }
            let category = self.settings_category;
            let changed = defaults::changed(category, &self.prefs).len();
            if words.is_empty() && !category.is_show() && changed > 0 {
                // a second press within a few seconds, as Forget: devices stay, but nothing undoes it
                let asked = Id::unique("reset page asked");
                let now = ui.input(|input| input.time);
                let armed =
                    ui.data(|data| data.get_temp::<(Category, f64)>(asked)).is_some_and(|(of, at)| of == category && now - at < 4.0);
                let label = if armed { format!("Sure? Reset {changed}") } else { "Reset page".into() };
                if Button::new(&label).danger().show(&mut bar).hint(ui, "set-reset").clicked() {
                    if armed {
                        let mut prefs = self.prefs.clone();
                        defaults::reset_page(&mut prefs, category);
                        self.set_prefs(ui.ctx(), prefs);
                        ui.data_mut(|data| data.remove::<(Category, f64)>(asked));
                    } else {
                        ui.data_mut(|data| data.insert_temp(asked, (category, now)));
                    }
                }
            }
        });
        // the Info View introduces the view until a setting is pointed at, not "point at any control"
        if info::current(ui.ctx()).title == "Info" {
            let intro = if words.is_empty() {
                let category = self.settings_category;
                // the blurb is under the view's title already
                Info::new(category.name(), "Point at a setting to see what it does.")
            } else {
                info::text("settings")
            };
            info::set(ui.ctx(), intro);
        }
    }

    /// The picked category: its name, how it is saved, a line on what it holds, then its settings.
    fn category_view(&mut self, ui: &mut Ui, show: &mut Show) {
        let category = self.settings_category;
        let (title, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
        let painter = ui.painter();
        let name = painter.text(title.left_center(), Align2::LEFT_CENTER, category.name(), semibold(TYPE_TITLE), FG);
        // where its settings are saved; About saves nothing
        let scope = match category.group() {
            1 => Some("This show, saved with the show file (⌘S)"),
            2 => None,
            _ => Some("This computer, saved as you change it"),
        };
        let mut right = title.right();
        if let Some(scope) = scope {
            let scope = painter.layout_no_wrap(crate::keys::os(scope).into(), body(11.0), MUTE);
            // what the rows' dots mean, where a row has one; it goes first where the line runs out of room
            let legend = painter.layout_no_wrap("changed from default".into(), body(11.0), MUTE);
            let legend_width = DOT_ROOM + legend.size().x;
            if !defaults::changed(category, &self.prefs).is_empty()
                && name.right() + 16.0 + scope.size().x + META_GAP + legend_width <= right
            {
                painter.circle_filled(Pos2::new(right - legend_width + 3.0, title.center().y), 3.0, focus());
                painter.galley(Pos2::new(right - legend.size().x, title.center().y - legend.size().y / 2.0), legend, MUTE);
                right -= legend_width + META_GAP;
            }
            painter.galley(Pos2::new(right - scope.size().x, title.center().y - scope.size().y / 2.0), scope, MUTE);
        }
        ui.add_space(2.0);
        ui.label(egui::RichText::new(category.blurb()).font(body(12.0)).color(MUTE));
        ui.add_space(4.0);
        scrolled(ui, category.name(), |ui| {
            let mut rows = Rows::new(category, Vec::new(), false, &self.prefs);
            self.category_rows(ui, show, &mut rows);
        });
    }

    /// Every category's settings that match `words`, under their category's name. Returns how
    /// many each category has, for the category list.
    fn search_view(&mut self, ui: &mut Ui, show: &mut Show, words: &[String]) -> [usize; Category::ALL.len()] {
        let (title, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
        let mut counts = [0; Category::ALL.len()];
        let mut open = None;
        scrolled(ui, "settings found", |ui| {
            // a category's extra words only when no setting is found by its own: with them, "hdr"
            // listed every Output row. Nothing was drawn by a pass that found nothing.
            for loose in [false, true] {
                for (index, category) in Category::ALL.into_iter().enumerate() {
                    let mut rows = Rows::new(category, words.to_vec(), loose, &self.prefs);
                    self.category_rows(ui, show, &mut rows);
                    counts[index] = rows.found;
                    open = open.or(rows.open);
                }
                if counts.iter().any(|count| *count > 0) {
                    break;
                }
            }
            if counts.iter().all(|count| *count == 0) {
                ui.add_space(14.0);
                let way_out = Some("Try a word for what it does: bpm, projector, midi.");
                crate::widgets::nothing_matches(ui, &self.settings_find, way_out);
            }
        });
        let total: usize = counts.iter().sum();
        let found = format!("{total} setting{}", if total == 1 { "" } else { "s" });
        ui.painter().text(
            title.left_center(),
            Align2::LEFT_CENTER,
            format!("\u{201c}{}\u{201d}", self.settings_find.trim()),
            semibold(TYPE_TITLE),
            FG,
        );
        ui.painter().text(title.right_center(), Align2::RIGHT_CENTER, found, body(11.0), MUTE);
        if let Some(category) = open {
            (self.settings_category, self.settings_find) = (category, String::new());
        }
        counts
    }

    /// The settings of `rows.category`, each row left out where a search does not match it.
    fn category_rows(&mut self, ui: &mut Ui, show: &mut Show, rows: &mut Rows) {
        let mut prefs = self.prefs.clone();
        match rows.category {
            Category::General => self.general_settings(ui, rows, &mut prefs),
            Category::Interface => self.interface_settings(ui, rows, &mut prefs),
            Category::Theme => computer::theme_settings(ui, rows, &mut prefs),
            Category::Output => self.output_settings(ui, rows, &mut prefs, show),
            Category::AudioTempo => self.audio_settings(ui, rows, &mut prefs),
            Category::Inputs => self.input_settings(ui, rows, &mut prefs),
            Category::Kinect => self.kinect_settings(ui, rows, &mut prefs),
            Category::Plugins => self.plugin_settings(ui, rows, &mut prefs),
            Category::Phone => self.phone_settings(ui, rows, &mut prefs),
            Category::Jam => self.jam_settings(ui, rows),
            Category::Autopilot => {
                autopilot_settings(ui, rows, &mut prefs.autopilot);
                self.autopilot_night_rows(ui, rows);
            }
            Category::Capture => computer::capture_settings(ui, rows, &mut prefs.capture),
            Category::Agent => self.agent_settings(ui, rows, &mut prefs),
            Category::System => self.system_settings(ui, rows, &mut prefs),
            Category::Show => self.show_settings(ui, rows, show),
            Category::Playback => self.playback_settings(ui, rows, show),
            Category::About => self.about_settings(ui, rows),
        }
        if let Some(hint) = rows.back.take() {
            defaults::reset(&mut prefs, &hint);
        }
        if prefs != self.prefs {
            self.set_prefs(ui.ctx(), prefs);
        }
    }

    /// The category list, with the search field over it. While searching (`counts`), each
    /// category shows how many of its settings match, and one with none is dimmed.
    fn settings_nav(&mut self, ui: &mut Ui, rect: Rect, counts: Option<&[usize; Category::ALL.len()]>, narrow: bool) {
        ui.painter().rect_filled(rect, 0.0, PANEL);
        if narrow {
            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
        } else {
            ui.painter().vline(rect.right() - 0.5, rect.y_range(), Stroke::new(1.0, LINE));
        }
        let layout = if narrow { egui::Layout::left_to_right(egui::Align::Center) } else { egui::Layout::top_down(egui::Align::Min) };
        let mut nav =
            ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, if narrow { 8.0 } else { 10.0 }))).layout(layout));
        nav.spacing_mut().item_spacing = Vec2::new(6.0, 1.0);
        let width = if narrow { (nav.available_width() - 6.0) / 2.0 } else { nav.available_width() };
        let search =
            crate::widgets::search_field(&mut nav, &mut self.settings_find, Id::unique(FIND), "Search", "⌘F", Vec2::new(width, ROW));
        let search = search.hint(&nav, "settings");
        if nav.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::F)) {
            search.request_focus();
        }
        if narrow {
            let mut picked = None;
            picker(&mut nav, "Category", self.settings_category.name(), width, |ui| {
                // scrolls where the window is short: the smallest window (480 × 400) cannot show every category
                let room = ui.ctx().content_rect().bottom() - ui.min_rect().top() - 16.0;
                egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
                    for (group, title) in [(0, "This computer"), (1, "This show"), (2, "Fraktvlizer")] {
                        menu::heading(ui, title);
                        for (index, category) in Category::ALL.into_iter().enumerate().filter(|(_, category)| category.group() == group) {
                            let count = counts.map_or(String::new(), |counts| counts[index].to_string());
                            if menu::choice(ui, category.name(), &count, counts.is_none() && category == self.settings_category) {
                                picked = Some(category);
                            }
                        }
                    }
                });
            });
            if let Some(category) = picked {
                (self.settings_category, self.settings_find) = (category, String::new());
            }
            return;
        }
        // the list scrolls on its own where the window is short; the search stays on top
        scrolled(&mut nav, "settings nav", |nav| {
            let width = nav.available_width();
            for (group, title, note) in [
                (0, "This computer", "Saved as you change them"),
                (1, "This show", "Saved with the show file"),
                (2, "Fraktvlizer", "Who made what comes with it"),
            ] {
                nav.add_space(12.0);
                nav.label(group_label(title));
                nav.label(egui::RichText::new(note).font(body(10.5)).color(MUTE));
                nav.add_space(5.0);
                for (index, category) in Category::ALL.into_iter().enumerate().filter(|(_, category)| category.group() == group) {
                    let count = counts.map(|counts| counts[index]);
                    let picked = count.is_none() && category == self.settings_category;
                    let (row, response) = nav.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
                    let painter = nav.painter();
                    if picked {
                        picked_row(painter, row);
                    } else if response.hovered() {
                        painter.rect_filled(row, 0.0, LINE_FAINT);
                    }
                    let colour = match count {
                        Some(0) => FAINT,
                        _ if picked => FG,
                        _ => DIM,
                    };
                    painter.text(Pos2::new(row.left() + 8.0, row.center().y), Align2::LEFT_CENTER, category.name(), body(12.0), colour);
                    if let Some(count) = count.filter(|count| *count > 0) {
                        painter.text(
                            Pos2::new(row.right() - 8.0, row.center().y),
                            Align2::RIGHT_CENTER,
                            count.to_string(),
                            mono(11.0),
                            focus(),
                        );
                    } else if count.is_none() && !defaults::changed(category, &self.prefs).is_empty() {
                        // a page with a setting not as Fraktvlizer comes, as its rows' dots
                        painter.circle_filled(Pos2::new(row.right() - 11.0, row.center().y), 3.0, focus());
                    }
                    reachable(nav, &response, || egui::WidgetInfo::selected(egui::Role::Button, true, picked, category.name()));
                    let response = response.hint_with(nav, || Info::new(category.name(), category.blurb()));
                    if response.clicked() {
                        (self.settings_category, self.settings_find) = (category, String::new());
                    }
                }
            }
        });
    }
}

/// A view or list that scrolls with its bar always shown, solid, a RAISED handle on a WELL track:
/// egui's floating bar is invisible at rest, so nothing said a page went on below (UI review,
/// 2026-11-24). Scroll areas inside keep the floating bar.
fn scrolled<R>(ui: &mut Ui, id_salt: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        // the bar is painted with these, the handle in `inactive.bg_fill`; the content gets egui's back
        let (scroll, inactive) = (ui.spacing().scroll, ui.visuals().widgets.inactive);
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        ui.visuals_mut().widgets.inactive.bg_fill = RAISED;
        let shown = egui::ScrollArea::vertical()
            .id_salt(id_salt)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                ui.spacing_mut().scroll = scroll;
                ui.visuals_mut().widgets.inactive = inactive;
                add(ui)
            });
        shown.inner
    })
    .inner
}

/// The words of a search, lower case; empty when nothing is typed.
fn search_words(find: &str) -> Vec<String> {
    find.split_whitespace().map(str::to_lowercase).collect()
}

/// Whether a setting is found by every word of a search, in its name, its Info text or its
/// category's name, and when `loose` also in its category's extra words.
fn found_by(words: &[String], category: Category, label: &str, hint: &str, loose: bool) -> bool {
    let text = info::text(hint);
    let extra = if loose { category.words() } else { "" };
    let all = format!("{label} {} {} {} {extra}", text.title, text.body, category.name()).to_lowercase();
    words.iter().all(|word| all.contains(word.as_str()))
}

/// The rows of one category as they are drawn: all of them, or while searching (`words`) only
/// those found, under the category's name.
struct Rows {
    category: Category,
    words: Vec<String>,
    /// The search also looks in the category's extra words (`Category::words`).
    loose: bool,
    /// How many rows the search found in this category.
    found: usize,
    /// The search's Open button of this category was pressed.
    open: Option<Category>,
    /// The rows whose setting is not its default (`defaults::changed`), by Info name: they get a dot.
    changed: Vec<&'static str>,
    /// The row whose dot was clicked, to go back to its default.
    back: Option<String>,
}

impl Rows {
    fn new(category: Category, words: Vec<String>, loose: bool, prefs: &crate::files::Settings) -> Rows {
        Rows { category, words, loose, found: 0, open: None, changed: defaults::changed(category, prefs), back: None }
    }

    /// A section name, as `widgets::group_heading` sets it; while searching the category's name stands in
    /// for all of them.
    fn heading(&mut self, ui: &mut Ui, text: &str) {
        if self.words.is_empty() {
            ui.add_space(14.0);
            ui.label(group_label(text));
            ui.add_space(4.0);
        }
    }

    /// A group's heading with a tag beside it (a Kinect's serial number), as `heading`.
    fn heading_tagged(&mut self, ui: &mut Ui, text: &str, tag: &str) {
        if self.words.is_empty() {
            ui.add_space(14.0);
            let response = ui.label(group_label(text));
            let at = Pos2::new(response.rect.right() + 8.0, response.rect.center().y);
            crate::widgets::tag(ui.painter(), at, Align2::LEFT_CENTER, tag);
            ui.add_space(4.0);
        }
    }

    /// One setting: its name on the left, its control right-aligned, the row feeding the Info box
    /// while the pointer is over it. While searching, drawn only where found.
    fn row(&mut self, ui: &mut Ui, label: &str, hint: &str, control: impl FnOnce(&mut Ui)) {
        // a row without a name (a status line under another) belongs to the row above
        let changed = !label.is_empty() && self.changed.contains(&hint);
        if !self.words.is_empty() {
            let by_change = changed && self.words == ["changed"];
            if label.is_empty() || !(by_change || found_by(&self.words, self.category, label, hint, self.loose)) {
                return;
            }
            if self.found == 0 {
                self.category_heading(ui);
            }
            self.found += 1;
        }
        if row(ui, label, hint, changed, control) {
            self.back = Some(hint.to_string());
        }
    }

    /// Over a category's results: its name, and a button that opens it.
    fn category_heading(&mut self, ui: &mut Ui) {
        ui.add_space(14.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::hover());
        // a group inside the page, so sentence case as `widgets::group_heading`
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, self.category.name(), medium(TYPE_GROUP), DIM);
        let place = Rect::from_min_max(Pos2::new(rect.right() - 160.0, rect.top()), rect.max);
        let mut bar = ui.new_child(
            egui::UiBuilder::new().id_salt(self.category.name()).max_rect(place).layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        if Button::new(&format!("Open {}", self.category.name())).quiet().show(&mut bar).clicked() {
            self.open = Some(self.category);
        }
        ui.add_space(2.0);
    }
}

/// The composition size picker: the usual sizes, then `screens` (a screen's name and its pixels),
/// which set the composition to match that screen. Shared with the Output workspace.
pub(crate) fn size_picker(ui: &mut Ui, show: &mut Show, label: &str, width: f32, screens: &[(String, (u32, u32))]) -> egui::Response {
    let current = (show.width, show.height);
    let size = SIZES
        .iter()
        .find(|(w, h, _)| (*w, *h) == current)
        .map(|(w, h, name)| (crate::widgets::size_label(*w, *h), name.to_string()))
        .or_else(|| screens.iter().find(|(_, at)| *at == current).map(|(name, (w, h))| (crate::widgets::size_label(*w, *h), name.clone())))
        .unwrap_or_else(|| (crate::widgets::size_label(show.width, show.height), "Custom".into()));
    let mut picked = None;
    let response = crate::widgets::picker_detailed(ui, label, (&size.0, &size.1), Vec2::new(width, ROW), true, |ui| {
        for (w, h, name) in SIZES {
            if menu::choice(ui, &crate::widgets::size_label(w, h), name, (w, h) == current) {
                picked = Some((w, h));
            }
        }
        for (name, (w, h)) in screens {
            if menu::choice(ui, &crate::widgets::size_label(*w, *h), &format!("Match {name}"), (*w, *h) == current) {
                picked = Some((*w, *h));
            }
        }
        menu::disabled(ui, "Custom…", "1 to 8192 a side", "Type the size in the *Width* and *Height* boxes.");
    });
    if let Some((w, h)) = picked {
        (show.width, show.height) = (w.clamp(1, engine::MAX_SIDE), h.clamp(1, engine::MAX_SIDE));
    }
    response
}

/// The composition's width and height as two number boxes side by side, `width` wide together.
pub(crate) fn size_fields(ui: &mut Ui, show: &mut Show, width: f32) -> [egui::Response; 2] {
    ui.spacing_mut().item_spacing.x = 5.0;
    [("Width", &mut show.width, 1920.0), ("Height", &mut show.height, 1080.0)].map(|(label, value, default)| {
        let mut typed = *value as f32;
        let response =
            Value::new(label, &mut typed, 1.0..=engine::MAX_SIDE as f32).default(default).integer().show(ui, (width - 5.0) / 2.0);
        *value = typed.round().clamp(1.0, engine::MAX_SIDE as f32) as u32;
        response
    })
}

/// One setting: its name on the left, its control right-aligned, the row feeding the Info box
/// while the pointer is over it. A `changed` one (not its default) has a dot left of its name;
/// returns whether the dot was clicked, to put the setting back.
fn row(ui: &mut Ui, label: &str, hint: &str, changed: bool, control: impl FnOnce(&mut Ui)) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::hover());
    let painter = ui.painter();
    if ui.rect_contains_pointer(rect) {
        painter.rect_filled(rect, 0.0, LINE_FAINT);
    }
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE_FAINT));
    painter.text(Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER, label, body(12.0), FG);
    let mut back = false;
    let mut on_dot = false;
    if changed {
        // in the pane's margin, so the names stay in line
        let dot = Rect::from_center_size(Pos2::new(rect.left() - 10.0, rect.center().y), Vec2::splat(14.0));
        let response = ui.interact(dot, ui.scope_id().with((label, "back")), Sense::click());
        ui.painter().circle_filled(dot.center(), if response.hovered() { 4.0 } else { 3.0 }, focus());
        reachable(ui, &response, || egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{label} back to default")));
        on_dot = response.hovered();
        back = response.hint(ui, "set-changed").clicked();
    }
    let place = Rect::from_min_size(Pos2::new(rect.right() - CONTROL_WIDTH, rect.center().y - ROW / 2.0), Vec2::new(CONTROL_WIDTH, ROW));
    // its own id per row: segmented controls name their parts by the scope and the option ("Off" is in two rows)
    let mut inside =
        ui.new_child(egui::UiBuilder::new().id_salt(label).max_rect(place).layout(egui::Layout::left_to_right(egui::Align::Center)));
    inside.spacing_mut().item_spacing.x = 8.0;
    control(&mut inside);
    // the row, not only its control: hovering the name explains it too
    if ui.rect_contains_pointer(rect) && !on_dot {
        info::set(ui.ctx(), info::text(hint));
    }
    back
}

/// A two-way setting as a segmented control: the second label means true.
/// Settings › Autopilot: what follows the music (moving one by hand in Jam turns it off; this turns
/// it back on) and Classic's Order.
fn autopilot_settings(ui: &mut Ui, rows: &mut Rows, prefs: &mut crate::autopilot::Prefs) {
    rows.row(ui, "Heat from the music", "set-auto-heat", |ui| pick(ui, &["Off", "On"], &mut prefs.heat_from_music));
    rows.row(ui, "Colour from the music", "set-auto-colour", |ui| pick(ui, &["Off", "On"], &mut prefs.colour_from_music));
    rows.row(ui, "Light from the music", "set-auto-light", |ui| pick(ui, &["Off", "On"], &mut prefs.light_from_music));
    rows.row(ui, "Time from the music", "set-auto-time", |ui| pick(ui, &["Off", "On"], &mut prefs.time_from_music));
    rows.row(ui, "Catch drops", "set-auto-catch", |ui| pick(ui, &["Off", "On"], &mut prefs.catch_drops));
    rows.row(ui, "Strobe on drops", "set-auto-strobe", |ui| pick(ui, &["Off", "On"], &mut prefs.strobe_drops));
    rows.row(ui, "Jam changes every", "set-auto-every-jam", |ui| choose(ui, &EVERY_BARS, &mut prefs.every_jam));
    rows.row(ui, "Classic changes every", "set-auto-every-classic", |ui| choose(ui, &EVERY_BARS, &mut prefs.every_classic));
    let orders: Vec<(crate::autopilot::Order, &str)> = crate::autopilot::Order::ALL.iter().map(|order| (*order, order.name())).collect();
    rows.row(ui, "Order in Classic", "set-auto-order", |ui| choose(ui, &orders, &mut prefs.order));
}

impl App {
    /// Under Settings › Autopilot: its last night in Jam from the log, and how much the user answered
    /// its picks (the "Your answers" panel of the canvas, as rows; 2026-11-24: 11 of 307 picks were
    /// answered, and every number Autopilot chooses by is tuned from those answers).
    fn autopilot_night_rows(&mut self, ui: &mut Ui, rows: &mut Rows) {
        let night = self.autopilot_night(ui.ctx());
        let text = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(egui::RichText::new(text).font(body(12.0)).color(DIM)).truncate());
        };
        let Some(Some(night)) = night else {
            let said = if night.is_none() { "Reading Jam\u{2019}s log\u{2026}" } else { "Autopilot has not played Jam here yet" };
            rows.row(ui, "Last night", "set-auto-night", |ui| text(ui, said));
            return;
        };
        let total = night.total();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64);
        let ago = match now.saturating_sub(night.last) / 60_000 {
            0..10 => "just now".to_string(),
            minutes @ 10..90 => format!("{minutes} min ago"),
            minutes => format!("{} h ago", (minutes + 30) / 60),
        };
        let hours = (night.last - night.first) as f64 / 3_600_000.0;
        let played = format!("{} picks over {hours:.1} h, the last {ago}", total.picks);
        rows.row(ui, "Last night", "set-auto-night", |ui| text(ui, &played));
        let parts: Vec<String> = [
            (total.up, "\u{2191}"),
            (total.down, "\u{2193}"),
            (total.misfit, "wrong vibe"),
            (total.back, "Back"),
            (total.replaced, "by hand"),
            (night.skips, "Skip"),
            (total.liked, "kept"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, what)| format!("{count} {what}"))
        .collect();
        let answered = match parts.is_empty() {
            true => format!("None of {}: rate with \u{2191} \u{2193}, skip with K", total.picks),
            false => format!("{} of {}: {}", total.answered, total.picks, parts.join(", ")),
        };
        rows.row(ui, "Your answers", "set-auto-answers", |ui| text(ui, &answered));
        let mut sections: Vec<(&String, usize)> = night.sections.iter().map(|(section, judged)| (section, judged.picks)).collect();
        sections.sort_by_key(|(_, picks)| std::cmp::Reverse(*picks));
        let read: Vec<String> =
            sections.iter().map(|(section, picks)| format!("{section} {}%", 100 * picks / total.picks.max(1))).collect();
        rows.row(ui, "Music it played to", "set-auto-read", |ui| text(ui, &read.join(", ")));
    }
}

fn pick(ui: &mut Ui, labels: &[&str; 2], value: &mut bool) {
    // Off or one thing is one switch, its lamp the state, so a lit "Off" can't happen; Off | On reads its state
    if labels[0] == "Off" {
        let text = match (labels[1], *value) {
            ("On", false) => "Off",
            (text, _) => text,
        };
        if crate::widgets::Button::new(text).toggle(*value).width(CONTROL_WIDTH).show(ui).clicked() {
            *value = !*value;
        }
        return;
    }
    if let Some(i) = segmented(ui, labels, *value as usize, Some(CONTROL_WIDTH)) {
        *value = i == 1;
    }
}

/// One of a few values as a segmented control; a value not among them (a hand-edited file) shows none picked.
fn choose<T: PartialEq + Copy>(ui: &mut Ui, choices: &[(T, &str)], value: &mut T) {
    let labels: Vec<&str> = choices.iter().map(|(_, label)| *label).collect();
    let at = choices.iter().position(|(choice, _)| *choice == *value).unwrap_or(usize::MAX);
    if let Some(i) = segmented(ui, &labels, at, Some(CONTROL_WIDTH)) {
        *value = choices[i].0;
    }
}

/// A light and a line of text.
fn status(ui: &mut Ui, text: &str, colour: egui::Color32) {
    let (dot, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
    ui.painter().circle_filled(dot.center(), 3.5, colour);
    let text_colour = if colour == RED || colour == ORANGE { colour } else { DIM };
    ui.add(egui::Label::new(egui::RichText::new(text).font(body(12.0)).color(text_colour)).truncate());
}

/// A light and a line of text on the left, filling the row up to `buttons` (a label, and whether it is risky and
/// red) at its right end, cut with "…" where they meet; which button was clicked, by place.
fn status_and_buttons(ui: &mut Ui, text: &str, colour: egui::Color32, buttons: &[(&str, bool)]) -> Option<usize> {
    let mut clicked = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        // right to left, so the last button first
        for (at, (label, risky)) in buttons.iter().enumerate().rev() {
            let button = Button::new(label);
            if if *risky { button.danger() } else { button }.show(ui).clicked() {
                clicked = Some(at);
            }
        }
        let rest = ui.available_rect_before_wrap();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rest).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            status(ui, text, colour)
        });
    });
    clicked
}

/// A count and what it counts (`3 shows`) as one line: the number in mono, the words in body, as
/// the Console sets numbers and words. `words` starts with its space.
fn counted(count: usize, words: &str, colour: egui::Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(&count.to_string(), 0.0, egui::TextFormat::simple(mono(12.0), colour));
    job.append(words, 0.0, egui::TextFormat::simple(body(12.0), colour));
    job
}

/// A status of several parts side by side, a space between them (`meta::Meta`).
fn status_parts(ui: &mut Ui, parts: &[String], colour: egui::Color32) {
    let (dot, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
    ui.painter().circle_filled(dot.center(), 3.5, colour);
    let text_colour = if colour == RED || colour == ORANGE { colour } else { DIM };
    let row = parts.iter().fold(crate::meta::Meta::new(), |row, part| row.value(None, part.clone(), body(12.0), text_colour));
    row.show(ui);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A search finds settings by what they do, not only by their names; a category's extra
    /// words only count where nothing is found without them (`loose`).
    #[test]
    fn search_finds_settings_by_what_they_do() {
        let words = search_words("  BPM ");
        assert!(found_by(&words, Category::AudioTempo, "Whole BPM", "set-auto-whole", false));
        assert!(!found_by(&words, Category::AudioTempo, "Range", "set-auto-range", false), "not by its category's words");
        assert!(found_by(&words, Category::AudioTempo, "Range", "set-auto-range", true), "unless nothing else is found");
        assert!(!found_by(&words, Category::Interface, "Interface size", "set-scale", true));
        assert!(found_by(&search_words("projector"), Category::Output, "HDR output", "set-hdr", false), "by its Info text");
        assert!(!found_by(&search_words("hdr"), Category::Output, "GPU", "set-gpu", false), "not every Output row");
        assert!(found_by(&search_words("pointer output"), Category::Output, "Pointer on outputs", "set-cursor", false), "every word");
        assert!(!found_by(&search_words("pointer midi"), Category::Output, "Pointer on outputs", "set-cursor", true));
        assert!(
            found_by(&search_words("autopilot"), Category::Autopilot, "Catch drops", "set-auto-catch", false),
            "by its category's name"
        );
    }
}
