//! Ready layouts (lights desk Decided 13, D9): a known pad controller laid onto Play live in one step.
//! The note and CC numbers are from the vendors' programmer's references (Novation: "Launchpad Mini
//! [MK3]", "Launchpad X" and "Launchpad Pro [MK3] Programmer's reference manual"; Akai: "APC mini mk2
//! Communications Protocol v1.0", "APC40 Mk2 Communication Protocol v1.2", "APC40 Communications
//! Protocol rev 1"), read 2026-11-29. Untried on any device: the port names are matched loosely (the
//! documents name the interfaces, not the strings an OS shows), and which corner of the APC40s' grid is
//! Clip Launch 1 is not documented (the bottom row is taken as the first, as the APC mini mk2's is).
//! Everything else is MIDI learn.
use super::{DeskControl, LightsControl, Mapping, Target};
use control::Source;

/// A controller the app has a layout for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Launchpad Mini MK3, X and Pro MK3 in Programmer mode: one layout.
    Launchpad,
    ApcMini,
    Apc40Mk2,
    Apc40,
}

/// The pad rows from the top of a grid: Colour, Position, Beam, Moves, Chases, Hold.
const ROWS: usize = 6;

impl Layout {
    /// The layout a MIDI input's name calls for. Loose on purpose: the documents give the interface
    /// names ("LPMiniMK3 MIDI", "LPX MIDI", "LPProMK3 MIDI"), not the exact strings each OS lists.
    pub fn of(port: &str) -> Option<Layout> {
        let name = port.to_lowercase();
        if name.contains("daw") {
            // a Launchpad's DAW interface is not the one Programmer mode answers on
            return None;
        }
        if name.contains("launchpad")
            || name.contains("lpminimk3")
            || name.contains("lpx")
            || name.contains("lpppromk3")
            || name.contains("lppromk3")
        {
            Some(Layout::Launchpad)
        } else if name.contains("apc mini") || name.contains("apc_mini") {
            Some(Layout::ApcMini)
        } else if name.contains("apc40") && name.contains("mk") {
            Some(Layout::Apc40Mk2)
        } else if name.contains("apc40") {
            Some(Layout::Apc40)
        } else {
            None
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Layout::Launchpad => "Launchpad",
            Layout::ApcMini => "APC mini",
            Layout::Apc40Mk2 => "APC40 mk2",
            Layout::Apc40 => "APC40",
        }
    }

