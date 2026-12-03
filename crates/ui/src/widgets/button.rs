//! The flat filled button: text, an icon or both, a key chip, the toggle's lamp.
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Flat,
    Quiet,
    Chip,
    Danger,
    /// A dialog's default answer, the one ↵ picks.
    Default,
}

/// A flat filled button: text, an icon, or both, with an optional key chip after the text.
pub struct Button<'a> {
    text: &'a str,
    icon: Option<Icon>,
    on: bool,
    look: Look,
    width: Option<f32>,
    height: f32,
    enabled: bool,
    key: Option<&'a str>,
    /// For screen readers, when the button shows only an icon.
    name: Option<&'a str>,
    /// A lone on/off switch: a lamp inside the left edge, lit when on.
    toggle: bool,
    /// Opens a menu: the picker chevron after the content, in the text's colour.
    menu: bool,
    /// The picked one of several (a deck tab): RAISED with the focus() edge under it.
    picked: bool,
    /// On lights ORANGE, not on(): switched on, the output is not the show.
    not_the_show: bool,
}

impl<'a> Button<'a> {
    pub fn new(text: &'a str) -> Self {
        Button {
            text,
            icon: None,
            on: false,
            look: Look::Flat,
            width: None,
            height: ROW,
            enabled: true,
            key: None,
            name: None,
            toggle: false,
            menu: false,
            picked: false,
            not_the_show: false,
        }
    }
    /// The picked one of several (a deck tab, a vibe): RAISED, FG text and the focus() edge along its
    /// bottom. Never on(), which means "on".
    pub fn picked(mut self, picked: bool) -> Self {
        self.picked = picked;
        self
    }
    /// A switch that makes the output differ from the show (Edit on output, Test pattern): on, it
    /// lights ORANGE with GROUND text and lamp instead of on().
    pub fn not_the_show(mut self) -> Self {
        self.not_the_show = true;
        self
    }
    /// A dialog's default answer (the one ↵ picks): a violet tint with FG text, its key chip on
    /// default_key(). Goes last among the answers.
    pub fn default(mut self) -> Self {
        self.look = Look::Default;
        self
    }
    /// A button that opens a menu (Add): the chevron is laid out with the content, so the pair stays
    /// centred and the button grows to fit it.
    pub fn menu(mut self) -> Self {
        self.menu = true;
        self
    }
    /// A lone on/off switch (Snap, Test pattern): `on` as usual, plus a 3 × 10 lamp inside the left
    /// edge, unlit when off, so an off switch doesn't read as a one-press action.
    pub fn toggle(mut self, on: bool) -> Self {
        self.on = on;
        self.toggle = true;
        self
    }
    /// A square button showing only `icon`, named `name` for screen readers.
    pub fn icon(icon: Icon, name: &'a str) -> Self {
        Button { icon: Some(icon), name: Some(name), width: Some(ROW), ..Button::new("") }
    }
    /// What a screen reader (and a test) calls it, where the text alone says too little ("+").
    pub fn named(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    /// No ground until hovered, mute text: "+ Add effect".
    pub fn quiet(mut self) -> Self {
        self.look = Look::Quiet;
        self
    }
    /// Orange with dark text: the output is not the show (BLACKOUT, TEST PATTERN).
    pub fn chip(mut self) -> Self {
        self.look = Look::Chip;
        self
    }
    /// Red text: destructive.
    pub fn danger(mut self) -> Self {
        self.look = Look::Danger;
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    /// 18 px square, for the B and S of a layer header.
    pub fn small(mut self) -> Self {
        self.height = 18.0;
        self.width = Some(self.width.unwrap_or(18.0).min(18.0));
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn key(mut self, key: &'a str) -> Self {
        self.key = Some(key);
        self
    }
    pub fn with_icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let font = if self.look == Look::Chip {
            semibold(12.0)
        } else {
            body(if self.height < ROW {
                10.0
            } else if self.height >= 30.0 {
                14.0
            } else {
                12.0
            })
        };
        let text = (!self.text.is_empty()).then(|| ui.painter().layout_no_wrap(self.text.to_string(), font.clone(), Color32::PLACEHOLDER));
        let key = self.key.map(|key| ui.painter().layout_no_wrap(crate::keys::os(key).into_owned(), key_font(), Color32::PLACEHOLDER));
        // a toggle is a row in a list of them, where a pill on every line would crowd
        let key_look = if self.toggle { KeyLook::Bare } else { KeyLook::Tint };
        let icon_width = if self.icon.is_some() { 12.0 } else { 0.0 };
        let gap = 6.0;
        // the toggle's lamp sits inside the left edge; the content moves right by this much
        let lamp_room = if self.toggle { 4.0 } else { 0.0 };
        let content = icon_width
            + text.as_ref().map_or(0.0, |galley| galley.size().x + if icon_width > 0.0 { gap } else { 0.0 })
            + key.as_ref().map_or(0.0, |galley| key_look.width(galley) + gap)
            + if self.menu { gap + 8.0 } else { 0.0 };
        let width = self.width.unwrap_or(content + lamp_room + if text.is_some() { 20.0 } else { 10.0 });
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, self.height), sense);
        let hot = self.enabled && (response.hovered() || response.has_focus());
        let pressed = self.enabled && response.is_pointer_button_down_on();
        let orange = self.on && self.not_the_show;
        let (fill, colour) = match (self.look, self.on, hot) {
            (Look::Chip, ..) => (ORANGE, GROUND),
            (_, true, _) if orange => (ORANGE, GROUND),
            (_, true, _) => (on(), Color32::WHITE),
            (Look::Danger, false, _) if pressed => (DANGER_PRESSED, RED),
            (_, false, _) if pressed => (PANEL, FG),
            (_, false, _) if self.picked => (RAISED, FG),
            (Look::Quiet, false, false) => (Color32::TRANSPARENT, MUTE),
            (Look::Quiet, false, true) => (CONTROL, FG),
            (Look::Danger, false, false) => (CONTROL, RED),
            (Look::Danger, false, true) => (DANGER_HOVER, RED),
            (Look::Default, false, false) => (default_tint(), FG),
            (Look::Default, false, true) => (default_tint().lerp_to_gamma(default_key(), 0.5), FG),
            (_, false, true) => (RAISED, FG),
            (_, false, false) => (CONTROL, DIM),
        };
        let fade = |colour: Color32| if self.enabled { colour } else { colour.gamma_multiply(0.4) };
        let painter = ui.painter();
        if self.picked && !self.on && !pressed {
            picked_tab(painter, rect);
        } else {
            painter.rect_filled(rect, 0.0, fade(fill));
        }
        if pressed && !self.on {
            // pressed sinks: a darker ground with a shadow line along its top
            painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, WELL));
        }
        let mut x = rect.center().x + lamp_room / 2.0 - content / 2.0;
        if self.toggle {
            // a pad's LED: unlit off, lit white on (user, 2026-11-21: chosen over a checkbox square). Never
            // faded: a disabled toggle that is on still shows its state
            let lamp = Rect::from_min_size(Pos2::new(rect.left() + 5.0, rect.center().y - 5.0), Vec2::new(3.0, 10.0));
            let lit = if orange { GROUND } else { Color32::WHITE };
            painter.rect_filled(lamp, 0.0, if self.on { lit } else { FAINT.gamma_multiply(0.55) });
        }
        if let Some(icon) = self.icon {
            icon.paint(painter, Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(12.0, rect.height())), fade(colour));
            x += icon_width + gap;
        }
        if let Some(galley) = text {
            let width = galley.size().x;
            painter.galley(Pos2::new(x, rect.center().y - galley.size().y / 2.0), galley, fade(colour));
            x += width + gap;
        }
        // laid out still, so a button keeps its width when Map mode comes
        if let Some(galley) = key.filter(|_| !key_hints_hidden(ui)) {
            x = key_look.paint(painter, galley, x, rect.center().y, fade(colour)) + gap;
        }
        if self.menu {
            Icon::Down.paint(painter, Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(8.0, rect.height())), fade(colour));
        }
        let name = self.name.unwrap_or(self.text).to_string();
        let on = self.on || self.picked;
        reachable(ui, &response, || {
            let mut info = WidgetInfo::labeled(Role::Button, self.enabled, &name);
            if on {
                info.selected = Some(true);
            }
            info
        });
        response
    }
}
