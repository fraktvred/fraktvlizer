//! Learning the profile from what the user does in Jam (`Learner`), and replaying the log to see
//! how well it would have ranked the picks (`replay`, tests only).

use super::*;

/// A round as learning remembers it: the look it started from, its Heat, its tiles as features and
/// their looks (None in the first evening's lines), by which a pick or a vote is known as a tile.
#[derive(Clone, Debug)]
pub(super) struct Round {
    look: Option<Clip>,
    heat: f32,
    tiles: Vec<Vec<String>>,
    clips: Vec<Option<Clip>>,
    /// Each tile's bins for the shape (`Shape::bins`), None where it was not measured when logged.
    shapes: Vec<Option<String>>,
    /// The section the music read as the tiles were offered, and each tile's vibe (`Profile::picked_in`).
    section: Option<String>,
    vibes: Vec<Option<Vibe>>,
}

/// Whether two looks are the same but for the Transition, which `land` drops from a picked look.
fn same_look(a: &Clip, b: &Clip) -> bool {
    Clip { transition: None, ..a.clone() } == Clip { transition: None, ..b.clone() }
}

/// Whether the look playing is the one picked: the same but for the name `land` gives it too.
fn plays(picked: &Clip, live: &Clip) -> bool {
    same_look(&Clip { name: None, ..picked.clone() }, &Clip { name: None, ..live.clone() })
}

/// Everything `look` carries, as the features of bringing all of it in at once: its source, each
/// effect and pair, each value moving, its palette. What a rating of a look that was no pick is of.
fn carried(look: &Clip) -> Vec<String> {
    let bare = Clip { generator: String::new(), effects: Vec::new(), colours: Vec::new(), ..look.clone() };
    let told = |feature: &String| !feature.starts_with("heat:") && !feature.starts_with("fx.count:") && feature != "source.leaves_folder";
    features(&bare, look, None, None, 0.0).into_iter().filter(told).collect()
}

/// The profile with what learning needs to remember between the lines of the log.
#[derive(Clone, Debug, Default)]
pub struct Learner {
    pub profile: Profile,
    /// The tiles of the rounds seen, by seed, as features, and the look they started from.
    pub(super) rounds: HashMap<u64, Round>,
    /// The last pick: when, and what it changed. Gone after a Back.
    pub(super) last: Option<(u64, Vec<String>)>,
    /// The last pick was Autopilot's (`Event::Auto`): only a Back within this many milliseconds
    /// (two bars) counts against it, since its staying is not the user's choice.
    pub(super) auto: Option<u64>,
    /// The last pick's look, which tells a rating of it from one of a look that came another way.
    pub(super) last_look: Option<Clip>,
    /// The ↑ / ↓ rating standing on the last pick (`Event::Rate`), 0 for none.
    pub(super) rated: i8,
    /// The ↑ / ↓ rating standing on a look that is no pick (a Back, a favourite opened, the look
    /// Jam started on), with that look.
    pub(super) rated_look: Option<(Clip, i8)>,
    /// The last pick was called wrong for this vibe (`Event::Misfit`).
    pub(super) misfit: Option<String>,
    /// What that call took off the section's vibe count (`Profile::picked_in`): less than one where
    /// the count was already near none, as for an auto pick's own tile vibe.
    pub(super) misfit_took: f32,
    /// The votes standing, by round, tile and the look voted on, with their way. The look tells
    /// them apart: a tile voted down is replaced (`App::jam_redraw`), so a vote on the new tile is
    /// its own, and an Undo taking the vote down back finds it again.
    pub(super) votes: Vec<(u64, usize, Option<Clip>, i8)>,
    /// The last `PACE_OF` gaps between a pick and the next, in milliseconds.
    pub(super) gaps: VecDeque<u64>,
    /// The retags standing, by round and tile: the vibe and the names it was given for.
    pub(super) retags: HashMap<(u64, usize), (Vibe, Vec<String>)>,
    /// When this run of the app started (its `Start` line), which tells its votes from another
    /// run's on the same seed: seeds begin again at each start.
    pub(super) began: u64,
    /// The rounds around a live camera, Kinect or file look, by seed: nothing done with them teaches
    /// (`untaught`).
    pub(super) media_rounds: Vec<u64>,
}

/// The key of a vote's choice: the run, the round's tile and the look voted on.
fn vote_key(began: u64, seed: u64, tile: usize, clip: Option<&Clip>) -> u64 {
    key_of(&format!("{began}/{seed}/{tile}/{}", clip.map(|clip| serde_json::to_string(clip).unwrap_or_default()).unwrap_or_default()))
}