    /// What laying it on does, in one sentence (the question's body).
    pub fn says(self) -> &'static str {
        match self {
            Layout::Launchpad | Layout::ApcMini => "Top row picks groups, the next six are the pad rows, the bottom left releases all.",
            Layout::Apc40Mk2 | Layout::Apc40 => {
                "Its five rows are Colour to Chases; the scene buttons pick groups; the faders are group levels."
            }
        }
    }

    /// A SysEx to send it first: Launchpads into Programmer mode (Mini MK3, X, Pro MK3 each its own; all
    /// three are sent, a device ignores another's). The APCs start in Generic mode, which is the one wanted.
    pub fn wake(self) -> Vec<Vec<u8>> {
        match self {
            Layout::Launchpad => [0x0d, 0x0c, 0x0e].map(|device| vec![0xf0, 0x00, 0x20, 0x29, 0x02, device, 0x0e, 0x01, 0xf7]).to_vec(),
            _ => Vec::new(),
        }
    }

    /// Its mappings: (source, desk control). Pads by row and slot; shortcut: pad lights echo at full
    /// velocity, which is a palette colour on these devices (Launchpad 127, APC at its dimmest
    /// brightness on channel 1), not a colour per state.
    pub fn mappings(self) -> Vec<Mapping> {
        let note = |channel: u8, number: u8| Source::Note { channel, number };
        let cc = |channel: u8, number: u8| Source::Cc { channel, number };
        let mut out: Vec<(Source, DeskControl)> = Vec::new();
        match self {
            Layout::Launchpad | Layout::ApcMini => {
                // rows counted from the bottom: Launchpad notes 11 (bottom left) to 88 (top right),
                // APC mini mk2 notes 0 (bottom left) to 63 (top right)
                let at = |row: u8, col: u8| match self {
                    Layout::Launchpad => note(1, 10 * (row + 1) + col + 1),
                    _ => note(1, 8 * row + col),
                };
                // the top row picks groups: All, then groups 1 to 7
                out.push((at(7, 0), DeskControl::Reach(None)));
                out.extend((1..8).map(|col| (at(7, col), DeskControl::Reach(Some(col as usize - 1)))));
                for r in 0..ROWS {
                    let row = 6 - r as u8;
                    out.extend((0..8).map(|col| (at(row, col), DeskControl::Pad { row: r, slot: col as usize })));
                }
                out.push((at(0, 0), DeskControl::ReleaseAll));
                if self == Layout::ApcMini {
                    // faders 1 to 8 (CC 48 to 55) on the group levels, the ninth (CC 56) on Speed
                    out.extend((0..8).map(|f| (cc(1, 48 + f), DeskControl::Level(f as usize))));
                    out.push((cc(1, 56), DeskControl::Speed));
                }
            }
            Layout::Apc40Mk2 => {
                // Clip Launch 1 to 40 are notes 0 to 39, taken as rows of 8 from the bottom
                for r in 0..5 {
                    let row = 4 - r as u8;
                    out.extend((0..8).map(|col| (note(1, row * 8 + col), DeskControl::Pad { row: r, slot: col as usize })));
                }
                out.push((note(1, 0x52), DeskControl::Reach(None)));
                out.extend((1..5).map(|s| (note(1, 0x52 + s), DeskControl::Reach(Some(s as usize - 1)))));
                // track faders: CC 7 on channels 1 to 8; the master fader (CC 14) on Speed
                out.extend((0..8).map(|t| (cc(t + 1, 7), DeskControl::Level(t as usize))));
                out.push((cc(1, 14), DeskControl::Speed));
            }
            Layout::Apc40 => {
                // Clip Launch 1 to 5 are notes 0x35 to 0x39, the channel the track
                for r in 0..5u8 {
                    out.extend((0..8).map(|t| (note(t + 1, 0x35 + r), DeskControl::Pad { row: r as usize, slot: t as usize })));
                }
                out.push((note(1, 0x52), DeskControl::Reach(None)));
                out.extend((1..5).map(|s| (note(1, 0x52 + s), DeskControl::Reach(Some(s as usize - 1)))));
                out.extend((0..8).map(|t| (cc(t + 1, 7), DeskControl::Level(t as usize))));
                out.push((cc(1, 14), DeskControl::Speed));
            }
        }
        out.into_iter()
            .map(|(source, control)| Mapping {
                source: Some(source),
                target: Target::Lights(LightsControl::Desk(control.code())),
                builtin: None,
                range: [0.0, 1.0],
                invert: false,
                steps: None,
            })
            .collect()
    }
}

/// Whether every row of `layout` is in `mappings` (laid on before, and saved or still in this run).
pub fn laid_on(mappings: &[Mapping], layout: Layout) -> bool {
    layout.mappings().iter().all(|new| mappings.iter().any(|m| m.source == new.source && m.target == new.target))
}

/// Lay `layout` onto `mappings`: its sources leave whatever they were mapped to, then its rows join.
pub fn lay_on(mappings: &mut Vec<Mapping>, layout: Layout) -> usize {
    let new = layout.mappings();
    for mapping in mappings.iter_mut() {
        if mapping.source.as_ref().is_some_and(|s| new.iter().any(|n| n.source.as_ref() == Some(s))) {
            mapping.source = None;
        }
    }
    // rows left with no source by this and not built-in go; built-in rows stay, turned off
    mappings.retain(|m| m.source.is_some() || m.builtin.is_some());
    let count = new.len();
    mappings.extend(new);
    count
}

impl crate::App {
    /// Once a frame: a known controller plugged in, with pads in the rig, gets its one question unless it
    /// was answered Not now (EdgeCases board: never asked again for that controller) or its layout is in
    /// the mappings already. Lay it on is not remembered as an answer: its mappings are, once saved, so
    /// a layout lost unsaved (a quit, a crash) is offered again.
    pub(crate) fn layout_tend(&mut self) {
        // never a question over a show: Show mode waits until it is off
        let (no_pads, show_mode) = {
            let setup = engine::lock(&self.setup);
            (setup.rig.pads.is_empty(), setup.show_mode)
        };
        if self.layout_offer.is_some() || no_pads || show_mode {
            return;
        }
        let asked = &self.prefs.layouts_asked;
        let mappings = &self.mappings;
        self.layout_offer = self
            .midi_inputs
            .iter()
            .filter(|port| !asked.contains(port))
            .filter_map(|port| Some((port.clone(), Layout::of(port)?)))
            .find(|(_, layout)| !laid_on(mappings, *layout));
    }

