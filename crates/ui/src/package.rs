//! File › Package show…: the show and its media folder in one zip to hand to someone. The show goes in
//! as it is in the app, not as on the disk (unsaved changes, or a file saved before media paths were
//! written relative), its media paths relative (`media::with_paths_relative_to`), so it opens with them
//! wherever the zip is unpacked. Everything sits in one folder named after the show. The output setup
//! and mappings stay out: they belong to the venue and the controller, not the show.
use crate::App;
use crate::dialog::{Dialog, Footer};
use crate::info::Hint;
use crate::style::*;
use crate::widgets::Button;
use eframe::egui::{self, Align2, Pos2, Sense, Stroke, Ui, Vec2};
use engine::Show;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

/// What the dialog packs, picked by the user, and the media folder as listed when it opened.
pub struct Draft {
    pub show: bool,
    pub media: bool,
    /// The media folder's files, relative with `/`, and their sizes.
    pub files: Vec<(String, u64)>,
}

#[derive(Clone, Copy)]
enum Answer {
    Collect,
    Package,
}

/// A package being written on its own thread.
pub struct Run {
    pub to: PathBuf,
    pub total: u64,
    done: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<(), String>>,
}

/// What goes into a package, worked out in the frame and handed to the thread.
pub struct Contents {
    /// The folder every entry sits in.
    pub root: String,
    /// The show file's name and its JSON.
    pub show: Option<(String, Vec<u8>)>,
    /// The media folder on the disk and its files, relative with `/`.
    pub media: Option<(PathBuf, Vec<(String, u64)>)>,
    /// The three.js scenes the show plays from elsewhere, put in its media folder, where an open show's
    /// scenes are looked for (`plugins::scenes_beside`).
    pub scenes: Vec<(PathBuf, u64)>,
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Contents {
    pub fn size(&self) -> u64 {
        let show = self.show.as_ref().map_or(0, |(_, json)| json.len() as u64);
        let scenes: u64 = self.scenes.iter().map(|(_, size)| size).sum();
        show + scenes + self.media.as_ref().map_or(0, |(_, files)| files.iter().map(|(_, size)| size).sum())
    }
}

/// Every file below `dir`, relative with `/`, with its size, by name. Hidden files (`.DS_Store`) stay out.
pub fn files_below(dir: &Path) -> Vec<(String, u64)> {
    fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<(String, u64)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                if depth < 8 {
                    walk(&path, &format!("{prefix}{name}/"), depth + 1, out);
                }
            } else if let Ok(meta) = entry.metadata() {
                out.push((format!("{prefix}{name}"), meta.len()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", 0, &mut out);
    out.sort();
    out
}

/// Write `contents` as a zip at `to`, by way of a `.part` file renamed when whole, so a cancelled or
/// failed run leaves no half zip under the name asked for. Media go in stored: video and pictures are
/// compressed already. `done` counts the bytes written; `cancel` stops it between chunks.
pub fn write(to: &Path, contents: &Contents, done: &AtomicU64, cancel: &AtomicBool) -> Result<(), String> {
    let part = to.with_extension("zip.part");
    let written = write_zip(&part, contents, done, cancel);
    let finished = written.and_then(|()| std::fs::rename(&part, to).map_err(|e| e.to_string()));
    if finished.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    finished
}

fn write_zip(part: &Path, contents: &Contents, done: &AtomicU64, cancel: &AtomicBool) -> Result<(), String> {
    use zip::write::SimpleFileOptions;
    let file = std::fs::File::create(part).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let options =
        |size: u64| SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(size >= u32::MAX as u64);
    let root = &contents.root;
    if let Some((name, json)) = &contents.show {
        zip.start_file(format!("{root}/{name}"), options(json.len() as u64)).map_err(|e| e.to_string())?;
        zip.write_all(json).map_err(|e| e.to_string())?;
        done.fetch_add(json.len() as u64, Ordering::Relaxed);
    }
    let media = contents.media.iter().flat_map(|(dir, files)| {
        files.iter().map(|(relative, size)| {
            let path = relative.split('/').fold(dir.clone(), |path, part| path.join(part));
            (path, relative.clone(), *size)
        })
    });
    let scenes = contents.scenes.iter().map(|(path, size)| (path.clone(), file_name(path), *size));
    let mut buffer = vec![0u8; 1 << 20];
    for (path, relative, size) in media.chain(scenes) {
        let mut source = std::fs::File::open(&path).map_err(|e| format!("{relative}: {e}"))?;
        zip.start_file(format!("{root}/media/{relative}"), options(size)).map_err(|e| e.to_string())?;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            let read = source.read(&mut buffer).map_err(|e| format!("{relative}: {e}"))?;
            if read == 0 {
                break;
            }
            zip.write_all(&buffer[..read]).map_err(|e| e.to_string())?;
            done.fetch_add(read as u64, Ordering::Relaxed);
        }
    }
    let mut file = zip.finish().map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;
    file.get_ref().sync_all().map_err(|e| e.to_string())
}

/// The show's file name without its extension, for the zip and its folder.
fn stem(path: &Path) -> String {
    path.file_stem().map_or_else(|| "show".into(), |stem| stem.to_string_lossy().into_owned())
}

impl App {
    /// File › Package show…: lists the media folder once, as it is when the dialog opens.
    pub fn open_package(&mut self) {
        let files = files_below(&crate::media::media_dir(&self.path));
        self.package = Some(Draft { show: true, media: true, files });
    }

    /// The Package show dialog while it is open, then the run while it writes.
    pub fn package_window(&mut self, ctx: &egui::Context, show: &mut Show) {
        if self.packaging.is_some() {
            return self.package_running(ctx);
        }
        if self.package.is_none() {
            return;
        }
        let all = self.media_listed(show);
        let dir = crate::media::media_dir(&self.path);
        // used by a clip, but not in the media folder (or missing): those stay out of the package
        let outside =
            all.iter().filter(|media| !media.users.is_empty() && (media.missing || !Path::new(&media.path).starts_with(&dir))).count();
        let json = show_json(show, &self.path, self.bpm_now());
        let (scenes, scenes_missing) = crate::plugins::scenes_used(show, &engine::ffgl::found());
        let outside = outside + scenes_missing;
        let Some(draft) = &mut self.package else { return };
        // one of the same name in the media folder goes in with it: a zip holds a name once
        let elsewhere = |path: &PathBuf| !path.starts_with(&dir) && !draft.files.iter().any(|(name, _)| *name == file_name(path));
        let sized = |path: PathBuf| {
            let size = path.metadata().map_or(0, |meta| meta.len());
            (path, size)
        };
        let scenes: Vec<(PathBuf, u64)> = scenes.into_iter().filter(elsewhere).map(sized).collect();
        let listed: Vec<(String, u64)> =
            draft.files.iter().cloned().chain(scenes.iter().map(|(path, size)| (file_name(path), *size))).collect();
        let packs_media = draft.media && !listed.is_empty();
        let media_size: u64 = listed.iter().map(|(_, size)| size).sum();
        let total = if draft.show { json.len() as u64 } else { 0 } + if packs_media { media_size } else { 0 };
        let mut footer = Footer::new();
        footer.cancel("Cancel");
        if outside > 0 {
            footer.button("Collect into show folder", Answer::Collect).hint("more-collect");
        }
        footer.default("Package…", Answer::Package).enabled(draft.show || packs_media).hint("more-package-go");
        footer.note(format!("{} in all", crate::media::size_text(Some(total))), MUTE);
        let file_name = self.path.file_name().map_or_else(|| "show.json".into(), |name| name.to_string_lossy().into_owned());
        let shown = Dialog::modal("package show", "Package show", &self.lit).width(500.0).show(ctx, footer, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let size_row = |ui: &mut Ui, on: &mut bool, label: &str, hint: &'static str, detail: &str, size: u64, enabled: bool| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if Button::new(label).toggle(*on).width(140.0).enabled(enabled).show(ui).hint(ui, hint).clicked() {
                        *on = !*on;
                    }
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::hover());
                    let painter = ui.painter().with_clip_rect(rect);
                    painter.text(Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER, detail, body(TYPE_TEXT), DIM);
                    let size = crate::media::size_text(Some(size));
                    painter.text(Pos2::new(rect.right(), rect.center().y), Align2::RIGHT_CENTER, size, mono(TYPE_TAG), MUTE);
                });
            };
            size_row(ui, &mut draft.show, "Show file", "more-package-show", &file_name, json.len() as u64, true);
            let folder = if listed.is_empty() {
                "No media folder yet".to_string()
            } else {
                format!("media, {} file{}", listed.len(), if listed.len() == 1 { "" } else { "s" })
            };
            let mut on = packs_media;
            size_row(ui, &mut on, "Media folder", "more-package-media", &folder, media_size, !listed.is_empty());
            if on != packs_media {
                draft.media = on;
            }
            if packs_media {
                ui.add_space(2.0);
                egui::Frame::new().fill(WELL).stroke(Stroke::new(1.0, LINE)).inner_margin(egui::Margin::symmetric(7, 4)).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (name, size) in &listed {
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
                            let size = crate::media::size_text(Some(*size));
                            let size_width = ui.painter().layout_no_wrap(size.clone(), mono(TYPE_TAG), MUTE).size().x;
                            let name_room = egui::Rect::from_min_max(rect.min, Pos2::new(rect.right() - size_width - 10.0, rect.bottom()));
                            ui.painter().with_clip_rect(name_room).text(
                                Pos2::new(rect.left(), rect.center().y),
                                Align2::LEFT_CENTER,
                                name,
                                body(TYPE_NOTE),
                                DIM,
                            );
                            ui.painter().text(Pos2::new(rect.right(), rect.center().y), Align2::RIGHT_CENTER, size, mono(TYPE_TAG), MUTE);
                        }
                    });
                });
            }
            if outside > 0 {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let says = format!(
                        "{outside} file{} the show uses {} outside the media folder and won't go in.",
                        if outside == 1 { "" } else { "s" },
                        if outside == 1 { "is" } else { "are" }
                    );
                    ui.add(egui::Label::new(egui::RichText::new(says).font(body(TYPE_NOTE)).color(ORANGE)).wrap());
                });
            }
        });
        match shown.picked {
            _ if shown.cancelled => self.package = None,
            Some(Answer::Collect) => {
                self.collect(show, &all);
                if let Some(draft) = &mut self.package {
                    draft.files = files_below(&dir);
                    draft.media = true;
                }
            }
            Some(Answer::Package) => self.start_package(ctx, json, if packs_media { scenes } else { Vec::new() }),
            None => {}
        }
    }

    /// Ask where, then write the package on its own thread.
    fn start_package(&mut self, ctx: &egui::Context, json: Vec<u8>, scenes: Vec<(PathBuf, u64)>) {
        let Some(draft) = &self.package else { return };
        let root = stem(&self.path);
        let Some(to) = rfd::FileDialog::new().add_filter("Zip", &["zip"]).set_file_name(format!("{root}.zip")).save_file() else {
            return;
        };
        let file_name = self.path.file_name().map_or_else(|| "show.json".into(), |name| name.to_string_lossy().into_owned());
        let contents = Contents {
            root,
            show: draft.show.then_some((file_name, json)),
            media: draft.media.then(|| (crate::media::media_dir(&self.path), draft.files.clone())),
            scenes,
        };
        let (done, cancel) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        let (send, result) = mpsc::channel();
        let total = contents.size();
        let (thread_done, thread_cancel, thread_to, ctx) = (done.clone(), cancel.clone(), to.clone(), ctx.clone());
        let started = std::thread::Builder::new().name("package".into()).spawn(move || {
            // a panic hangs up the channel, which reads as a failed package
            let _ = send.send(write(&thread_to, &contents, &thread_done, &thread_cancel));
            ctx.request_repaint();
        });
        if let Err(e) = started {
            return self.say(Err(format!("Could not start packaging: {e}")));
        }
        engine::trail::note(format!("packaging into {}", to.display()));
        self.packaging = Some(Run { to, total, done, cancel, result });
        self.package = None;
    }

    /// The dialog while the package is written: how far, and Cancel.
    fn package_running(&mut self, ctx: &egui::Context) {
        let Some(run) = &self.packaging else { return };
        match run.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {}
            finished => {
                if let (Ok(Ok(())), Some(folder)) = (&finished, run.to.parent()) {
                    let (said, folder) = (format!("Packaged the show into {}", run.to.display()), folder.to_path_buf());
                    self.packaging = None;
                    return self.say_opening(Ok(said), crate::messages::Open::Folder(folder));
                }
                let said = match finished {
                    Ok(Ok(())) => Ok(format!("Packaged the show into {}", run.to.display())),
                    Ok(Err(_)) if run.cancel.load(Ordering::Relaxed) => Ok("Cancelled the package. No zip was left.".into()),
                    Ok(Err(e)) => Err(format!("Could not package the show: {e}")),
                    Err(_) => Err("Could not package the show: it stopped unexpectedly".into()),
                };
                self.packaging = None;
                return self.say(said);
            }
        }
        let done = run.done.load(Ordering::Relaxed);
        let mut footer = Footer::<()>::new();
        footer.cancel("Cancel");
        let shown = Dialog::modal("package show", "Package show", &self.lit).width(460.0).held().show(ctx, footer, |ui| {
            ui.label(egui::RichText::new(format!("Writing {}", run.to.display())).font(body(TYPE_TEXT)).color(DIM));
            ui.add_space(6.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
            ui.painter().rect_filled(rect, 0.0, WELL);
            let part = if run.total == 0 { 1.0 } else { (done as f32 / run.total as f32).clamp(0.0, 1.0) };
            ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * part, rect.height())), 0.0, focus());
            ui.add_space(4.0);
            let of = format!("{} of {}", crate::media::size_text(Some(done)), crate::media::size_text(Some(run.total)));
            ui.label(egui::RichText::new(of).font(mono(TYPE_TAG)).color(MUTE));
        });
        if shown.cancelled {
            run.cancel.store(true, Ordering::Relaxed);
        }
        // the thread counts on; one redraw a tenth of a second while the dialog shows how far
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