/// Of what the `earlier` pick brought, what the `next` one undid or changed again. A skip changes the
/// same thing again; rating fast builds on it. Kind, vibe, heat and counts describe the tile, not
/// something that stays, so they are never overwritten.
pub(super) fn overwritten(earlier: &[String], next: &[String]) -> Vec<String> {
    let has = |prefix: &str| next.iter().any(|feature| feature.starts_with(prefix));
    let gone =
        |kind: &str| next.iter().any(|feature| *feature == format!("fx-:{kind}") || feature.starts_with(&format!("fx.swap:{kind}>")));
    let targets = earlier.iter().filter_map(|feature| feature.strip_prefix("mod.target:"));
    let moved_again = targets.into_iter().any(|target| next.contains(&format!("mod.target:{target}")));
    let undone = |feature: &&String| {
        if feature.starts_with("source") {
            has("source:")
        } else if let Some(kind) = feature.strip_prefix("fx+:") {
            gone(kind)
        } else if let Some(kind) = feature.strip_prefix("fx-:") {
            next.contains(&format!("fx+:{kind}"))
        } else if let Some(swap) = feature.strip_prefix("fx.swap:") {
            swap.split_once('>').is_some_and(|(_, new)| gone(new))
        } else if let Some(pair) = feature.strip_prefix("fx.pair:") {
            pair.split('>').any(gone)
        } else if feature.starts_with("mod") {
            moved_again
        } else if feature.starts_with("hue:") || feature.starts_with("palette.") || *feature == "colour.changed" {
            has("colour.changed")
        } else {
            false
        }
    };
    earlier.iter().filter(undone).cloned().collect()
}

/// How much of `LEFT` a pick `gap` milliseconds after the one before counts, by the pace of `gaps`:
/// little while rating fast, all of it where the user holds looks as at a show.
fn surprise(gaps: &VecDeque<u64>) -> f32 {
    if gaps.len() < PACE_KNOWN {
        return PACE_UNKNOWN;
    }
    let mut sorted: Vec<u64> = gaps.iter().copied().collect();
    sorted.sort_unstable();
    let pace = sorted[sorted.len() / 2];
    let along = pace.saturating_sub(SOON) as f32 / (SHOW_PACE - SOON) as f32;
    RATING + (1.0 - RATING) * along.min(1.0)
}

/// What a pick that played `stayed` milliseconds teaches for it (`STAYS`); None where too short.
fn stays(stayed: u64) -> Option<f32> {
    let worth = STAYS * (1.0 + (stayed as f32 / STAYED as f32).log2());
    (worth > 0.0).then(|| worth.min(KEEP))
}

/// A tile's features: worked out again from the looks where the line has them, else as written.
fn of_tile(look: Option<&Clip>, tile: &Tile, heat: f32) -> Vec<String> {
    let kind = Kind::ALL.into_iter().find(|kind| kind.name() == tile.kind);
    let vibe = Vibe::ALL.into_iter().find(|vibe| vibe.name() == tile.vibe);
    match (look, &tile.clip) {
        (Some(look), Some(clip)) => features(look, clip, kind, vibe, heat),
        _ => tile.features.clone(),
    }
}

/// `features` without those every one of `tiles` has: what sets a tile apart.
pub(super) fn apart(features: &[String], tiles: &[Vec<String>]) -> Vec<String> {
    features.iter().filter(|feature| !tiles.iter().all(|tile| tile.contains(feature))).cloned().collect()
}

impl Learner {
    /// A learner that knows nothing yet.
    pub fn new() -> Learner {
        Learner { profile: Profile::new(), ..Learner::default() }
    }

    /// The profile made again from the favourites and the log: favourites marked before the log
    /// began seed it, the rest is in the log.
    pub fn rebuilt(favourites: &[crate::favourites::Favourite], lines: &[Line]) -> Learner {
        let mut learner = Learner::before(favourites, lines);
        for line in lines {
            learner.take(favourites, line);
        }
        learner
    }

    /// Learn from one line of the log, as the app did when it wrote it: a `Forget` starts again
    /// from the favourites marked by then.
    pub fn take(&mut self, favourites: &[crate::favourites::Favourite], line: &Line) {
        self.learn(line);
        if matches!(line.event, Event::Forget) {
            self.forgot(favourites, line.at);
        }
    }

    /// After a `Forget` at `at` (Unix milliseconds): seeded again with the favourites marked by then.
    pub fn forgot(&mut self, favourites: &[crate::favourites::Favourite], at: u64) {
        let by_then: Vec<crate::favourites::Favourite> =
            favourites.iter().filter(|favourite| favourite.when <= at / 1000).cloned().collect();
        self.profile.seed(&by_then);
    }