    /// The question: "Launchpad found. Lay it onto the pads?" Not now, or Lay it on (the default).
    pub(crate) fn layout_dialog(&mut self, ctx: &eframe::egui::Context) {
        let Some((port, layout)) = self.layout_offer.clone() else { return };
        let mut footer = crate::dialog::Footer::new();
        footer.cancel("Not now").default("Lay it on", true);
        let title = format!("{} found", layout.name());
        // the mappings its notes and CCs have now, which laying it on takes away
        let new = layout.mappings();
        let replaced =
            self.mappings.iter().filter(|m| m.source.as_ref().is_some_and(|s| new.iter().any(|n| n.source.as_ref() == Some(s)))).count();
        let shown = crate::dialog::Dialog::modal("ready layout", &title, &self.lit).show(ctx, footer, |ui| {
            crate::dialog::says(ui, &format!("Lay it onto the pads? {}", layout.says()), "");
            if replaced > 0 {
                ui.add_space(6.0);
                let words = format!("It takes the place of {replaced} mapping{} on those notes.", if replaced == 1 { "" } else { "s" });
                ui.label(eframe::egui::RichText::new(words).font(crate::style::body(crate::style::TYPE_NOTE)).color(crate::style::ORANGE));
            }
        });
        let answer = if shown.cancelled { Some(false) } else { shown.picked };
        let Some(lay) = answer else { return };
        self.layout_offer = None;
        if !lay {
            self.prefs.layouts_asked.push(port.clone());
            self.save_settings();
        }
        if lay {
            let count = lay_on(&mut self.mappings, layout);
            for message in layout.wake() {
                self.echo.send_raw(&port, &message);
            }
            self.say(Ok(format!("Laid the {} onto the pads: {count} mappings. Save in Control › Mappings keeps them.", layout.name())));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_names_find_their_layouts() {
        assert_eq!(Layout::of("Launchpad Mini MK3 LPMiniMK3 MIDI"), Some(Layout::Launchpad));
        assert_eq!(Layout::of("LPMiniMK3 DAW"), None, "the DAW interface is not Programmer mode's");
        assert_eq!(Layout::of("LPX MIDI"), Some(Layout::Launchpad));
        assert_eq!(Layout::of("APC mini mk2 Control"), Some(Layout::ApcMini));
        assert_eq!(Layout::of("APC40 mkII"), Some(Layout::Apc40Mk2));
        assert_eq!(Layout::of("Akai APC40"), Some(Layout::Apc40));
        assert_eq!(Layout::of("MPD218 Port A"), None);
    }

    #[test]
    fn a_launchpad_lays_its_grid_onto_the_rows() {
        let mappings = Layout::Launchpad.mappings();
        let control = |number: u8| {
            mappings.iter().find(|m| m.source == Some(Source::Note { channel: 1, number })).map(|m| match m.target {
                Target::Lights(LightsControl::Desk(code)) => DeskControl::of(code).unwrap(),
                _ => panic!(),
            })
        };
        assert_eq!(control(81), Some(DeskControl::Reach(None)), "top left picks All");
        assert_eq!(control(71), Some(DeskControl::Pad { row: 0, slot: 0 }), "the row under it is Colour");
        assert_eq!(control(28), Some(DeskControl::Pad { row: 5, slot: 7 }), "Hold's last pad");
        assert_eq!(control(11), Some(DeskControl::ReleaseAll));
        let mut table = vec![Mapping { source: Some(Source::Note { channel: 1, number: 81 }), ..mappings[1].clone() }];
        assert_eq!(lay_on(&mut table, Layout::Launchpad), mappings.len());
        assert_eq!(table.len(), mappings.len(), "the source's old row went");
    }
}
