//! The patch sheet: one row per light with what to dial in on the fixture, for the Lights tab's
//! table and its CSV / Copy.

use super::address;
use output::Rig;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct SheetRow {
    pub light: String,
    pub fixture: String,
    pub mode: String,
    pub universe: u16,
    pub address: String,
    pub shows: String,
    /// It shares channels with another light: its address says so and the dialog draws it red.
    pub clash: bool,
}

pub(super) const HEADER: [&str; 6] = ["Light", "Fixture", "Mode", "Universe", "Address", "Fixture shows"];

/// One row per light, by universe then address; lights on the same address keep their rig order.
pub(super) fn rows(rig: &Rig) -> Vec<SheetRow> {
    let clashing: Vec<usize> = rig.clashes().iter().flat_map(|c| c.fixtures).collect();
    let mut fixtures: Vec<_> = rig.fixtures.iter().enumerate().collect();
    fixtures.sort_by_key(|(_, f)| (f.universe, f.address));
    fixtures
        .into_iter()
        .map(|(index, f)| {
            let clash = clashing.contains(&index);
            let definition = rig.definitions.iter().find(|d| d.key == f.definition);
            let fixture = match definition {
                None => format!("Missing: {}", f.definition),
                Some(d) if d.maker.is_empty() => d.name.clone(),
                Some(d) => format!("{} {}", d.maker, d.name),
            };
            let mode = rig.mode_of(f).map_or(String::new(), |(_, m)| m.name.clone());
            let last = f.address + rig.footprint(f) - 1;
            let mut at = address(f.universe, f.address);
            if last > f.address {
                at += &format!("–{last:03}");
            }
            if clash {
                at += " clash";
            }
            let shows = format!("d{:03}", f.address);
            SheetRow { light: f.name.clone(), fixture, mode, universe: f.universe, address: at, shows, clash }
        })
        .collect()
}

pub(super) fn fields(row: &SheetRow) -> [String; 6] {
    [row.light.clone(), row.fixture.clone(), row.mode.clone(), row.universe.to_string(), row.address.clone(), row.shows.clone()]
}

/// RFC 4180: a field with a comma, quote or line break is quoted, its quotes doubled.
pub(super) fn csv(rows: &[SheetRow]) -> String {
    let quote = |field: &str| {
        if field.contains([',', '"', '\n', '\r']) { format!("\"{}\"", field.replace('"', "\"\"")) } else { field.to_string() }
    };
    let mut out = HEADER.join(",") + "\n";
    for row in rows {
        out += &fields(row).iter().map(|f| quote(f)).collect::<Vec<_>>().join(",");
        out += "\n";
    }
    out
}

/// Tab-separated for pasting into a spreadsheet; tabs and line breaks in names become spaces.
pub(super) fn text(rows: &[SheetRow]) -> String {
    let mut out = HEADER.join("\t") + "\n";
    for row in rows {
        out += &fields(row).iter().map(|f| f.replace(['\t', '\n', '\r'], " ")).collect::<Vec<_>>().join("\t");
        out += "\n";
    }
    out
}

/// Each column's share of the table's width, in the dialog and the PDF.
const WIDTHS: [f32; 6] = [0.2, 0.27, 0.11, 0.1, 0.16, 0.16];
/// The PDF's page (A4 portrait) and margins, in millimetres.
const PAGE: (f32, f32) = (210.0, 297.0);
const MARGIN: f32 = 15.0;
const PDF_ROW: f32 = 6.5;
/// The note under the table, in the dialog and the PDF.
const NOTE: &str = "Fixture shows: what to dial in on the light's display (d = DMX address).";