    /// The learner `lines` start from: seeded with the favourites marked before their first line.
    fn before(favourites: &[crate::favourites::Favourite], lines: &[Line]) -> Learner {
        let mut learner = Learner::new();
        let began = lines.first().map_or(u64::MAX, |line| line.at / 1000);
        let before: Vec<crate::favourites::Favourite> = favourites.iter().filter(|favourite| favourite.when < began).cloned().collect();
        learner.profile.seed(&before);
        learner
    }

    /// The tiles a pick of tile `tile` of round `seed` chose among, the picked one as `picked`;
    /// None for the middle tile or a round the log does not have, where nothing was passed over.
    fn among(&self, seed: u64, tile: usize, picked: &[String]) -> Option<Vec<Vec<String>>> {
        let round = self.rounds.get(&seed).filter(|round| tile < round.tiles.len())?;
        let mut tiles = round.tiles.clone();
        tiles[tile] = picked.to_vec();
        Some(tiles)
    }

    /// How steering ranks round `seed`'s tiles (as `tiles`, the round's with a pick's own in its
    /// place): `Profile::steering`, a tile's combination 0 where the line has no look.
    pub fn scores(&self, seed: u64, tiles: &[Vec<String>]) -> Vec<f32> {
        self.unsure(seed, tiles).into_iter().map(|score| score * self.profile.sureness()).collect()
    }

    /// `scores` before `Profile::sureness`: what the sureness itself is fitted to.
    fn unsure(&self, seed: u64, tiles: &[Vec<String>]) -> Vec<f32> {
        let round = self.rounds.get(&seed);
        let combo =
            |at: usize| round.and_then(|round| round.clips.get(at)?.as_ref()).map_or(0.0, |clip| COMBO * self.profile.combos.score(clip));
        tiles.iter().enumerate().map(|(at, tile)| self.profile.score(tile) + combo(at)).collect()
    }

    /// The shape learns from a pick (`way` 1) or a vote (1 up, -1 down, under `key`) of tile `tile` of
    /// round `seed` that is the tile offered (not a look dropped on), with the profile's scores from
    /// before it learns it. Votes teach it too since 2026-12-04 (user: a flat colour fill voted down
    /// taught nothing about flat fills).
    fn shape_learn(&mut self, seed: u64, tile: usize, clip: Option<&Clip>, chosen: &[String], way: i8, key: u64) {
        let Some(round) = self.rounds.get(&seed) else { return };
        let offered = round.clips.get(tile).and_then(Option::as_ref);
        if !offered.zip(clip).is_some_and(|(offered, clip)| same_look(offered, clip)) {
            return;
        }
        let Some(tiles) = self.among(seed, tile, chosen) else { return };
        let (scores, shapes) = (self.scores(seed, &tiles), round.shapes.clone());
        self.profile.shape.learn(&scores, &shapes, tile, f32::from(way), key);
    }

    /// The profile kept in the settings folder `dir`; None when there is none or it is of another
    /// format, which is when it is made again from the favourites and the log (`remade`).
    pub fn kept(dir: &Path) -> Option<Learner> {
        let read: Option<Profile> = std::fs::read_to_string(dir.join(FILE)).ok().and_then(|text| serde_json::from_str(&text).ok());
        read.filter(|profile| profile.format == FORMAT).map(|profile| Learner { profile: mended(profile), ..Learner::default() })
    }

    /// The profile made again from the favourites and what `dir`'s log held before `before` (Unix
    /// milliseconds). Reading and learning took 1.4 s on a 53 MB log (2026-11-18), so the app does
    /// it on a thread (`App::read_taste`) and `take`s the lines it wrote from `before` on itself.
    pub fn remade(dir: &Path, favourites: &[crate::favourites::Favourite], before: u64) -> Learner {
        let lines: Vec<Line> = log::read(dir).into_iter().filter(|line| line.at < before).collect();
        Learner::rebuilt(favourites, &lines)
    }

