//! Settings › About: which build this is, and who made what comes with it (user, 2026-11-20: the
//! bundled 3D objects are CC BY, credited here; `engine/models/CREDITS.md` says the same).
use super::Rows;
use crate::App;
use crate::style::*;
use crate::widgets::Button;
use eframe::egui::{self, Ui};

/// The bundled fonts' makers, as their OFL files beside them say (`crates/ui/fonts`), by `engine::FONTS` name.
const FONT_CREDITS: [(&str, &str); 14] = [
    ("Inter", "The Inter Project Authors"),
    ("Russo One", "Jovanny Lemonad"),
    ("Geist Mono", "The Geist Project Authors"),
    ("Anton", "The Anton Project Authors"),
    ("Archivo Black", "The Archivo Black Project Authors"),
    ("Playfair Display Black", "The Playfair Display Project Authors"),
    ("UnifrakturCook", "j. 'mach' wust"),
    ("Bebas Neue", "Dharma Type"),
    ("Orbitron Black", "The Orbitron Project Authors"),
    ("Unbounded Black", "The Unbounded Project Authors"),
    ("Monoton", "Vernon Adams"),
    ("Audiowide", "Brian J. Bonislawsky (Astigmatic)"),
    ("Syne ExtraBold", "The Syne Project Authors"),
    ("Press Start 2P", "The Press Start 2P Project Authors"),
];

/// A credit line, licence first (the row cuts its end off), and a button opening `source` in the browser.
fn credit(ui: &mut Ui, line: &str, source: &str) {
    if Button::new("Source").show(ui).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(source));
    }
    ui.add(egui::Label::new(egui::RichText::new(line).font(body(12.0)).color(MUTE)).truncate());
}

/// What the app is and who made it, over the version and the credits.
fn intro(ui: &mut Ui) {
    ui.add_space(10.0);
    ui.label(egui::RichText::new("Fraktvlizer").font(display(22.0)).color(FG));
    ui.add_space(6.0);
    let text = |ui: &mut Ui, words: &str| {
        ui.add(egui::Label::new(egui::RichText::new(words).font(body(12.0)).color(DIM)).wrap());
    };
    text(
        ui,
        "Live visuals for raves: as quick to play as a clip launcher, with a patch editor for building \
         your own looks, 3D, lights over DMX and an output stage for projectors and LED walls.",
    );
    ui.add_space(6.0);
    text(ui, "Made by Fraktvred, a rave collective, for its own nights and anyone else's.");
    ui.add_space(4.0);
    text(ui, "Free software under the GNU GPL, version 3 or later.");
    ui.add_space(8.0);
    if Button::new("fraktvred.com").show(ui).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab("https://fraktvred.com"));
    }
}

impl App {
    pub(super) fn about_settings(&mut self, ui: &mut Ui, rows: &mut Rows) {
        // the introduction is no setting, so a search leaves it out
        if rows.words.is_empty() {
            intro(ui);
        }
        rows.row(ui, "Version", "set-version", |ui| {
            let line = format!("Fraktvlizer {} ({})", env!("CARGO_PKG_VERSION"), env!("FRAKTVLIZER_COMMIT"));
            ui.label(egui::RichText::new(line).font(mono(12.0)).color(MUTE));
        });
        rows.heading(ui, "3D objects");
        for model in &engine::BUNDLED {
            let engine::Credit { title, author, licence, source } = model.credit;
            rows.row(ui, model.name, "set-credit", |ui| credit(ui, &format!("{licence} · \u{201c}{title}\u{201d} by {author}"), source));
        }
        rows.heading(ui, "Fonts");
        for (name, author) in FONT_CREDITS {
            rows.row(ui, name, "set-font-credit", |ui| {
                credit(ui, &format!("SIL Open Font License 1.1 · {author}"), "https://openfontlicense.org")
            });
        }
        rows.heading(ui, "Programs");
        rows.row(ui, "ffmpeg", "set-ffmpeg-credit", |ui| {
            credit(ui, "GPL · the FFmpeg developers, beside the app in releases", "https://ffmpeg.org/legal.html")
        });
        // the model is Apache-2.0 and ONNX Runtime MIT, linked into the binary: both ask for their notice
        rows.row(ui, "People finder", "set-people-credit", |ui| {
            credit(ui, "Apache-2.0 · RF-DETR-Seg by Roboflow, downloaded on first use", "https://github.com/roboflow/rf-detr")
        });
        rows.row(ui, "ONNX Runtime", "set-onnx-credit", |ui| {
            credit(ui, "MIT · © Microsoft Corporation, in the app", "https://github.com/microsoft/onnxruntime/blob/main/LICENSE")
        });
        // both in the macOS binary, for three.js scenes (`engine::ffgl`)
        if cfg!(target_os = "macos") {
            rows.row(ui, "three.js", "set-three-credit", |ui| {
                credit(ui, "MIT · © 2010-2024 three.js authors, in the app", "https://github.com/mrdoob/three.js/blob/r170/LICENSE")
            });
            rows.row(ui, "V8", "set-v8-credit", |ui| {
                credit(ui, "BSD-3 · © the V8 project authors, in the app", "https://github.com/v8/v8/blob/main/LICENSE")
            });
        }
        // Syphon's BSD licence asks binary releases to carry its notice (the macOS release bundles it)
        if cfg!(target_os = "macos") {
            rows.row(ui, "Syphon", "set-syphon-credit", |ui| {
                credit(
                    ui,
                    "BSD-3 · © bangnoise (Tom Butterworth) & vade (Anton Marini), Maxime Touroute & Philippe Chaurand",
                    "https://github.com/Syphon/Syphon-Framework/blob/master/License.txt",
                )
            });
        }
        // NDI's licence asks for its link and trademark in the About box
        rows.row(ui, "NDI®", "set-ndi-credit", |ui| {
            credit(ui, "Not bundled · NDI® is a registered trademark of Vizrt NDI AB", "https://ndi.video")
        });
    }
}

#[cfg(test)]
mod tests {
    /// Every bundled font has its credit here, and every bundled object its line in `CREDITS.md`
    /// with its author and licence: the page and the file say the same.
    #[test]
    fn every_bundled_thing_is_credited() {
        for font in engine::FONTS {
            assert!(super::FONT_CREDITS.iter().any(|(name, _)| *name == font), "{font} has no credit");
        }
        let file = include_str!("../../../engine/models/CREDITS.md");
        for model in &engine::BUNDLED {
            let line = file.lines().find(|line| line.starts_with(&format!("| {}.glb |", model.name)));
            let line = line.unwrap_or_else(|| panic!("{} is not in CREDITS.md", model.name));
            assert!(line.contains(model.credit.author) && line.contains(model.credit.source), "{}: {line}", model.name);
        }
    }
}
