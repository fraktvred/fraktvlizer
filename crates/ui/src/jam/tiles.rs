//! Jam in the app: the eight tiles and the live one, picks, drops, the bar's controls, Back and Forward.

use super::*;

mod drawing;

/// A tile's vibe at `at` (beside its key chip): its name on a chip as tall as the key's, coloured
/// hot to cool by energy so it reads across the room without reading the word: a Drop magenta, a
/// Build amber, Chill mint, a Breakdown deep blue. Kept clear of the accents' hues (on violet,
/// focus violet, warning orange, error red).
pub(crate) fn vibe_tag(painter: &egui::Painter, at: Pos2, vibe: Vibe) -> Rect {
    let (ground, ink) = vibe_colours(vibe);
    // the key chip's measure (`info::chip`): mono 10 with 5 a side and 1 above and below
    let galley = painter.layout_no_wrap(vibe.name().to_uppercase(), mono(10.0), ink);
    let chip = Rect::from_min_size(at, galley.size() + Vec2::new(10.0, 2.0));
    painter.rect_filled(chip, 0.0, ground);
    painter.galley(chip.min + Vec2::new(5.0, 1.0), galley, ink);
    chip
}

/// A vibe's chip colours, ground and ink (also Autopilot's section chip).
pub(crate) fn vibe_colours(vibe: Vibe) -> (Color32, Color32) {
    match vibe {
        Vibe::Drop => (Color32::from_rgb(0xff, 0x3f, 0xa4), GROUND),
        Vibe::Build => (Color32::from_rgb(0xf5, 0xc5, 0x42), GROUND),
        Vibe::Chill => (Color32::from_rgb(0x5f, 0xd8, 0xc0), GROUND),
        Vibe::Breakdown => (Color32::from_rgb(0x2f, 0x4f, 0xc8), FG),
    }
}

/// A small mono tag in a tile's top right corner.
pub(crate) fn tag(painter: &egui::Painter, tile: Rect, text: &str, colour: Color32) {
    let galley = painter.layout_no_wrap(text.to_string(), mono(TYPE_TAG), colour);
    let chip = Rect::from_min_size(Pos2::new(tile.right() - galley.size().x - 10.0, tile.top() + 4.0), galley.size() + Vec2::new(6.0, 0.0));
    painter.rect_filled(chip, 0.0, GROUND);
    painter.galley(chip.min + Vec2::new(3.0, 0.0), galley, colour);
}

/// Fresh draws a tile voted down chooses its replacement from (`App::jam_redraw`). A guess.
const REDRAWS: u64 = 4;

/// Of two draws of each tile (`variants_in`), which shows, by their `scores` (`Profile::steering`):
/// the better of a pair the likelier by how far its score leads (the logit the profile learnt), so
/// a tile it ranks lower still comes up; a pair scored even keeps the first. Each tile: whether the
/// second draw shows, and the chance the one shown had (logged, so steering can be judged later).
pub(crate) fn steer(scores: &[[f32; 2]], seed: u64) -> Vec<(bool, f32)> {
    let mut rng = Rng(seed.wrapping_mul(0xa076_1d64_78bd_642f) | 1);
    (scores.iter())
        .map(|[first, second]| {
            let roll = rng.next();
            if first == second {
                return (false, 1.0);
            }
            let second = 1.0 / (1.0 + (first - second).exp());
            if roll < second { (true, second) } else { (false, 1.0 - second) }
        })
        .collect()
}

/// How long after a round appears its tiles may still swap to the other draw (`App::jam_steer`):
/// both draws of all eight are measured in about 10 s at 0.6 s a look. A guess.
const SWAPS_FOR: std::time::Duration = std::time::Duration::from_secs(12);

/// A Reroll this soon after the one before goes on a run (`App::jam_reroll`). A guess: the user's
/// long runs went at a Reroll every 1.5 to 2.5 s.
const RUN_GAP: std::time::Duration = std::time::Duration::from_secs(8);
/// The Heat each Reroll of a run adds to its round, and the most it adds. Guesses. Every Reroll
/// is one, the first after a pick too: at 0.1 from the second on, the first show night's runs (1 to
/// 5 Rerolls a pick, 1.3 s apart) strayed by 0.2 at most, too little for the user (2026-11-22).
const RUN_HEAT: f32 = 0.15;
const RUN_MOST_HEAT: f32 = 0.45;
/// How many of the turned-down rounds' sources and effects a run leaves out: about three rounds'.
const RUN_NAMES: usize = 30;

/// Of a tile's fresh draws (`App::jam_redraw`) with their steering scores, the one best by its
/// score and `shown` (what its look adds, by place); the first of equals.
pub(crate) fn best_redraw<T: Clone>(fresh: &[(T, f32)], shown: impl Fn(usize) -> f32) -> Option<T> {
    let scored = fresh.iter().enumerate().map(|(at, (draw, known))| (known + shown(at), draw));
    // `min_by` keeps the first of equals
    scored.min_by(|(a, _), (b, _)| b.total_cmp(a)).map(|(_, draw)| draw.clone())
}

/// The draws a round shows: `chosen` (`steer`), but a tile `held` keeps what it showed (`was`).
pub(crate) fn swapped(was: Option<&[(bool, f32)]>, chosen: Vec<(bool, f32)>, held: impl Fn(usize) -> bool) -> Vec<(bool, f32)> {
    let Some(was) = was else { return chosen };
    chosen.into_iter().enumerate().map(|(tile, now)| if held(tile) { was.get(tile).copied().unwrap_or(now) } else { now }).collect()
}