    #[cfg(test)]
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        // compact: the choices are thousands of short lists, four times the size laid out, written on every event
        let json = serde_json::to_string(&self.profile).map_err(std::io::Error::from)?;
        engine::write_whole(&dir.join(FILE), &json)
    }

    /// The features of a pick or vote line: the round's tile where its look is that tile's, else
    /// its own change from the round's look, worked out again; as written where the looks are missing.
    /// The tile is told by its look, never by the written features: those are stale once `features` changes.
    pub fn of_pick(&self, seed: u64, tile: usize, written: &[String], clip: Option<&Clip>) -> Vec<String> {
        let Some(Round { look, heat, tiles, clips, .. }) = self.rounds.get(&seed) else { return written.to_vec() };
        let Some(clip) = clip else {
            // a line of the first evening, features alone
            return tiles.get(tile).cloned().unwrap_or_else(|| written.to_vec());
        };
        match (tiles.get(tile), clips.get(tile), look) {
            (Some(features), Some(Some(offered)), _) if same_look(offered, clip) => features.clone(),
            // a look dropped on, or the middle tile's: not one the round offered, so no kind or vibe
            (_, _, Some(look)) => features(look, clip, None, None, *heat),
            _ => written.to_vec(),
        }
    }

    /// Whether a rating with `live` playing is of the last pick: it is still what plays, or the line
    /// has no look (older lines, which were always of the last pick).
    fn rates_the_pick(&self, live: Option<&Clip>) -> bool {
        self.last.is_some() && live.zip(self.last_look.as_ref()).is_none_or(|(live, picked)| plays(picked, live))
    }

    /// The ↑ / ↓ rating standing on what plays (0 none): the last pick while it plays, else the
    /// look `live` itself (user, 2026-12-04: ↑ / ↓ should rate whatever look plays); None with nothing to rate.
    pub fn rating(&self, live: Option<&Clip>) -> Option<i8> {
        if self.rates_the_pick(live) {
            return Some(self.rated);
        }
        let live = live?;
        Some(self.rated_look.as_ref().filter(|(look, _)| plays(look, live)).map_or(0, |(_, way)| *way))
    }

    /// Whether the last pick stands called wrong for a vibe, and the vibe of its tile (None for a
    /// look the round did not offer); None while there is no pick.
    pub fn misfit(&self) -> Option<(bool, Option<&str>)> {
        let (_, features) = self.last.as_ref()?;
        Some((self.misfit.is_some(), features.iter().find_map(|feature| feature.strip_prefix("vibe:"))))
    }

    /// The last pick judged at `at` by what came next: a Back (`next` None) or another pick.
    /// One left at once was a miss, one that stayed a while a hit.
    fn judge(&mut self, at: u64, next: Option<&[String]>) {
        let Some((picked, features)) = &self.last else { return };
        let stayed = at.saturating_sub(*picked);
        // an auto pick that plays on teaches nothing, or Autopilot would teach the profile its own choices
        if let Some(window) = self.auto {
            if next.is_none() && stayed < window {
                self.profile.judged(features, LEFT, 0);
            }
            return;
        }
        if stayed < SOON {
            match next {
                None => self.profile.judged(features, LEFT, 0),
                Some(next) => self.profile.judged(&overwritten(features, next), LEFT * surprise(&self.gaps), 0),
            }
        } else if let Some(worth) = stays(stayed) {
            self.profile.judged(features, worth, 0);
        }
        if next.is_some() {
            self.gaps.push_back(stayed);
            if self.gaps.len() > PACE_OF {
                self.gaps.pop_front();
            }
        }
    }

    /// Whether `event` is about a camera, Kinect or file look, which is logged but not learnt from (user,
    /// 2026-12-04: until a night shows what such picks are worth): a round around one and all done in it,
    /// and a pick, vote, skip or retag of such a tile in a generator's round, whose other tiles still teach
    /// (`Round`'s media tiles carry no features). Worked out from the logged looks, so the profile made
    /// again from the log skips the same lines. A pick of one leaves no last pick, so a Keep, a rating or a
    /// Back after it teaches nothing either.
    fn untaught(&mut self, event: &Event) -> bool {
        let media = |clip: Option<&Clip>| clip.is_some_and(plays_media);
        let shown = |seed: &u64| self.media_rounds.contains(seed);
        let tile_media = |seed: &u64, tile: &usize| {
            self.rounds.get(seed).and_then(|round| round.clips.get(*tile)).is_some_and(|clip| media(clip.as_ref()))
        };
        match event {
            Event::Round { seed, look, .. } => {
                let untaught = media(look.as_deref());
                if untaught {
                    self.media_rounds.push(*seed);
                }
                untaught
            }
            Event::Pick { seed, tile, clip, .. } | Event::Auto { seed, tile, clip, .. } => {
                let untaught = shown(seed) || tile_media(seed, tile) || media(clip.as_deref());
                if untaught {
                    (self.last, self.auto, self.rated, self.misfit) = (None, None, 0, None);
                }
                untaught
            }
            Event::Vote { seed, tile, clip, .. } => shown(seed) || tile_media(seed, tile) || media(clip.as_deref()),
            Event::Drop { seed, clip, .. } => shown(seed) || media(clip.as_deref()),
            Event::Skip { seed, tile } | Event::Retag { seed, tile, .. } => shown(seed) || tile_media(seed, tile),
            Event::Reroll { seed } => shown(seed),
            Event::Favourite { clip, before, .. } => media(clip.as_deref()) || media(before.as_deref()),
            _ => false,
        }
    }

    /// Learn from one line of the log.
    pub fn learn(&mut self, line: &Line) {
        if self.untaught(&line.event) {
            return;
        }
        let of_the_pick = matches!(&line.event, Event::Rate { clip, .. } if self.rates_the_pick(clip.as_deref()));
        let profile = &mut self.profile;
        match &line.event {
            // as the live learner starts: with the profile alone
            Event::Start => {
                *self = Learner { profile: std::mem::take(profile), began: line.at, ..Learner::default() };
                return;
            }
            Event::Learning { on } => {
                profile.paused = !on;
                return;
            }
            Event::House { on } => {
                profile.shape.set_house(*on);
                return;
            }
            // what is not taste stays: Steer, Learn from Jam, the retags
            Event::Forget => {
                let shape = profile.shape.forgotten();
                let retags = std::mem::take(&mut profile.retags);
                let section_vibes = std::mem::take(&mut profile.section_vibes);
                let kept = Profile { off: profile.off, paused: profile.paused, retags, section_vibes, shape, ..Profile::new() };
                *self = Learner { profile: kept, began: self.began, ..Learner::default() };
                return;
            }
            // the user taking one lesson back, paused or not: no event, so nothing ages by it
            Event::Unlearn { feature } => {
                profile.unlearn(feature);
                return;
            }
            // paused, it only keeps the rounds, so a pick after it is turned on again knows what it passed over
            _ if profile.paused && !matches!(line.event, Event::Round { .. }) => return,
            Event::Round { seed, heat, look, tiles, music, .. } => {
                let look = look.as_deref().cloned();
                let clips = tiles.iter().map(|tile| tile.clip.clone()).collect();
                let shapes = tiles.iter().map(|tile| Shape::bins(tile.look.as_deref(), tile.picture.as_deref())).collect();
                let vibes = tiles.iter().map(|tile| Vibe::ALL.into_iter().find(|vibe| vibe.name() == tile.vibe)).collect();
                // a section the user pinned is the one Autopilot played to, so their picks count for it
                let section = music.as_ref().and_then(|music| music.pinned.clone().or_else(|| music.section.clone()));
                // a camera or file tile keeps its place in the eight but teaches nothing, as passed over or picked
                let of = |tile: &Tile| {
                    if tile.clip.as_ref().is_some_and(plays_media) { Vec::new() } else { of_tile(look.as_ref(), tile, *heat) }
                };
                let tiles = tiles.iter().map(of).collect();
                self.rounds.insert(*seed, Round { look, heat: *heat, tiles, clips, shapes, section, vibes });
                return;
            }
            Event::Forward { .. } => return,
            Event::Pick { seed, tile, features, clip, .. } => {
                let picked = self.of_pick(*seed, *tile, features, clip.as_deref());
                self.judge(line.at, Some(&picked));
                self.shape_learn(*seed, *tile, clip.as_deref(), &picked, 1, 0);
                self.profile.tally(&picked, 1, 1.0);
                if let Some(round) = self.rounds.get(seed)
                    && let (Some(section), Some(Some(vibe))) = (&round.section, round.vibes.get(*tile))
                {
                    _ = self.profile.picked_in(section, *vibe, 1.0);
                }
                match self.among(*seed, *tile, &picked) {
                    Some(tiles) => {
                        self.profile.guessed(self.unsure(*seed, &tiles), *tile);
                        self.profile.chose(&tiles, Some(*tile), PICK);
                    }
                    None => self.profile.judged(&picked, PICK, 0),
                }
                if let Some(clip) = clip {
                    self.profile.combos.remember(clip, PICK);
                }
                (self.last, self.auto, self.rated, self.misfit) = (Some((line.at, picked)), None, 0, None);
                self.last_look = clip.as_deref().cloned();
            }
            Event::Auto { seed, tile, features, clip, music, .. } => {
                // not a choice and no event: the profile neither learns nor ages by Autopilot alone
                let picked = self.of_pick(*seed, *tile, features, clip.as_deref());
                let bars = music.as_ref().map_or(SOON, |music| (2.0 * 4.0 * 60_000.0 / music.bpm.max(20.0)) as u64);
                (self.last, self.auto, self.rated, self.misfit) = (Some((line.at, picked)), Some(bars), 0, None);
                self.last_look = clip.as_deref().cloned();
                return;
            }
            Event::Skip { seed, tile } => {
                if let Some(features) = self.rounds.get(seed).and_then(|round| round.tiles.get(*tile)).cloned() {
                    self.profile.judged(&features, LEFT, 0);
                }
            }
            Event::Autopilot { .. } | Event::AutoReroll { .. } | Event::Steal { .. } => return,
            // kept for tuning only (`Event::teaches`), and no event, so nothing ages by them
            Event::Edit { .. } | Event::Launch { .. } | Event::Live { .. } | Event::Section { .. } | Event::Quit => return,
            Event::Back { .. } => {
                self.judge(line.at, None);
                (self.last, self.auto, self.rated, self.misfit) = (None, None, 0, None);
                self.last_look = None;
            }
            // a vote on the pick against the look it replaced, so Autopilot's picks teach too
            Event::Rate { vote, clip, .. } if of_the_pick => {
                let Some((at, features)) = &self.last else { return };
                let key = key_of(&format!("rate/{}/{at}", self.began));
                self.profile.forget(key);
                if *vote != 0 {
                    self.profile.judged(features, VOTE * f32::from(*vote), key);
                }
                let features = features.clone();
                self.profile.tally(&features, self.rated, -1.0);
                self.profile.tally(&features, *vote, 1.0);
                if let Some(clip) = clip {
                    // the rating before taken out of the combination's score, the new one put in
                    self.profile.combos.remember(clip, VOTE * f32::from(*vote - self.rated));
                }
                self.rated = *vote;
            }
            // a look that is no pick (after a Back, a favourite opened, Jam's first look): a vote on
            // all it carries, at a favourite's share for that (`LASTING`), and on its combination
            Event::Rate { vote, clip: Some(clip), .. } => {
                let key = key_of(&format!(
                    "rate-look/{}/{}",
                    self.began,
                    serde_json::to_string(&Clip { name: None, ..(**clip).clone() }).unwrap_or_default()
                ));
                let was = self.rated_look.as_ref().filter(|(look, _)| plays(look, clip)).map_or(0, |(_, way)| *way);
                let carried = carried(clip);
                self.profile.forget(key);
                if *vote != 0 {
                    self.profile.judged(&carried, VOTE * LASTING * f32::from(*vote), key);
                }
                self.profile.tally(&carried, was, -1.0);
                self.profile.tally(&carried, *vote, 1.0);
                self.profile.combos.remember(clip, VOTE * f32::from(*vote - was));
                self.rated_look = Some(((**clip).clone(), *vote));
            }
            Event::Rate { clip: None, .. } => return,
            // a no for that vibe alone: the pick's change in it against the look it replaced, not its combination
            Event::Misfit { vibe, .. } => {
                let Some((at, features)) = &self.last else { return };
                let key = key_of(&format!("misfit/{}/{at}", self.began));
                self.profile.forget(key);
                if let Some(vibe) = vibe {
                    let own = features.iter().filter(|feature| !feature.starts_with("vibe:")).map(|feature| in_vibe(vibe, feature));
                    self.profile.judged(&own.collect::<Vec<_>>(), -VOTE, key);
                }
                // the pick's tile vibe counts one pick less for that section, so Autopilot's next one leans
                // away from it at once (`vibe_share`); taking the call back gives back what it took
                let tile = features.iter().find_map(|feature| feature.strip_prefix("vibe:"));
                if let Some(tile) = tile.and_then(|tile| Vibe::ALL.into_iter().find(|vibe| vibe.name() == tile)) {
                    if let Some(old) = &self.misfit {
                        _ = self.profile.picked_in(old, tile, self.misfit_took);
                    }
                    self.misfit_took = vibe.as_ref().map_or(0.0, |new| -self.profile.picked_in(new, tile, -1.0));
                }
                self.misfit = vibe.clone();
            }
            Event::Keep { .. } => {
                if let Some((_, features)) = &self.last {
                    profile.judged(features, KEEP, 0);
                }
            }
            Event::Reroll { seed } => {
                if let Some(round) = self.rounds.get(seed) {
                    profile.chose(&round.tiles, None, REROLLED);
                }
            }
            Event::Vote { seed, tile, vote, features, clip, .. } => {
                let voted = self.of_pick(*seed, *tile, features, clip.as_deref());
                let profile = &mut self.profile;
                let on = |(round, at, voted, _): &(u64, usize, Option<Clip>, i8)| {
                    (*round, *at) == (*seed, *tile) && voted.as_ref() == clip.as_deref()
                };
                let key = vote_key(self.began, *seed, *tile, clip.as_deref());
                if let Some((.., was)) = self.votes.iter().position(on).map(|at| self.votes.remove(at)) {
                    profile.forget(key);
                    profile.shape.forget(key);
                    profile.tally(&voted, was, -1.0);
                    // the vote taken back: its opposite cancels it in every score
                    if let Some(clip) = clip {
                        profile.combos.remember(clip, -VOTE * f32::from(was));
                    }
                }
                if *vote != 0 {
                    // the shape first, with the profile's scores from before the vote
                    self.shape_learn(*seed, *tile, clip.as_deref(), &voted, *vote, key);
                    let profile = &mut self.profile;
                    profile.judged(&voted, VOTE * f32::from(*vote), key);
                    profile.tally(&voted, *vote, 1.0);
                    if let Some(clip) = clip {
                        profile.combos.remember(clip, VOTE * f32::from(*vote));
                    }
                    self.votes.push((*seed, *tile, clip.as_deref().cloned(), *vote));
                }
            }
            Event::Drop { features, .. } => profile.judged(features, DROPPED, 0),
            // which vibe a look is, not whether it is liked: no event, so the taste neither matures nor fades by it
            Event::Retag { seed, tile, to, names, .. } => {
                if let Some((was, given)) = self.retags.remove(&(*seed, *tile)) {
                    self.profile.tag(&given, was, -1.0);
                }
                if let Some(to) = Vibe::ALL.into_iter().find(|vibe| vibe.name() == to) {
                    self.profile.tag(names, to, 1.0);
                    self.retags.insert((*seed, *tile), (to, names.clone()));
                }
                return;
            }
            Event::Favourite { on, change, look, clip, before, .. } => {
                // worked out again from the looks where the line has them
                let change = match (before, clip) {
                    // any Heat will do: its feature is never credited
                    (Some(before), Some(clip)) => Some(features(before, clip, None, None, 0.5)),
                    _ => change.clone(),
                };
                let look = clip.as_deref().map_or_else(|| look.clone(), traits);
                let change = change.unwrap_or_default();
                let key = favourite_key(clip.as_deref(), &change);
                profile.forget(key);
                profile.tally(&change, 1, if *on { 1.0 } else { -1.0 });
                if *on {
                    profile.judged(&change, FAVOURITE, key);
                    profile.judged(&look, FAVOURITE * LASTING, key);
                }
                if let Some(clip) = clip {
                    profile.combos.remember(clip, if *on { FAVOURITE } else { -FAVOURITE });
                }
            }
        }
        self.profile.event();
        self.profile.refit();
    }
}

