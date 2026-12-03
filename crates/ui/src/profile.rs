//! `--profile out.txt`: where the time of a control-window frame goes. The app plays the first
//! column, runs `SECONDS` and writes the scopes of egui, eframe and this crate (`profiling::scope!`)
//! as a tree of milliseconds per frame, then exits. Needs the `profile` feature, which turns the
//! scopes on (they compile to nothing without it):
//!   cargo run --release -p fraktvlizer --features profile -- --profile out.txt
//! Keep the control window in front while it runs: the previews slow down without the focus.
use engine::Show;

/// Frames before playing starts (fonts laid out, a preview there) and before measuring does.
const PLAY_AT: u32 = 30;
const MEASURE_AT: u32 = 90;
#[cfg(feature = "profile")]
const SECONDS: f32 = 4.0;

#[cfg(not(feature = "profile"))]
pub fn start(_: std::path::PathBuf) {
    eprintln!("--profile needs the profile feature: cargo run --release -p fraktvlizer --features profile -- --profile out.txt");
}

/// Called once per control-window frame, `frame` counting them: plays, measures and, when done,
/// writes the report and exits. `output_fps` is each output window's frame rate, for the report. Does nothing unless `start` was called.
#[cfg(not(feature = "profile"))]
pub fn frame(_: u32, _: bool, _: &[f32], _: &mut Show) {
    let _ = (PLAY_AT, MEASURE_AT);
}

#[cfg(feature = "profile")]
struct Run {
    path: std::path::PathBuf,
    frames: puffin::GlobalFrameView,
    /// When measuring started, on the clock and in the process's CPU time; the control-window
    /// frames since and how many had the focus; puffin's frame index then.
    since: Option<(std::time::Instant, cpu_time::ProcessTime, u32, u32, u64)>,
}

#[cfg(feature = "profile")]
static RUN: std::sync::Mutex<Option<Run>> = std::sync::Mutex::new(None);

#[cfg(feature = "profile")]
pub fn start(path: std::path::PathBuf) {
    puffin::set_scopes_on(true);
    let frames = puffin::GlobalFrameView::default();
    frames.lock().set_max_recent(100_000);
    *engine::lock(&RUN) = Some(Run { path, frames, since: None });
}

#[cfg(feature = "profile")]
pub fn frame(frame: u32, focused: bool, output_fps: &[f32], show: &mut Show) {
    let mut run = engine::lock(&RUN);
    let Some(run) = run.as_mut() else { return };
    // Hands what was recorded to `frames`. wgpu does the same at every present, the output
    // windows' included, so a puffin frame is no control-window frame: times are divided by
    // the frames counted here instead.
    profiling::finish_frame!();
    if frame == PLAY_AT {
        for layer in &mut show.layers {
            layer.playing = layer.clips.first().is_some_and(Option::is_some).then_some(0);
        }
    }
    if frame == MEASURE_AT {
        let index = run.frames.lock().latest_frame().map_or(0, |frame| frame.frame_index());
        run.since = Some((std::time::Instant::now(), cpu_time::ProcessTime::now(), 0, 0, index));
    }
    let Some((since, cpu, count, with_focus, index)) = &mut run.since else { return };
    *count += 1;
    *with_focus += focused as u32;
    let seconds = since.elapsed().as_secs_f32();
    if seconds < SECONDS {
        return;
    }
    let view = run.frames.lock();
    let frames: Vec<_> =
        view.recent_frames().filter(|frame| frame.frame_index() > *index).filter_map(|frame| frame.unpacked().ok()).collect();
    let mut report = format!(
        "{count} control-window frames in {seconds:.1} s ({:.1} a \
            second), {with_focus} of them with the focus\noutput \
            windows: {output_fps:.0?} fps\nwhole process: {:.0} % of one \
            core\n\nms per control-window frame · times per frame · \
            scope\n",
        *count as f32 / seconds,
        cpu.elapsed().as_secs_f32() / seconds * 100.0,
    );
    let threads: std::collections::BTreeSet<_> = frames.iter().flat_map(|frame| frame.thread_streams.keys().cloned()).collect();
    for thread in threads {
        let Ok(scopes) = puffin::merge_scopes_for_thread(view.scope_collection(), &frames, &thread) else { continue };
        report += &format!("\nthread {}\n", if thread.name.is_empty() { "(unnamed)" } else { &thread.name });
        write_scopes(&mut report, view.scope_collection(), &scopes, *count as f32, 0);
    }
    std::fs::write(&run.path, report).expect("could not save the profile");
    std::process::exit(0);
}

/// The scopes worth 0.01 ms a frame or more, costliest first, children indented.
#[cfg(feature = "profile")]
fn write_scopes(report: &mut String, names: &puffin::ScopeCollection, scopes: &[puffin::MergeScope<'_>], frames: f32, depth: usize) {
    let mut scopes: Vec<_> = scopes.iter().collect();
    scopes.sort_by_key(|scope| std::cmp::Reverse(scope.total_duration_ns));
    for scope in scopes {
        let ms = scope.total_duration_ns as f32 / 1e6 / frames;
        if ms < 0.01 {
            continue;
        }
        let name = names.fetch_by_id(&scope.id).map_or("?".into(), |details| details.name().to_string());
        let data = if scope.data.is_empty() { String::new() } else { format!(" · {}", scope.data) };
        *report += &format!("{ms:7.3}  {:6.1}  {}{name}{data}\n", scope.num_pieces as f32 / frames, "  ".repeat(depth));
        write_scopes(report, names, &scope.children, frames, depth + 1);
    }
}