/// A look made from nothing for an empty slot (user, 2026-12-18: Generate visual): a source Jam
/// could bring, then two rounds of Jam's tiles around it, one change each, so it gets a chain,
/// motion and colour by Jam's taste rules, with the user's Heat, mood and scheme. `homes` and
/// `room` are fresh (`Jam::homes` and `Jam::room` are taken only when Jam turns a round). Jam itself
/// is left alone: no round, no log line, nothing learnt.
pub(crate) fn generated(jam: &Jam, homes: &Homes, room: &Room, rng: &mut Rng) -> Clip {
    let sources: Vec<&str> = GENERATORS
        .iter()
        .filter(|def| {
            !PLAIN.contains(&def.name) && !TEXTURES.contains(&def.name) && !def.reads_depth() && !homes.refuses("source:", def.name)
        })
        .map(|def| def.name)
        .collect();
    let sources = room.keep(sources, &[]);
    let pick = (rng.next() * sources.len() as f32) as usize;
    let mut look = Clip::new(sources.get(pick).copied().unwrap_or(START));
    for _ in 0..2 {
        rng.next();
        let tiles = variants_in(homes, 0, &look, rng.0, jam.heat, jam.colour, jam.light, [false; 4], None, &jam.scheme, &[], room, &[]);
        let pick = (rng.next() * tiles.len() as f32) as usize;
        if let Some(tile) = tiles.into_iter().nth(pick) {
            look = tile.clip;
        }
    }
    without_strobe(&mut look);
    Clip { name: None, transition: None, ..look }
}

impl App {
    /// The look the tiles start from: what Jam's layer plays (`jam_start` when that is no
    /// generator clip).
    pub(crate) fn jam_base(&self, show: &Show) -> Clip {
        base(show, self.jam_layer(show)).cloned().unwrap_or_else(|| self.jam_start(show).0)
    }

    /// Where the tiles start on a layer that plays no generator clip, and from what, in words: the
    /// last look Jam worked from on it, else the newest favourite Jam can vary, else the armed
    /// generator. Never Solid or Gradient: an empty layer gave three flat white tiles of the armed
    /// Solid (2026-11-19), and Jam never offers them anyway.
    pub(crate) fn jam_start(&self, show: &Show) -> (Clip, &'static str) {
        let id = show.layers.get(self.jam_layer(show)).map(|layer| layer.id);
        if let Some((_, clip)) = self.jam.played.iter().find(|(layer, _)| Some(*layer) == id) {
            return (clip.clone(), "the last look Jam played on it");
        }
        if let Some(favourite) = self.favourites.iter().rev().find(|favourite| varies(&favourite.clip).is_some()) {
            return (Clip { name: None, ..favourite.clip.clone() }, "your newest favourite");
        }
        let armed = GENERATORS.get(self.armed).filter(|armed| !PLAIN.contains(&armed.name));
        match armed {
            Some(armed) => (Clip::new(armed.name), "the armed source"),
            None => (Clip::new(START), "a tunnel, since Solid and Gradient give Jam nothing to vary"),
        }
    }

    /// The eight tiles as shown: the variants of this seed, with what was dropped on them.
    pub fn jam_tiles(&self, show: &Show) -> Vec<Variant> {
        let jam = &self.jam;
        let draw = |draw| jam.variants(draw, &self.jam_base(show), jam.focus);
        let mut tiles = draw(0);
        if let Some((_, chosen)) = jam.steered.as_ref().filter(|(seed, _)| *seed == jam.seed)
            && chosen.iter().any(|(second, _)| *second)
        {
            for ((tile, other), (second, _)) in tiles.iter_mut().zip(draw(1)).zip(chosen) {
                if *second {
                    *tile = other;
                }
            }
        }
        let added = jam.added.iter().filter(|(seed, ..)| *seed == jam.seed).map(|(_, tile, variant)| (tile, variant));
        // a held tile stays the look it was, whatever plays now
        for (tile, variant) in added.chain(jam.held.iter().map(|(tile, variant)| (tile, variant))) {
            if let Some(slot) = tiles.get_mut(*tile) {
                *slot = variant.clone();
            }
        }
        tiles
    }

    /// Both draws of the round on offer (`variants_in`'s `draw` 0 and 1), as the rules make them.
    pub(crate) fn jam_draws(&self, show: &Show) -> [Vec<Variant>; 2] {
        let (jam, base) = (&self.jam, self.jam_base(show));
        [0, 1].map(|draw| jam.variants(draw, &base, jam.focus))
    }