/// How well the profile would have ranked the user's picks, had it steered (`replay`). Step 4 of
/// the plan, a check to run by hand (the ignored `replay_the_log`), so it is built for tests only.
///
/// First run, 2026-11-16, on the 22 picks of the first logged evening: top 3 36.4% against the
/// rules' 37.5%, mean rank 4.59 against 4.50. Not better, so the tiles are not steered (step 5 is
/// not built). Too few picks to tell either way, and those lines hold features from before a
/// value only retimed stopped counting as new motion; 12 of the 22 picks were followed by the
/// next within 5 s, which the plan's weights counted against them (no longer: only Back does;
/// with that, 40.9% top 3, mean rank 4.32).
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Replay {
    /// Picks of one of a round's eight tiles.
    pub picks: usize,
    /// Picks logged before the judging began (`TUNED`): learnt from, not judged.
    pub unjudged: usize,
    /// Picks the `Judge` could not score (a tile or the live look not measured): left out.
    pub unscored: usize,
    /// How many of them the profile ranked first, and in its first three; a tie counts by its chance.
    pub first: f32,
    pub top3: f32,
    /// The sum of the picked tiles' ranks, 1 the best; a tie takes the middle of its places.
    pub ranks: f32,
    /// The sum of the log of each picked tile's chance, the scores taken as a logit among the
    /// tiles: unlike a rank, it tells a confident miss from a near one. 0 is perfect.
    pub likelihood: f32,
    /// Each pick: the events learnt from before it, and the rank the picked tile had.
    pub each: Vec<(f32, f32)>,
    /// Each pick's log chance, as summed in `likelihood`: two replays of the same picks compare pick by pick.
    pub chances: Vec<f32>,
    /// When each judged pick was made, beside `chances`, to split a replay at a time.
    pub times: Vec<u64>,
}