/// The sheet as an A4 portrait PDF for printing: the title (the output setup's file name), then the
/// table with its header on every page, words in Inter and addresses in Geist Mono, both embedded,
/// black on white. A cell too long for its column is cut with "…".
pub(super) fn pdf(rows: &[SheetRow], title: &str) -> Vec<u8> {
    use printpdf::{Color, Greyscale, Line, LinePoint, Mm, Op, ParsedFont, PdfDocument, PdfFontHandle, PdfPage, PdfSaveOptions, Point, Pt};
    let parse = |bytes| ParsedFont::from_bytes(bytes, 0, &mut Vec::new()).expect("the app's own fonts parse");
    let fonts = [parse(crate::style::INTER), parse(crate::style::INTER_MEDIUM), parse(crate::style::GEIST_MONO)];
    let (words, heading, numbers) = (0, 1, 2);
    let mut document = PdfDocument::new(title);
    let ids: Vec<_> = fonts.iter().map(|font| document.add_font(font)).collect();
    let grey = |percent| Color::Greyscale(Greyscale { percent, icc_profile: None });
    let width = PAGE.0 - 2.0 * MARGIN;
    // the title takes 16 mm, the footer 10; the header row is the first of each page's rows
    let top = PAGE.1 - MARGIN - 16.0;
    let per_page = ((top - MARGIN - 10.0) / PDF_ROW) as usize - 1;
    let chunks: Vec<&[SheetRow]> = if rows.is_empty() { vec![&[]] } else { rows.chunks(per_page).collect() };
    let count = chunks.len();
    let pages = chunks
        .into_iter()
        .enumerate()
        .map(|(page, chunk)| {
            let mut ops = Vec::new();
            let mut text = |font: usize, size: f32, x: f32, y: f32, shown: &str, colour: f32| {
                ops.extend([
                    Op::StartTextSection,
                    Op::SetFont { font: PdfFontHandle::External(ids[font].clone()), size: Pt(size) },
                    Op::SetFillColor { col: grey(colour) },
                    Op::SetTextCursor { pos: Point::new(Mm(x), Mm(y)) },
                    Op::ShowText { items: vec![printpdf::TextItem::Text(shown.to_string())] },
                    Op::EndTextSection,
                ]);
            };
            text(heading, 14.0, MARGIN, PAGE.1 - MARGIN - 6.0, &format!("Patch sheet · {title}"), 0.0);
            let mut line_y = Vec::new();
            let cells = std::iter::once((HEADER.map(|h| h.to_uppercase()), true)).chain(chunk.iter().map(|row| (fields(row), false)));
            for (n, (cells, head)) in cells.enumerate() {
                let y = top - n as f32 * PDF_ROW;
                let mut x = MARGIN;
                for (column, (cell, share)) in cells.iter().zip(WIDTHS).enumerate() {
                    let (font, size, colour) = match (head, column >= 3) {
                        (true, _) => (heading, 7.0, 0.45),
                        (false, true) => (numbers, 9.0, 0.0),
                        (false, false) => (words, 9.0, 0.0),
                    };
                    text(font, size, x, y + 2.0, &fit(&fonts[font], size, cell, width * share - 2.5), colour);
                    x += width * share;
                }
                line_y.push(y);
            }
            text(words, 8.0, MARGIN, MARGIN, NOTE, 0.45);
            let number = format!("{} of {count}", page + 1);
            let number_x = PAGE.0 - MARGIN - millimetres(&fonts[numbers], 8.0, &number);
            text(numbers, 8.0, number_x, MARGIN, &number, 0.45);
            ops.push(Op::SetOutlineThickness { pt: Pt(0.4) });
            for (n, y) in line_y.into_iter().enumerate() {
                ops.push(Op::SetOutlineColor { col: grey(if n == 0 { 0.0 } else { 0.8 }) });
                let point = |x: f32| LinePoint { p: Point::new(Mm(x), Mm(y)), bezier: false };
                ops.push(Op::DrawLine { line: Line { points: vec![point(MARGIN), point(PAGE.0 - MARGIN)], is_closed: false } });
            }
            PdfPage::new(Mm(PAGE.0), Mm(PAGE.1), ops)
        })
        .collect();
    document.with_pages(pages).save(&PdfSaveOptions::default(), &mut Vec::new())
}

/// How wide `text` is set in `font` at `size` points, in millimetres; a glyph the font lacks counts
/// as half an em.
fn millimetres(font: &printpdf::ParsedFont, size: f32, text: &str) -> f32 {
    let units: f32 = text
        .chars()
        .map(|c| font.lookup_glyph_index(c as u32).and_then(|g| font.get_glyph_width(g)).map_or(font.units_per_em as f32 / 2.0, f32::from))
        .sum();
    units / font.units_per_em.max(1) as f32 * size * 25.4 / 72.0
}