    /// While Steer the tiles is on, the round on offer shows the draws `steer` chooses: by the
    /// profile once it steers (`Profile::steers`), and by what each draw shows (`Profile::shape`)
    /// once both are measured, so a new user's rounds go by the house taste. Chosen at once by the
    /// profile; for `SWAPS_FOR` after, a tile swaps to its other draw where the shape tips it, never
    /// the tile under the pointer, a pick waiting for its beat or Autopilot's plan. Both draws are
    /// measured (`log::Tile::look` is the shown one's), a tile's pair together, so swaps come early.
    pub(crate) fn jam_steer(&mut self, show: &Show) {
        let seed = self.jam.seed;
        let was = self.jam.steered.as_ref().filter(|(at, _)| *at == seed).map(|(_, chosen)| chosen.clone());
        let since = match (self.jam.steer_since.filter(|(at, _)| *at == seed), &was) {
            (Some((_, since)), _) => since,
            // a round brought back by Back or Forward stays as it was shown
            (None, Some(_)) => None,
            (None, None) => Some(std::time::Instant::now()),
        };
        self.jam.steer_since = Some((seed, since));
        let open = since.is_some_and(|since| since.elapsed() < SWAPS_FOR);
        let draws = (!self.taste.profile.off && (was.is_none() || open)).then(|| self.jam_draws(show));
        if let Some([first, second]) = &draws {
            if was.is_none() {
                self.jam.steer_scores.clear();
            }
            let base = self.jam_base(show);
            let (profile, heat) = (&self.taste.profile, self.jam.heat);
            // scored once per look (a Heat move mid-round brings new ones), measured or not
            for tile in first.iter().chain(second) {
                if !self.jam.steer_scores.iter().any(|(clip, _)| *clip == tile.clip) {
                    let score = if profile.steers() {
                        profile.steering(&features(&base, &tile.clip, Some(tile.kind), Some(tile.vibe), heat), &tile.clip)
                    } else {
                        0.0
                    };
                    self.jam.steer_scores.push((tile.clip.clone(), score));
                }
            }
            let kept = &self.jam.steer_scores;
            let own = |tile: &Variant| kept.iter().find(|(clip, _)| *clip == tile.clip).map_or(0.0, |(_, score)| *score);
            let (scores, both_dead): (Vec<[f32; 2]>, Vec<bool>) = {
                let previews = engine::lock(&self.preview);
                let look = |clip: &Clip| previews.looks.iter().find(|(had, _)| had == clip).map(|(_, look)| look);
                // a dead draw loses its toss as soon as it is measured, the other one measured or not
                let dead = |clip: &Clip| look(clip).map_or(0.0, shape::deadness);
                (first.iter().zip(second))
                    .map(|(a, b)| {
                        let shown =
                            look(&a.clip).zip(look(&b.clip)).map_or([0.0; 2], |(a, b)| [profile.shape.score(a), profile.shape.score(b)]);
                        let gone = [dead(&a.clip), dead(&b.clip)];
                        ([own(a) + shown[0] - gone[0], own(b) + shown[1] - gone[1]], gone.iter().all(|gone| *gone > 0.0))
                    })
                    .unzip()
            };
            let planned = match &self.autopilot.jam.plan {
                Some(crate::autopilot::Plan { what: crate::autopilot::Planned::Tile(plan), .. }) if plan.seed == seed => Some(plan.tile),
                _ => None,
            };
            let queued = self.jam.queued.as_ref().map(|(_, tile, ..)| *tile);
            let hovered = self.jam.hovered;
            let held = |tile: usize| [hovered, queued, planned].contains(&Some(tile));
            self.jam.steered = Some((seed, swapped(was.as_deref(), steer(&scores, seed), held)));
            // a tile with both draws dead gets fresh ones, one tile at a time, as a vote down's redraw does
            let changed = |tile: usize| self.jam.added.iter().any(|(round, other, _)| (*round, *other) == (seed, tile));
            let pinned = |tile: usize| held(tile) || self.jam.held.iter().any(|(other, _)| *other == tile);
            let dead = (0..both_dead.len()).find(|tile| both_dead[*tile] && !changed(*tile) && !pinned(*tile));
            if let Some(tile) = dead.filter(|_| self.jam.redraw.is_none()) {
                self.jam_redraw_dead(tile, show);
            }
        }
        let redraws = self.jam_reredraw();
        // the live look first: Autopilot judges each tile against it (`autopilot::jam::checks`)
        let live = show.layers.get(self.jam_layer(show)).and_then(|layer| layer.live()).cloned();
        let tiles = self.jam_tiles(show);
        // each tile's other draw beside it while it may still swap
        let others: Vec<Clip> = match (&draws, &self.jam.steered) {
            (Some([first, second]), Some((_, chosen))) => (first.iter().zip(second).zip(chosen))
                .map(|((first, second), (took, _))| if *took { first.clip.clone() } else { second.clip.clone() })
                .collect(),
            _ => Vec::new(),
        };
        let pairs = tiles.into_iter().enumerate().flat_map(|(at, tile)| std::iter::once(tile.clip).chain(others.get(at).cloned()));
        // and, last, the further draws Autopilot chooses among
        let extras = self.autopilot_to_measure(show);
        // a tile just redrawn by hand before the pairs: the user is looking at it
        // first, before Classic's clips (`autopilot_measure`), which wait while both Autopilots run
        let wanted = self.wanted.get_mut();
        let classic = std::mem::take(&mut wanted.measure);
        wanted.measure = live.into_iter().chain(redraws).chain(pairs).chain(extras).chain(classic).collect();
    }

    /// Steer the tiles by the profile, or leave them to the rules alone (the profile's Off); it learns either way.
    pub(crate) fn jam_toggle_steer(&mut self) {
        let profile = &mut self.taste.profile;
        profile.off = !profile.off;
        let said = if profile.off { "Jam's tiles are no longer chosen by your taste" } else { "Jam chooses the tiles by your taste" };
        self.say(Ok(format!("{said}, from the next round on.")));
        self.keep_taste();
    }

    /// Pick tile `tile` (0..8): at once with Launch off or `now` (⇧), else on the next beat or bar.
    pub fn jam_pick(&mut self, tile: usize, show: &mut Show, now: bool) {
        let Some(variant) = self.jam_tiles(show).into_iter().nth(tile) else {
            return;
        };
        self.jam_take(tile, variant.clip, variant.label, show, now);
    }

    /// Take a look from tile `tile` (the middle one is 8): at once with Launch off or `now`, else
    /// on the next beat or bar. The round is written now, as it is picked from: Heat, the mood or
    /// a lock may move before the beat and give other tiles.
    pub(crate) fn jam_take(&mut self, tile: usize, clip: Clip, label: String, show: &mut Show, now: bool) {
        // the user's own pick waiting on this tile: a second press calls it off (user, 2026-11-23), on
        // the laptop as on the phone; ⇧ still lands it at once, and Autopilot's plan is taken over
        let waiting =
            self.jam.queued.as_ref().is_some_and(|(at, queued, clip, ..)| *queued == tile && !self.autopilot_planned(*at, *queued, clip));
        if waiting && !now {
            return self.jam_control(crate::controls::JamControl::Unpick, 1.0, show);
        }
        let tiles = self.jam_round(show);
        let from = tiles.get(tile).filter(|variant| variant.clip == clip).map(|variant| (variant.kind, variant.vibe));
        // a pick by hand replaces whatever Autopilot planned
        self.autopilot_unplan(true, show);
        if now || show.launch == Launch::Off {
            return self.jam_land(show, tile, clip, &label, from, None);
        }
        self.jam.queued = Some((show.launch.start(self.beat_now()), tile, clip, label, from));
    }