#[cfg(test)]
impl Replay {
    /// With every tile equal, as the rules alone have it, a pick is first one time in eight, in
    /// the first three 3 times in 8, its rank is 4.5 on average and its chance one in eight.
    pub const RULES: (f32, f32, f32, f32) = (1.0 / 8.0, 3.0 / 8.0, 4.5, -2.0794415);

    pub fn top3_rate(&self) -> f32 {
        self.top3 / self.picks.max(1) as f32
    }

    pub fn mean_rank(&self) -> f32 {
        self.ranks / self.picks.max(1) as f32
    }

    pub fn mean_likelihood(&self) -> f32 {
        self.likelihood / self.picks.max(1) as f32
    }

    /// Whether the profile ranks the picks clearly better than the rules alone (step 4's gate,
    /// set before the first replay was run): its top-3 rate is up by a third, the mean rank is
    /// better, and the rate lies two standard errors above the rules', so a short log cannot pass by luck.
    pub fn clearly_better(&self) -> bool {
        let rules = Self::RULES.1;
        let error = (rules * (1.0 - rules) / self.picks.max(1) as f32).sqrt();
        self.picks > 0
            && self.top3_rate() >= rules * 4.0 / 3.0
            && self.top3_rate() >= rules + 2.0 * error
            && self.mean_rank() < Self::RULES.2
    }
}