/// The show file as Save would write it now, its media paths relative to its folder.
fn show_json(show: &Show, path: &Path, bpm: f32) -> Vec<u8> {
    let written = crate::media::with_paths_relative_to(show, &crate::files::show_dir(path));
    serde_json::to_vec_pretty(&engine::ShowFile { bpm: Some(bpm), ..engine::ShowFile::from(&written) }).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A show and its media folder, nested folders too, come out of the zip under one folder, the show
    /// naming its media relative; a cancelled run leaves no file.
    #[test]
    fn a_package_holds_the_show_and_its_media_folder() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-package-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("club/media/model")).unwrap();
        std::fs::write(dir.join("club/media/loop.mov"), b"movie").unwrap();
        std::fs::write(dir.join("club/media/model/car.gltf"), b"gltf").unwrap();
        std::fs::write(dir.join("club/media/.DS_Store"), b"finder").unwrap();
        let scene = dir.join("Cubes.three.js");
        std::fs::write(&scene, b"scene").unwrap();
        let show_path = dir.join("club/club.json");
        let mut show = Show::demo();
        show.layers[0].clips[4] = Some(engine::Clip::video(&dir.join("club/media/loop.mov")));
        let files = files_below(&dir.join("club/media"));
        assert_eq!(files, vec![("loop.mov".to_string(), 5), ("model/car.gltf".to_string(), 4)]);
        let contents = Contents {
            root: "club".into(),
            show: Some(("club.json".into(), show_json(&show, &show_path, 128.0))),
            media: Some((dir.join("club/media"), files)),
            scenes: vec![(scene, 5)],
        };
        let to = dir.join("club.zip");
        let (done, cancel) = (AtomicU64::new(0), AtomicBool::new(false));
        write(&to, &contents, &done, &cancel).unwrap();
        assert_eq!(done.load(Ordering::Relaxed), contents.size());
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&to).unwrap()).unwrap();
        let mut names: Vec<String> = zip.file_names().map(|name| name.unwrap().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["club/club.json", "club/media/Cubes.three.js", "club/media/loop.mov", "club/media/model/car.gltf"]);
        let mut json = String::new();
        zip.by_name("club/club.json").unwrap().read_to_string(&mut json).unwrap();
        assert!(json.contains("\"media/loop.mov\""), "the show names its media relative");

        let cancelled = dir.join("cancelled.zip");
        cancel.store(true, Ordering::Relaxed);
        assert!(write(&cancelled, &contents, &done, &cancel).is_err());
        assert!(!cancelled.exists() && !cancelled.with_extension("zip.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