    /// What a browser drag over a tile showing `look` would make of it: Some while one hovers
    /// (the tile shows as a drop target), and with true once it is let go. Anything Jam cannot
    /// take says so when dropped.
    pub(crate) fn jam_drop(&mut self, ui: &Ui, response: &egui::Response, rect: Rect, look: &Clip) -> Option<((Clip, String), bool)> {
        if let Some(drag) = response.dnd_release_payload::<Drag>() {
            let made = dropped(look, &drag);
            if matches!(&*drag, Drag::Effect(name) if name == super::STROBE) {
                self.refuse("Strobe is no part of a look: S, or Strobe in the Composition panel, blinks every output");
            } else if made.is_none() {
                self.refuse("Jam takes generators and effects from the browser");
            }
            return made.map(|made| (made, true));
        }
        let made = response.dnd_hover_payload::<Drag>().and_then(|drag| dropped(look, &drag))?;
        ui.painter().rect_filled(rect, 0.0, focus_band());
        dashed(ui, rect.shrink(0.5));
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, &made.1, medium(12.0), FG);
        Some((made, false))
    }

    /// Land the picked look whose beat has come.
    pub fn jam_due(&mut self, ctx: &egui::Context, show: &mut Show) {
        self.jam_due_at(show, self.beat_now());
        if self.jam.queued.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    /// Land the queued look if `beat` has reached its beat: Autopilot's plan as an auto pick, else the user's.
    pub(crate) fn jam_due_at(&mut self, show: &mut Show, beat: f64) {
        if self.jam.queued.as_ref().is_none_or(|(at, ..)| *at > beat) {
            return;
        }
        if let Some((at, tile, clip, label, from)) = self.jam.queued.take() {
            let auto = self.autopilot.jam.plan.clone().filter(|_| self.autopilot_planned(at, tile, &clip));
            self.jam_land(show, tile, clip, &label, from, auto);
        }
    }

    /// Land the look of tile `tile` (the middle one is 8), taken by `jam_take`, which wrote the round.
    /// `auto` is Autopilot's plan when the look is its pick: logged as `Auto`, never as the user's choice.
    fn jam_land(&mut self, show: &mut Show, tile: usize, clip: Clip, label: &str, from: Offered, auto: Option<crate::autopilot::Plan>) {
        // a look landing now goes before one still waiting for its beat, which would land over it
        self.jam.queued = None;
        let section = auto.as_ref().map_or_else(|| self.autopilot.section(), |plan| plan.section);
        self.autopilot_time(show, section);
        let layer = self.jam_layer(show);
        let before = base(show, layer).cloned();
        let name = show.layers.get(layer).map(|layer| layer.name.clone()).unwrap_or_default();
        // as `land` puts it there: without a Transition of its own
        let after = Clip { transition: None, ..clip.clone() };
        let changed = features(&self.jam_base(show), &clip, from.map(|(kind, _)| kind), from.map(|(_, vibe)| vibe), self.jam.heat);
        let picked = match &auto {
            Some(plan) => self.autopilot_logged(plan, tile, label, changed, after.clone()),
            None => {
                log::Event::Pick { seed: self.jam.seed, tile, label: label.into(), features: changed, clip: Some(Box::new(after.clone())) }
            }
        };
        // what the look was and became, for Autopilot's drift guard
        let landed = (before.clone(), after.clone());
        match land(show, layer, clip, &self.signals()) {
            Ok(()) => {
                self.jam_log(picked);
                let jam = &self.jam;
                self.jam.last = before.clone().map(|before| crate::favourites::Pick {
                    before,
                    after: Some(after),
                    change: label.into(),
                    heat: jam.heat,
                    colour: jam.colour,
                    light: jam.light,
                });
                // a new way on: what Back left is no longer ahead, and a held tile that was picked is let go
                if let Some(before) = before.clone() {
                    let been = self.jam.been(before);
                    self.jam.leave(been);
                }
                self.jam.held.retain(|(held, _)| *held != tile);
                let room = self.jam_room(show);
                self.jam.turn(self.taste.profile.homes(), room, show);
                self.jam.rerolled = None;
                // what the next tiles start from if the layer plays nothing Jam can vary from now on
                if let (Some(layer), Some(worked)) = (show.layers.get(layer), base(show, layer).cloned().or(before)) {
                    let id = layer.id;
                    self.jam.played.retain(|(had, _)| *had != id);
                    self.jam.played.push((id, Clip { name: None, ..worked }));
                }
                match auto {
                    Some(plan) => {
                        self.autopilot_landed(landed.0.as_ref(), &landed.1, plan);
                        self.say(Ok(format!("Autopilot on {name}, tile {}: {label}", tile + 1)));
                    }
                    None => {
                        self.autopilot_hand(true, show);
                        self.say(Ok(format!("Jam on {name}: {label}")));
                    }
                }
            }
            Err(problem) => self.say(Err(problem)),
        }
    }

    /// A mapped input on a Jam control: sliders take `value` (0..1), the rest act on a press.
    pub fn jam_control(&mut self, control: crate::controls::JamControl, value: f32, show: &mut Show) {
        use crate::controls::JamControl as C;
        // the 3D tab's Jam takes Heat, the locks, Reroll and the switch while it shows
        if self.three_jam_control(control, value) {
            return;
        }
        let pressed = value > 0.5;
        match control {
            C::Heat => self.jam.heat = value.clamp(0.0, 1.0),
            C::Colour => self.jam.colour = (value * 2.0 - 1.0).clamp(-1.0, 1.0),
            C::Light => self.jam.light = (value * 2.0 - 1.0).clamp(-1.0, 1.0),
            C::Hue => self.jam_hue(value),
            _ if !pressed => {}
            // R, F, ↑ and ↓ are built-in keys, so typed anywhere else they must not act on a Jam nobody sees
            C::Reroll | C::Favourite | C::Good | C::Bad | C::WrongVibe | C::More(_) | C::Less(_) | C::Star(_)
                if !(self.jam.on && self.workspace == crate::Workspace::Perform) => {}
            C::Good => self.jam_rate(1, show),
            C::Bad => self.jam_rate(-1, show),
            C::WrongVibe => self.jam_misfit(show),
            C::More(tile) => self.jam_vote(tile, 1, show),
            C::Less(tile) => self.jam_vote(tile, -1, show),
            C::Toggle => {
                if !self.jam.on {
                    self.jam_enter(show);
                }
                self.jam.on = !self.jam.on;
                if self.jam_drop_queued() {
                    self.say(Ok("The Jam pick waiting for its beat is dropped".into()));
                }
            }
            C::Reroll => self.jam_reroll(show),
            C::Back => self.jam_back(show),
            C::Forward => self.jam_forward(show),
            C::Focus(vibe) => self.jam_focus(vibe),
            C::Keep => self.jam_keep(show),
            C::Favourite => self.jam_favourite(show),
            C::Lock(kind) => self.jam_lock(kind),
            C::Steal => self.jam_steal(),
            C::Steer => self.jam_toggle_steer(),
            // outside Autopilot there is nothing to hand back, and Autopilot's prefs stay as they are
            C::FromMusic => {
                if self.autopilot_on() {
                    self.autopilot_from_music();
                }
            }
            C::ClearScheme => self.jam_clear_scheme(),
            C::Star(tile) => self.jam_star(tile, show),
            // the user's own pick only: Autopilot's plan waits in the same place and has its own Skip
            C::Unpick => {
                let mine = self.jam.queued.as_ref().is_some_and(|(at, tile, clip, ..)| !self.autopilot_planned(*at, *tile, clip));
                if mine && self.jam_drop_queued() {
                    self.say(Ok("The Jam pick waiting for its beat is called off. Nothing lands.".into()));
                }
            }
            // picked in `App::control` while a Jam shows; with none showing it does nothing
            C::Pick(_) => {}
        }
    }

    /// Lock or free part `kind` of the look; one part always stays free.
    pub(crate) fn jam_lock(&mut self, kind: usize) {
        let Some(&locked) = self.jam.locks.get(kind) else { return };
        // one kind has to stay free, or no tile has anything to change
        if locked || self.jam.locks.iter().filter(|locked| **locked).count() < 3 {
            self.jam.locks[kind] = !locked;
        } else {
            self.refuse("One part has to stay free for the tiles to change");
        }
    }

    /// Give every tile the vibe `vibe` (by `Vibe::ALL`), or two tiles to each again if it has them.
    pub(crate) fn jam_focus(&mut self, vibe: usize) {
        let Some(&vibe) = Vibe::ALL.get(vibe) else { return };
        self.jam.focus = (self.jam.focus != Some(vibe)).then_some(vibe);
        let said = match self.jam.focus {
            Some(vibe) => format!("Every tile is a {}. The output did not change.", vibe.name()),
            None => "Two tiles for each vibe again".into(),
        };
        self.say(Ok(said));
    }

    /// Vote tile `tile` up (`way` 1) or down (-1); the same vote again takes it back. Nothing is picked.
    pub fn jam_vote(&mut self, tile: usize, way: i8, show: &Show) {
        let vote = if self.jam.vote(tile) == way { 0 } else { way.signum() };
        let Some(variant) = self.jam_cast(tile, vote, show) else { return };
        let said = match vote {
            1 => format!("More like this: {}", variant.short),
            -1 => {
                self.jam_redraw(tile, &variant.clip, show);
                format!("Less like this: {}; tile {} is a new one", variant.short, tile + 1)
            }
            _ => format!("Vote taken back: {}", variant.short),
        };
        self.say(Ok(format!("{said}. The output did not change.")));
    }

    /// Rate what plays, good (`way` 1) or bad (-1): the last pick, the user's or Autopilot's, while
    /// it plays, else the look itself (user, 2026-12-04); the same again takes it back. The look
    /// stays: only Autopilot, when on, moves off a bad one at the next bar (user, 2026-11-18).
    pub(crate) fn jam_rate(&mut self, way: i8, show: &mut Show) {
        let clip = show.layers.get(self.selected).and_then(|layer| layer.live()).cloned().map(Box::new);
        let Some(rated) = self.taste.rating(clip.as_deref()) else {
            return self.refuse("Nothing to rate: the layer Jam is on plays no look");
        };
        if self.taste.profile.paused {
            return self.refuse("Learn from Jam is off (Settings › Jam), so ratings teach nothing");
        }
        let vote = if rated == way { 0 } else { way };
        // a bad pick is one Autopilot never plans again this run
        if let Some(live) = &clip {
            match vote {
                -1 => self.autopilot.refuse(live),
                _ if rated == -1 => self.autopilot.unrefuse(live),
                _ => {}
            }
        }
        self.jam_log(log::Event::Rate { seed: self.jam.seed, vote, clip });
        let said = match vote {
            1 => "Good pick: Jam will offer more like it",
            -1 => "Bad pick: Jam will offer less like it",
            _ => "Rating taken back",
        };
        let end = self.jam_move_off(vote < 0, show);
        self.say(Ok(format!("{said}{end}")));
    }

    /// Shift+↓: the last pick is wrong for the energy, not ugly. Learnt for the vibe the music is
    /// in, else the one its tile was offered as, and for no other (`profile::in_vibe`); the same
    /// again takes it back. Autopilot moves off it at the next bar.
    pub(crate) fn jam_misfit(&mut self, show: &mut Show) {
        let Some((standing, offered)) = self.taste.misfit() else {
            return self.refuse("Nothing to call wrong yet: a pick, yours or Autopilot’s, comes first");
        };
        if self.taste.profile.paused {
            return self.refuse("Learn from Jam is off (Settings › Jam), so this teaches nothing");
        }
        let heard = crate::autopilot::vibe_of(self.autopilot.section()).map(|vibe| vibe.name().to_string());
        let Some(vibe) = heard.or(offered.map(str::to_string)) else {
            return self.refuse("No music heard and the look was not a tile, so there is no vibe to call it wrong for");
        };
        let vibe = (!standing).then_some(vibe);
        self.jam_log(log::Event::Misfit { seed: self.jam.seed, vibe: vibe.clone() });
        let said = match &vibe {
            Some(vibe) => format!("Wrong vibe for a {vibe}: Jam will offer it less for a {vibe}, as often elsewhere"),
            None => "Wrong vibe taken back".into(),
        };
        let end = self.jam_move_off(vibe.is_some(), show);
        self.say(Ok(format!("{said}{end}")));
    }

    /// After a no to the live look: Autopilot, where it plays Jam, lands another tile at the next bar
    /// at least `SETTLE` bars after its last. The end of the status message.
    fn jam_move_off(&mut self, no: bool, show: &mut Show) -> &'static str {
        if !(no && self.autopilot_on() && self.jam.on) {
            return ". The output did not change.";
        }
        self.autopilot_next(true, show, true);
        if self.autopilot.jam.plan.is_some() {
            ". Autopilot moves on soon."
        } else if self.autopilot.jam.rerolled {
            ". Autopilot rerolled and moves on once the new tiles are measured."
        } else {
            "."
        }
    }

    /// Make tile `tile`'s vote `vote` (0 none) and write it to the log; the tile it was cast on.
    fn jam_cast(&mut self, tile: usize, vote: i8, show: &Show) -> Option<Variant> {
        let tiles = self.jam_round(show);
        let variant = tiles.get(tile)?.clone();
        let seed = self.jam.seed;
        self.jam.votes.retain(|(round, voted, _)| (*round, *voted) != (seed, tile));
        if vote != 0 {
            self.jam.votes.push((seed, tile, vote));
        }
        // only the round on offer and those Back can reach show their votes
        let extra = self.jam.votes.len().saturating_sub(8 * TRAIL);
        self.jam.votes.drain(..extra);
        let features = features(&self.jam_base(show), &variant.clip, Some(variant.kind), Some(variant.vibe), self.jam.heat);
        let clip = Some(Box::new(variant.clip.clone()));
        self.jam_log(log::Event::Vote { seed, tile, vote, label: variant.label.clone(), features, clip });
        Some(variant)
    }

    /// Tile `tile`, just voted down from `was`, becomes a fresh draw of the same kind and vibe
    /// until the next pick or Reroll (user, 2026-11-16: a downvoted suggestion "should also
    /// re-roll"): of `REDRAWS` draws, the one the taste scores best without measuring, which the
    /// vote has just taught, so one like the look voted down comes last. It shows unvoted and let
    /// go; once the draws are measured, `jam_steer` may move it to the one whose look scores best.
    fn jam_redraw(&mut self, tile: usize, was: &Clip, show: &Show) {
        let fresh = self.jam_fresh(tile, was, show);
        let Some(best) = best_redraw(&fresh, |_| 0.0) else { return };
        let seed = self.jam.seed;
        let been = Been { voted_down: Some(tile), ..self.jam.been(self.jam_base(show)) };
        self.jam.leave(been);
        self.jam.redrawn += REDRAWS;
        self.jam.held.retain(|(other, _)| *other != tile);
        self.jam.votes.retain(|(round, voted, _)| (*round, *voted) != (seed, tile));
        self.jam.added.retain(|(_, other, _)| *other != tile);
        self.jam.added.push((seed, tile, best));
        self.jam.redraw = (!self.taste.profile.off).then(|| (seed, tile, fresh, std::time::Instant::now()));
    }

    /// `REDRAWS` fresh draws of tile `tile` other than `was`, each with its steering score (0 with Steer off).
    fn jam_fresh(&self, tile: usize, was: &Clip, show: &Show) -> Vec<(Variant, f32)> {
        let base = self.jam_base(show);
        let (jam, profile) = (&self.jam, &self.taste.profile);
        let known = |tile: &Variant| {
            if profile.off {
                return 0.0;
            }
            profile.steering(&features(&base, &tile.clip, Some(tile.kind), Some(tile.vibe), jam.heat), &tile.clip)
        };
        // draws 0 and 1 are steering's
        (2 + jam.redrawn..2 + jam.redrawn + REDRAWS)
            .filter_map(|draw| jam.variants(draw, &base, jam.focus).into_iter().nth(tile))
            .filter(|fresh| fresh.clip != *was)
            .map(|fresh| (fresh.clone(), known(&fresh)))
            .collect()
    }

    /// Tile `tile`, both of whose draws came out dead (`shape::dead`), becomes a fresh draw as a
    /// vote down's redraw does (`jam_reredraw` then moves it to the best measured), with no vote and
    /// no step for Back: the user never saw a choice made. Once redrawn it is left as it is, so a
    /// source that is dead in every draw can't redraw it on and on.
    fn jam_redraw_dead(&mut self, tile: usize, show: &Show) {
        let Some(was) = self.jam_tiles(show).into_iter().nth(tile) else { return };
        let fresh = self.jam_fresh(tile, &was.clip, show);
        let Some(best) = best_redraw(&fresh, |_| 0.0) else { return };
        let seed = self.jam.seed;
        self.jam.redrawn += REDRAWS;
        self.jam.added.push((seed, tile, best));
        self.jam.redraw = Some((seed, tile, fresh, std::time::Instant::now()));
    }

    /// The tile last redrawn (`jam_redraw`), while it may still change: once every draw it chose
    /// among is measured, it shows the one best by its steering score and what its look shows
    /// (`Profile::shape`), as steering's pairs swap. Never under the pointer or waiting for its beat.
    /// Returns its draws, to measure first while it may still change.
    fn jam_reredraw(&mut self) -> Vec<Clip> {
        let seed = self.jam.seed;
        let Some((at, tile, fresh, since)) = &self.jam.redraw else { return Vec::new() };
        let shown = self.jam.added.iter().find(|(round, other, _)| (*round, *other) == (*at, *tile)).map(|(.., variant)| &variant.clip);
        let still =
            *at == seed && since.elapsed() < SWAPS_FOR && shown.is_some_and(|shown| fresh.iter().any(|(draw, _)| draw.clip == *shown));
        if !still {
            self.jam.redraw = None;
            return Vec::new();
        }
        let tile = *tile;
        let clips: Vec<Clip> = fresh.iter().map(|(draw, _)| draw.clip.clone()).collect();
        let queued = self.jam.queued.as_ref().map(|(_, queued, ..)| *queued);
        if [self.jam.hovered, queued].contains(&Some(tile)) {
            return clips;
        }
        let best = {
            let previews = engine::lock(&self.preview);
            let looks: Option<Vec<f32>> = (clips.iter())
                .map(|clip| {
                    let look = previews.looks.iter().find(|(had, _)| had == clip).map(|(_, look)| look)?;
                    Some(self.taste.profile.shape.score(look) - shape::deadness(look))
                })
                .collect();
            looks.and_then(|looks| best_redraw(fresh, |at| looks[at]))
        };
        if let Some(best) = best
            && shown != Some(&best.clip)
        {
            self.jam.added.retain(|(round, other, _)| (*round, *other) != (seed, tile));
            self.jam.added.push((seed, tile, best));
        }
        clips
    }

    /// Say tile `tile` of the round on offer feels like `vibe`; its own vibe again takes a retag back.
    pub fn jam_retag(&mut self, tile: usize, vibe: Vibe, show: &Show) {
        let tiles = self.jam_round(show);
        let Some(variant) = tiles.get(tile) else { return };
        let seed = self.jam.seed;
        self.jam.retagged.retain(|(round, retagged, _)| (*round, *retagged) != (seed, tile));
        if vibe != variant.vibe {
            self.jam.retagged.push((seed, tile, vibe));
        }
        let extra = self.jam.retagged.len().saturating_sub(8 * TRAIL);
        self.jam.retagged.drain(..extra);
        let names =
            std::iter::once(&variant.clip.generator).chain(variant.clip.effects.iter().map(|effect| &effect.kind)).cloned().collect();
        let (from, to) = (variant.vibe.name().to_string(), vibe.name().to_string());
        self.jam_log(log::Event::Retag { seed, tile, from, to, names });
        let said = if vibe == variant.vibe {
            format!("Tile {} is a {} again", tile + 1, vibe.name())
        } else {
            format!("Tile {} feels like a {}: Jam learns it from the next round on", tile + 1, vibe.name())
        };
        self.say(Ok(format!("{said}. The output did not change.")));
    }

    /// Drop the user's pick waiting for its beat; true if there was one, which the user should hear went.
    pub(crate) fn jam_drop_queued(&mut self) -> bool {
        // Autopilot's plan stays: it lands on Jam's layer whichever mode is shown, and a layer change drops it in `autopilot_step`
        let mine = self.jam.queued.as_ref().is_some_and(|(at, tile, clip, ..)| !self.autopilot_planned(*at, *tile, clip));
        if mine {
            self.jam.queued = None;
        }
        mine
    }

    /// New tiles around the same look; held tiles stay. The new round strays further than Heat and
    /// leaves out what the round turned down brought; a Reroll within `RUN_GAP` of the one before
    /// carries on that run, further still and leaving out what all its rounds brought.
    pub fn jam_reroll(&mut self, show: &Show) {
        let (turned_down, base) = (self.jam_round(show), self.jam_base(show));
        self.jam_log(log::Event::Reroll { seed: self.jam.seed });
        let been = self.jam.been(base.clone());
        self.jam.leave(been);
        let run = self.jam.rerolled.is_some_and(|at| at.elapsed() < RUN_GAP);
        self.jam.rerolled = Some(std::time::Instant::now());
        let (bump, mut avoid) = match self.jam.strays.iter().find(|(seed, ..)| *seed == self.jam.seed).filter(|_| run) {
            Some((_, bump, avoid)) => (*bump, avoid.clone()),
            None => (0.0, Vec::new()),
        };
        self.jam.turn(self.taste.profile.homes(), self.jam_room(show), show);
        let dropped = self.jam_drop_queued();
        for name in brought(&base, &turned_down) {
            avoid.retain(|had| *had != name);
            avoid.push(name);
        }
        // the newest rounds' names: an older round's may come back
        let skip = avoid.len().saturating_sub(RUN_NAMES);
        avoid.drain(..skip);
        self.jam.strays.push((self.jam.seed, (bump + RUN_HEAT).min(RUN_MOST_HEAT), avoid));
        let skip = self.jam.strays.len().saturating_sub(64);
        self.jam.strays.drain(..skip);
        let waiting = if dropped { "; the pick waiting for its beat is dropped" } else { "" };
        self.say(Ok(format!("New tiles, further from the ones you turned down{waiting}. The output did not change.")));
    }

    /// Go back to the round before the last pick, Reroll or vote down (`back`), or forward to the
    /// one Back left, with the eight tiles it had. Only a pick's look comes in through the
    /// transition; a Reroll or vote down left the output as it was, so going over one changes the tiles alone.
    pub(crate) fn jam_travel(&mut self, show: &mut Show, back: bool) {
        let Some(been) = (if back { self.jam.trail.pop() } else { self.jam.ahead.pop() }) else {
            return;
        };
        let now = self.jam_base(show);
        let picked = been.look != now;
        if picked && let Err(problem) = land(show, self.selected, been.look.clone(), &self.signals()) {
            if back {
                self.jam.trail.push(been)
            } else {
                self.jam.ahead.push(been)
            }
            return self.say(Err(problem));
        }
        if picked && back {
            self.autopilot_left(&now);
        }
        // forward over a vote down casts it again on the tile it replaced, which shows until then
        if let (false, Some(tile)) = (back, been.voted_down) {
            self.jam_cast(tile, -1, show);
        }
        // what is left goes the other way, with the vote down to undo or redo
        let left = Been { voted_down: been.voted_down, ..self.jam.been(now) };
        if back {
            self.jam.ahead.push(left)
        } else {
            self.jam.trail.push(left)
        }
        let from = self.jam.seed;
        self.jam.top = self.jam.top.max(from);
        if picked {
            self.autopilot_hand(true, show);
        }
        // a Back over a pick is how the profile hears it was left at once; over a Reroll it says nothing of the pick
        if picked {
            self.jam_log(if back {
                log::Event::Back { seed: from, to: been.seed }
            } else {
                log::Event::Forward { seed: from, to: been.seed }
            });
        }
        (self.jam.seed, self.jam.queued) = (been.seed, None);
        self.jam.added.retain(|(seed, ..)| *seed != been.seed);
        self.jam.added.extend(been.added.into_iter().map(|(tile, variant)| (been.seed, tile, variant)));
        self.jam.steered = been.steered;
        match (back, been.voted_down) {
            // the tile voted down is back: its vote is taken back
            (true, Some(tile)) => _ = self.jam_cast(tile, 0, show),
            // the tile that replaced it shows unvoted, as a redraw leaves it
            (false, Some(tile)) => self.jam.votes.retain(|(round, voted, _)| (*round, *voted) != (been.seed, tile)),
            _ => {}
        }
        let said = match (picked, been.voted_down, back) {
            (true, _, true) => "Back to the look before, with its tiles".to_string(),
            (true, _, false) => "Forward again".to_string(),
            (false, Some(tile), true) => format!("Tile {} is back, its vote down taken back", tile + 1),
            (false, Some(tile), false) => format!("Tile {} voted down again", tile + 1),
            (false, None, true) => "The tiles before. The output did not change.".to_string(),
            (false, None, false) => "Forward to the tiles after. The output did not change.".to_string(),
        };
        self.say(Ok(said));
    }

    pub fn jam_back(&mut self, show: &mut Show) {
        self.jam_travel(show, true);
    }

    pub fn jam_forward(&mut self, show: &mut Show) {
        self.jam_travel(show, false);
    }

    /// Give the Jam clip a name of its own, so the next pick starts a new one beside it.
    pub(crate) fn jam_keep(&mut self, show: &mut Show) {
        let playing = show.layers.get_mut(self.selected).and_then(|layer| Some((layer.playing?, layer)));
        let kept = playing.and_then(|(column, layer)| Some((column, layer.clips.get_mut(column)?.as_mut().filter(|clip| is_jam(clip))?)));
        match kept {
            Some((column, clip)) => {
                clip.name = None;
                let said = format!("Kept {} in column {}. The next pick starts a new clip.", summary(clip), column + 1);
                self.say(Ok(said));
                self.jam_log(log::Event::Keep { seed: self.jam.seed });
            }
            None => self.refuse("Nothing to keep yet: pick a tile first"),
        }
    }

    /// Classic to Jam: put the clip Jam plays on its layer, so what it jams on is never a guess
    /// (user, 2026-11-23). The picked clip where Jam can vary it; under a picked clip it can't (an
    /// effect clip, a patch…), which plays on, the nearest layer below playing a look it can vary;
    /// else a generator clip the selected layer plays; else the deck's newest Jam clip; else a new
    /// Jam clip of `jam_base`'s look on the selected layer.
    fn jam_enter(&mut self, show: &mut Show) {
        // Jam autopilot playing unseen: Jam opens on its layer, to show what it does there
        if self.jam_plays_unseen()
            && let Some(layer) = self.jam_last_layer(show)
        {
            (self.selected, self.inspect) = (layer, crate::view::Inspect::Layer);
            self.also_selected.clear();
            return self.say(Ok(format!("Jam on {}, where Jam autopilot plays", show.layers[layer].name)));
        }
        let picked = self.clip_picked.and_then(|at| Some((at, clips::clip(show, at)?)));
        let at = match picked {
            Some((at, clip)) if varies(clip).is_some() => Some(at),
            Some(((layer, _), _)) => {
                if let Some(below) = (0..layer).rev().find(|&below| base(show, below).is_some()) {
                    (self.selected, self.inspect) = (below, crate::view::Inspect::Layer);
                    self.also_selected.clear();
                    let said = base(show, below).map(|clip| clip.name.clone().unwrap_or_else(|| clip.generator.clone()));
                    return self.say(Ok(format!("Jam on {}: {}", show.layers[below].name, said.unwrap_or_default())));
                }
                // its layer keeps the clip that can't be varied; a new Jam clip goes on the one below where there is one
                self.selected = layer.saturating_sub(1);
                newest_jam(show).filter(|(jam_layer, _)| *jam_layer != layer)
            }
            // a generator the selected layer plays comes before any Jam clip elsewhere (user, 2026-11-23)
            None => match base(show, self.selected).and(show.layers[self.selected].playing) {
                Some(column) => Some((self.selected, column)),
                None => newest_jam(show),
            },
        };
        let at = match at {
            Some(at) => at,
            None => {
                let look = self.jam_base(show);
                if let Err(problem) = land(show, self.selected, look, &self.signals()) {
                    return self.say(Err(problem));
                }
                let Some(column) = show.layers.get(self.selected).and_then(|layer| layer.playing) else { return };
                (self.selected, column)
            }
        };
        (self.selected, self.inspect) = (at.0, crate::view::Inspect::Layer);
        self.pick_clip(at);
        self.also_selected.clear();
        if show.layers.get(at.0).is_some_and(|layer| layer.playing != Some(at.1)) {
            self.fire(clips::Fire::Clip(at), show, false);
        }
        let name = clips::clip(show, at).map(|clip| clip.name.clone().unwrap_or_else(|| clip.generator.clone())).unwrap_or_default();
        self.say(Ok(format!("Jam on {}: {name}", show.layers[at.0].name)));
    }

    /// Make the live Jam look a favourite, or no longer one; with the pick that made it, while it is still that pick.
    pub(crate) fn jam_favourite(&mut self, show: &Show) {
        let Some(live) = show.layers.get(self.selected).and_then(|layer| layer.live()).cloned() else {
            return self.refuse("Nothing plays on this layer to favourite");
        };
        let pick = self.jam.last.clone();
        self.favourite(&live, "Jam", &show.name, pick);
    }

    /// Make tile `tile`'s look a favourite, or no longer one, without picking it (user, 2026-11-16).
    /// It keeps the tile's change as its pick, so the taste profile credits it as a favourited pick.
    fn jam_star(&mut self, tile: usize, show: &Show) {
        // the round goes in the log before anything done with its tiles, as for a vote
        let Some(variant) = self.jam_round(show).get(tile).cloned() else { return };
        let jam = &self.jam;
        let pick = crate::favourites::Pick {
            before: self.jam_base(show),
            after: Some(variant.clip.clone()),
            change: variant.label.clone(),
            heat: jam.heat,
            colour: jam.colour,
            light: jam.light,
        };
        self.favourite(&variant.clip, "Jam", &show.name, Some(pick));
    }
}