/// An experiment beside the profile: scores it adds to the
/// profile's for a round's tiles, learning from the log as the replay goes.
#[cfg(test)]
pub trait Judge {
    /// What to add to each tile's score, given the look the round started from, its tiles (the
    /// picked one as picked) and the profile's scores for them, so a judge can learn only what the
    /// profile misses; None where it can't score them all, and the pick is left out.
    fn scores(&mut self, live: Option<&Clip>, tiles: &[Option<Clip>], profile: &[f32]) -> Option<Vec<f32>>;
    /// Learn from a line, after a pick on it was judged.
    fn take(&mut self, _line: &Line) {}
}

/// Play the log through in order and ask, at each pick of one of a round's eight tiles, where the
/// profile as it was then ranks the picked tile; it learns from each line only after it was asked.
/// Picks logged before `from` (Unix milliseconds, `TUNED` for the real log) are learnt from only.
#[cfg(test)]
pub fn replay(favourites: &[crate::favourites::Favourite], lines: &[Line], from: u64) -> Replay {
    replay_with(favourites, lines, from, None)
}

/// `replay`, with `judge`'s scores added to the profile's.
#[cfg(test)]
pub fn replay_with(favourites: &[crate::favourites::Favourite], lines: &[Line], from: u64, mut judge: Option<&mut dyn Judge>) -> Replay {
    // the same learner and loop as `rebuilt`, asked before each line is learnt
    let mut learner = Learner::before(favourites, lines);
    let mut out = Replay::default();
    for line in lines {
        if let Event::Pick { seed, tile, features, clip, .. } = &line.event
            && let Some(tiles) = learner.among(*seed, *tile, &learner.of_pick(*seed, *tile, features, clip.as_deref()))
            && (line.at >= from || {
                out.unjudged += 1;
                false
            })
        {
            let mut scores = learner.scores(*seed, &tiles);
            if let Some(judge) = judge.as_deref_mut() {
                let round = &learner.rounds[seed];
                let mut clips = round.clips.clone();
                if let Some(clip) = clip {
                    clips[*tile] = Some((**clip).clone());
                }
                let Some(extra) = judge.scores(round.look.as_ref(), &clips, &scores) else {
                    out.unscored += 1;
                    judge.take(line);
                    learner.take(favourites, line);
                    continue;
                };
                scores.iter_mut().zip(extra).for_each(|(score, extra)| *score += extra);
            }
            let others = || scores.iter().enumerate().filter(|(index, _)| index != tile).map(|(_, score)| *score);
            let (above, level) = (
                others().filter(|score| *score > scores[*tile]).count() as f32,
                others().filter(|score| *score == scores[*tile]).count() as f32,
            );
            // among `level` + 1 tiles of one score the picked one is equally likely in each of their places
            let within = |places: f32| ((places - above) / (level + 1.0)).clamp(0.0, 1.0);
            let rank = above + 1.0 + level / 2.0;
            let top = scores.iter().copied().fold(f32::MIN, f32::max);
            let whole: f32 = scores.iter().map(|score| (score - top).exp()).sum();
            let chance = scores[*tile] - top - whole.ln();
            out.likelihood += chance;
            out.chances.push(chance);
            out.times.push(line.at);
            out.picks += 1;
            (out.first, out.top3, out.ranks) = (out.first + within(1.0), out.top3 + within(3.0), out.ranks + rank);
            out.each.push((learner.profile.total, rank));
        }
        if let Some(judge) = judge.as_deref_mut() {
            judge.take(line);
        }
        learner.take(favourites, line);
    }
    out
}