/// `text` cut with "…" so it fits `room` millimetres.
fn fit(font: &printpdf::ParsedFont, size: f32, text: &str, room: f32) -> String {
    if millimetres(font, size, text) <= room {
        return text.to_string();
    }
    let mut kept: String = text.to_string();
    while kept.pop().is_some() {
        let cut = format!("{}…", kept.trim_end());
        if millimetres(font, size, &cut) <= room {
            return cut;
        }
    }
    String::new()
}

impl super::Rigging {
    /// The patch sheet dialog, while open: the rows as a table, Copy (tab-separated, for a spreadsheet),
    /// Save CSV and Save PDF.
    pub(super) fn sheet_dialog(&mut self, ctx: &eframe::egui::Context, rig: &Rig, file: &str) {
        use crate::style::*;
        use eframe::egui::{self, Stroke, Vec2};
        if !self.sheet_open {
            return;
        }
        let sheet = rows(rig);
        let widths = WIDTHS;
        let mut footer = crate::dialog::Footer::new();
        footer.cancel("Close").button("Copy", "copy").hint("lights-copy").button("Save CSV", "csv").hint("lights-save-csv");
        footer.button("Save PDF", "pdf").hint("lights-save-pdf").note(NOTE, MUTE);
        // the Lights tab shows no Program monitor, so the scrim leaves nothing lit; the file name in its own case
        let shown = crate::dialog::Dialog::modal("patch sheet", "Patch sheet", &[])
            .note(file)
            .width(760.0f32.min(ctx.content_rect().width() - 40.0))
            .flush()
            .show(ctx, footer, |ui| {
                let width = ui.available_width() - 20.0;
                // `fonts` per column; cells end in "…" where they don't fit
                let line = |ui: &mut egui::Ui, cells: &[String], fonts: &dyn Fn(usize) -> egui::FontId, colour| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), egui::Sense::hover());
                    let mut x = rect.left() + 10.0;
                    for (column, (cell, share)) in cells.iter().zip(widths).enumerate() {
                        let job = egui::text::LayoutJob::simple_singleline(cell.clone(), fonts(column), colour);
                        let galley = ui.painter().layout_job(crate::widgets::one_line(job, (width * share - 6.0).max(0.0)));
                        ui.painter().galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, colour);
                        x += width * share;
                    }
                    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
                };
                line(ui, &HEADER.map(|h| h.to_uppercase()), &|_| semibold(TYPE_CAPS), MUTE);
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for row in &sheet {
                        let cells = fields(row);
                        // words in Inter, numbers in Geist Mono, as the PDF sets them
                        let fonts = |column: usize| if column < 3 { body(12.0) } else { mono(11.0) };
                        line(ui, &cells, &fonts, if row.clash { RED } else { DIM });
                    }
                });
            });
        let save = |kind: &str, ext: &str, bytes: Vec<u8>| {
            let path = rfd::FileDialog::new().add_filter(kind, &[ext]).set_file_name(format!("patch sheet.{ext}")).save_file()?;
            Some(match std::fs::write(&path, bytes) {
                Ok(()) => Ok(format!("Saved the patch sheet to {}", path.display())),
                Err(e) => Err(format!("Could not save {}: {e}", path.display())),
            })
        };
        // a file dialog cancelled says nothing
        let said = match shown.picked {
            Some("copy") => {
                ctx.copy_text(text(&sheet));
                Some(Ok("Copied the patch sheet".into()))
            }
            Some("csv") => save("CSV", "csv", csv(&sheet).into_bytes()),
            Some("pdf") => save("PDF", "pdf", pdf(&sheet, file)),
            _ => None,
        };
        if said.is_some() {
            self.said = said;
        }
        if shown.cancelled {
            self.sheet_open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use output::{Channel, Feature, Fixture, FixtureDef, Mode};

    fn rig() -> Rig {
        let channel = Channel { feature: Feature::Red, cell: 0, fine: false, home: 0, slots: Vec::new() };
        let definition = |key: &str, maker: &str, name: &str, channels: usize| FixtureDef {
            key: key.into(),
            maker: maker.into(),
            name: name.into(),
            modes: vec![Mode { name: format!("{channels}ch"), channels: vec![channel.clone(); channels] }],
            ..FixtureDef::default()
        };
        let fixture = |name: &str, definition: &str, mode: &str, universe, address| Fixture {
            name: name.into(),
            definition: definition.into(),
            mode: mode.into(),
            universe,
            address,
            ..Fixture::default()
        };
        Rig {
            definitions: vec![definition("acme/par", "Acme", "Par 7", 3), definition("bar", "", "Pixel bar", 16)],
            fixtures: vec![
                fixture("Bar", "bar", "16ch", 1, 80),
                fixture("Par, \"left\"", "acme/par", "3ch", 2, 1),
                fixture("Par A", "acme/par", "3ch", 1, 1),
                fixture("Gone", "old/thing", "8ch", 1, 1),
            ],
            ..Rig::default()
        }
    }

    #[test]
    fn rows_go_by_universe_then_address_ties_in_rig_order() {
        let names: Vec<_> = rows(&rig()).into_iter().map(|r| r.light).collect();
        assert_eq!(names, ["Par A", "Gone", "Bar", "Par, \"left\""]);
    }

    #[test]
    fn a_long_light_shows_its_range_and_what_to_dial_in() {
        let bar = rows(&rig()).into_iter().find(|r| r.light == "Bar").unwrap();
        assert_eq!(
            bar,
            SheetRow {
                light: "Bar".into(),
                fixture: "Pixel bar".into(),
                mode: "16ch".into(),
                universe: 1,
                address: "1.080–095".into(),
                shows: "d080".into(),
                clash: false,
            }
        );
        let par = rows(&rig()).into_iter().find(|r| r.light == "Par A").unwrap();
        assert_eq!((par.fixture.as_str(), par.address.as_str(), par.clash), ("Acme Par 7", "1.001–003 clash", true), "Gone sits on it");
    }

    #[test]
    fn a_missing_definition_says_so_and_takes_one_channel() {
        let gone = rows(&rig()).into_iter().find(|r| r.light == "Gone").unwrap();
        assert_eq!((gone.fixture.as_str(), gone.mode.as_str(), gone.address.as_str()), ("Missing: old/thing", "", "1.001 clash"));
    }

    #[test]
    fn csv_quotes_commas_and_doubles_quotes() {
        let csv = csv(&rows(&rig()));
        let lines: Vec<_> = csv.lines().collect();
        assert_eq!(lines[0], "Light,Fixture,Mode,Universe,Address,Fixture shows");
        assert_eq!(lines[4], "\"Par, \"\"left\"\"\",Acme Par 7,3ch,2,2.001–003,d001");
        assert!(csv.ends_with('\n') && !csv.contains('\r'));
    }

    /// The PDF is a PDF with the app's fonts embedded, one page per 36 rows; a long name is cut to its
    /// column. With FRAKTVLIZER_SHOT set it is written there as `patch-sheet.pdf` to look at.
    #[test]
    fn the_pdf_embeds_the_fonts_and_cuts_long_names() {
        let mut sheet = rows(&rig());
        sheet[0].light = "A very long light name that would run into the fixture column".into();
        let many: Vec<SheetRow> = sheet.iter().cycle().take(100).cloned().collect();
        let bytes = pdf(&many, "club.output.json");
        assert!(bytes.starts_with(b"%PDF"));
        let raw = String::from_utf8_lossy(&bytes);
        assert_eq!(raw.matches("/FontFile2").count(), 3, "Inter, Inter Medium and Geist Mono embedded");
        let inter = printpdf::ParsedFont::from_bytes(crate::style::INTER, 0, &mut Vec::new()).unwrap();
        let cut = fit(&inter, 9.0, &sheet[0].light, 30.0);
        assert!(cut.ends_with('…') && millimetres(&inter, 9.0, &cut) <= 30.0, "{cut}");
        assert_eq!(fit(&inter, 9.0, "Par A", 30.0), "Par A");
        if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
            std::fs::write(std::path::Path::new(&dir).join("patch-sheet.pdf"), bytes).unwrap();
        }
    }

    #[test]
    fn text_is_tab_separated_without_breaks_in_names() {
        let mut sheet = rows(&rig());
        sheet[0].light = "Par\tA\nfront".into();
        let text = text(&sheet);
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines[0], "Light\tFixture\tMode\tUniverse\tAddress\tFixture shows");
        assert_eq!(lines[1], "Par A front\tAcme Par 7\t3ch\t1\t1.001–003 clash\td001");
        assert_eq!(lines.len(), 5);
    }
}
