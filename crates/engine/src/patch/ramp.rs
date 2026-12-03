//! The Ramp node, as Blender's Color Ramp (user, 2026-12-02): up to `MOST_STOPS` stops, each a place
//! along 0..1 and a colour (Hue, Saturation, Brightness), blended Constant, Linear or Ease. Its CPU twin
//! (`ramp_stops`, `ramp_colour`) draws the editor's gradient bar and picks a new stop's colour.

use super::*;

/// How many stops a Ramp has room for: each takes four of the patch's `PATCH_PARAMS` values.
pub const MOST_STOPS: usize = 8;
/// Where stop `k`'s values start among the Ramp's ports; before them are Stops and Blend.
const FIRST_STOP: usize = 2;
/// Its values per stop, in this order: Position, Hue, Saturation, Brightness.
pub const STOP_VALUES: usize = 4;
/// A Ramp from before stops could be placed: Colours, then a Hue and a Light per colour, four colours.
const OLD_PORTS: usize = 9;

/// The port of stop `stop`'s value `value` (0 Position, 1 Hue, 2 Saturation, 3 Brightness).
pub fn ramp_port(stop: usize, value: usize) -> usize {
    FIRST_STOP + stop * STOP_VALUES + value
}

/// The port of the number of stops in use.
pub const RAMP_STOPS: usize = 0;
/// The port of how the colours blend between stops (Constant, Linear, Ease).
pub const RAMP_BLEND: usize = 1;
/// Blend's three ways, in the order its steps run.
pub const RAMP_BLENDS: [&str; 3] = ["Constant", "Linear", "Ease"];

// Stops are looked up by place, never by their order in the ports: a stop dragged past its neighbour, a
// modulated Position, Dice or an A/B blend never needs the ports sorted (snapshots and mappings name
// them by position). Two stops at one place are a hard edge: the later one from there up.
pub(super) const RAMP_CODE: &str = "uniform stops: f32 = 2; // 2..8 step 1
uniform blend: f32 = 1; // 0..2 step 1
uniform position_1: f32 = 0.0;
uniform hue_1: f32 = 0.0;
uniform saturation_1: f32 = 0.0;
uniform brightness_1: f32 = 0.0;
uniform position_2: f32 = 1.0;
uniform hue_2: f32 = 0.0;
uniform saturation_2: f32 = 0.0;
uniform brightness_2: f32 = 1.0;
uniform position_3: f32 = 0.5;
uniform hue_3: f32 = 0.0;
uniform saturation_3: f32 = 0.0;
uniform brightness_3: f32 = 0.5;
uniform position_4: f32 = 0.5;
uniform hue_4: f32 = 0.0;
uniform saturation_4: f32 = 0.0;
uniform brightness_4: f32 = 0.5;
uniform position_5: f32 = 0.5;
uniform hue_5: f32 = 0.0;
uniform saturation_5: f32 = 0.0;
uniform brightness_5: f32 = 0.5;
uniform position_6: f32 = 0.5;
uniform hue_6: f32 = 0.0;
uniform saturation_6: f32 = 0.0;
uniform brightness_6: f32 = 0.5;
uniform position_7: f32 = 0.5;
uniform hue_7: f32 = 0.0;
uniform saturation_7: f32 = 0.0;
uniform brightness_7: f32 = 0.5;
uniform position_8: f32 = 0.5;
uniform hue_8: f32 = 0.0;
uniform saturation_8: f32 = 0.0;
uniform brightness_8: f32 = 0.5;
struct Around { below_at: f32, below: vec3f, above_at: f32, above: vec3f }
fn hsb(h: f32, s: f32, b: f32) -> vec3f {
    let k = clamp(abs(fract(h + vec3f(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, vec3f(0.0), vec3f(1.0));
    return b * mix(vec3f(1.0), k, s);
}
fn take(around: Around, t: f32, used: bool, at: f32, h: f32, s: f32, b: f32) -> Around {
    var near = around;
    if (!used) { return near; }
    if (at <= t && at >= near.below_at) { near.below_at = at; near.below = hsb(h, s, b); }
    if (at > t && at < near.above_at) { near.above_at = at; near.above = hsb(h, s, b); }
    return near;
}
fn node(uv: vec2f) -> vec3f {
    let t = clamp(dot(in_a(uv), vec3f(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    var near = Around(-1.0, vec3f(0.0), 2.0, vec3f(0.0));
    near = take(near, t, true, position_1, hue_1, saturation_1, brightness_1);
    near = take(near, t, true, position_2, hue_2, saturation_2, brightness_2);
    near = take(near, t, stops > 2.5, position_3, hue_3, saturation_3, brightness_3);
    near = take(near, t, stops > 3.5, position_4, hue_4, saturation_4, brightness_4);
    near = take(near, t, stops > 4.5, position_5, hue_5, saturation_5, brightness_5);
    near = take(near, t, stops > 5.5, position_6, hue_6, saturation_6, brightness_6);
    near = take(near, t, stops > 6.5, position_7, hue_7, saturation_7, brightness_7);
    near = take(near, t, stops > 7.5, position_8, hue_8, saturation_8, brightness_8);
    if (near.below_at < 0.0) { return near.above; }
    if (near.above_at > 1.5 || blend < 0.5) { return near.below; }
    var f = (t - near.below_at) / max(near.above_at - near.below_at, 1e-6);
    if (blend > 1.5) { f = smoothstep(0.0, 1.0, f); }
    return mix(near.below, near.above, f);
}";

/// One stop as it plays now: its place and its colour, RGB 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RampStop {
    pub at: f32,
    pub rgb: [f32; 3],
}

/// A Ramp node's stops in use, in port order, and its blend (0 Constant, 1 Linear, 2 Ease), at these signals.
pub fn ramp_stops(node: &Node, signals: &Signals) -> (Vec<RampStop>, usize) {
    let readings = node.readings();
    // Stops and Blend are steps: which one, from 0
    let step = |port: usize| {
        let value = node.ports.get(port).map_or(0.0, |port| port.param.at(signals));
        match readings.get(port) {
            Some(Reading::Steps(steps)) => steps.index(value),
            _ => 0,
        }
    };
    let count = (2 + step(RAMP_STOPS)).min(MOST_STOPS);
    let stops = (0..count)
        .map(|stop| {
            // as the uniforms get them: a modulated Hue is held to 0..1 there, not wrapped as a clip's colour is
            let value = |value: usize| node.ports.get(ramp_port(stop, value)).map_or(0.0, |port| port.param.at(signals));
            RampStop { at: value(0), rgb: crate::colour::rgb_of(value(1), value(2), value(3)) }
        })
        .collect();
    (stops, step(RAMP_BLEND).min(2))
}

/// The colour at `t` (0..1), as the node's WGSL works it out.
pub fn ramp_colour(stops: &[RampStop], blend: usize, t: f32) -> [f32; 3] {
    let below = stops.iter().filter(|stop| stop.at <= t).fold(None::<&RampStop>, |near, stop| match near {
        Some(near) if stop.at < near.at => Some(near),
        _ => Some(stop),
    });
    let above = stops.iter().filter(|stop| stop.at > t).fold(None::<&RampStop>, |near, stop| match near {
        Some(near) if stop.at >= near.at => Some(near),
        _ => Some(stop),
    });
    match (below, above) {
        (None, Some(above)) => above.rgb,
        (Some(below), Some(above)) if blend > 0 => {
            let f = (t - below.at) / (above.at - below.at).max(1e-6);
            let f = if blend == 2 { f * f * (3.0 - 2.0 * f) } else { f };
            std::array::from_fn(|i| below.rgb[i] + (above.rgb[i] - below.rgb[i]) * f)
        }
        (Some(below), _) => below.rgb,
        (None, None) => [0.0; 3],
    }
}

/// A Ramp of before 2026-12-02 (`OLD_PORTS` values: Colours, then each colour's Hue and Light, `wheel(hue)`
/// darkened to black below Light 0.5 and lightened to white above) as the stops that draw it: each old colour
/// as a stop, evenly spaced, Linear. Exact at rest; a modulated Hue or Light moves the new Hue or Brightness.
fn ramp_was_hue_and_light(node: &mut Node) {
    let old: Vec<Port> = std::mem::take(&mut node.ports);
    node.sync();
    let readings = node.readings();
    let values: Vec<f32> = old.iter().map(|port| port.param.value).collect();
    let new = ramp_values_from_old(&values, &readings);
    for (port, value) in node.ports.iter_mut().zip(&new) {
        port.param.value = *value;
    }
    // the old ports' modulation, Perform name and place among the shown values (which mappings count by) go
    // with them: Colours to Stops, each Hue to its Hue, each Light to its Brightness
    let carried = (0..4).flat_map(|stop| [(1 + 2 * stop, ramp_port(stop, 1)), (2 + 2 * stop, ramp_port(stop, 3))]);
    for (from, to) in [(0, RAMP_STOPS)].into_iter().chain(carried) {
        if let Some(port) = old.get(from) {
            node.ports[to] = Port { param: Param { value: new[to], ..port.param.clone() }, ..port.clone() };
        }
    }
}

/// The old Ramp's values (`OLD_PORTS`, as stored) as the new one's, for its ports and its snapshots.
fn ramp_values_from_old(old: &[f32], readings: &[Reading]) -> Vec<f32> {
    let at = |i: usize| old.get(i).copied().unwrap_or(0.0);
    // the old Colours was `2..4 step 1`
    let count = 2 + ((at(0).clamp(0.0, 1.0) * 2.0 + 0.5).floor() as usize).min(2);
    let mut new: Vec<f32> = node_defaults();
    new[RAMP_STOPS] = readings[RAMP_STOPS].from_units(count as f32).unwrap_or(0.0);
    new[RAMP_BLEND] = readings[RAMP_BLEND].from_units(1.0).unwrap_or(0.5);
    for stop in 0..4 {
        let (hue, light) = (at(1 + 2 * stop), at(2 + 2 * stop).clamp(0.0, 1.0));
        let third = 1.0 / 3.0;
        let wheel = [0.0, third, 2.0 * third].map(|shift| 0.5 + 0.5 * (std::f32::consts::TAU * (hue - shift)).cos());
        let rgb = wheel.map(|c| if light < 0.5 { c * light * 2.0 } else { c + (1.0 - c) * (light * 2.0 - 1.0) });
        let [h, s, b] = crate::colour::hsb_of(rgb);
        let place = if stop < count { stop as f32 / (count - 1) as f32 } else { 0.5 };
        new[ramp_port(stop, 0)..ramp_port(stop, 0) + STOP_VALUES].copy_from_slice(&[place, h, s, b]);
    }
    new
}

fn node_defaults() -> Vec<f32> {
    Node::new(0, RAMP_NODE, [0.0; 2]).ports.iter().map(|port| port.param.value).collect()
}

impl Patch {
    /// Rewrites every Ramp of before 2026-12-02 (`ramp_was_hue_and_light`), with its snapshots' values, so an
    /// old show draws as it did. Called by `Clip::mend`, which everything a file, the Agent or a favourite hands
    /// in goes through; a Ramp with the new count of ports is left alone, so it runs once.
    pub fn upgrade_ramps(&mut self) {
        let old: Vec<u32> =
            self.nodes.iter().filter(|node| node.kind == RAMP_NODE && node.ports.len() == OLD_PORTS).map(|n| n.id).collect();
        for id in old {
            let Some(node) = self.nodes.iter_mut().find(|node| node.id == id) else { continue };
            ramp_was_hue_and_light(node);
            let readings = node.readings();
            let snapshots = self.snapshots.iter_mut().flat_map(|snapshots| [&mut snapshots.a, &mut snapshots.b]).flatten();
            for snapshot in snapshots {
                if let Some(values) = snapshot.get_mut(&id).filter(|values| values.len() == OLD_PORTS) {
                    *values = ramp_values_from_old(values, &readings);
                }
            }
        }
    }
}

impl Patch {
    /// Puts a new stop on Ramp `id` at `at`, in the colour the ramp has there, so the picture does not change
    /// (Blender's add). It takes the first free stop's ports, so no other stop moves. None when it is full.
    pub fn add_ramp_stop(&mut self, id: u32, at: f32) -> Option<usize> {
        let node = self.nodes.iter_mut().find(|node| node.id == id && node.kind == RAMP_NODE)?;
        let (stops, blend) = ramp_stops(node, &Signals::default());
        let stop = stops.len();
        if stop >= MOST_STOPS {
            return None;
        }
        let at = at.clamp(0.0, 1.0);
        let [h, s, b] = crate::colour::hsb_of(ramp_colour(&stops, blend, at));
        for (value, x) in [at, h, s, b].into_iter().enumerate() {
            node.ports[ramp_port(stop, value)] = Port::new(x);
        }
        set_count(node, stop + 1);
        Some(stop)
    }

    /// Takes stop `stop` off Ramp `id`; the stops after it move one place down in the ports, with their
    /// modulation and Perform places, and in the snapshots. A Ramp keeps at least two. Mappings count the
    /// patch's shown values in order, so that order holds unless the stop gone had values shown, which moves
    /// the later mappings as Hide from Perform does.
    pub fn remove_ramp_stop(&mut self, id: u32, stop: usize) {
        let Some(node) = self.nodes.iter_mut().find(|node| node.id == id && node.kind == RAMP_NODE) else { return };
        let count = ramp_stops(node, &Signals::default()).0.len();
        if count <= 2 || stop >= count {
            return;
        }
        // out goes the stop, and a free slot with its defaults goes on the end, past every stop in use
        let (gone, last) = (ramp_port(stop, 0)..ramp_port(stop + 1, 0), ramp_port(MOST_STOPS - 1, 0)..ramp_port(MOST_STOPS, 0));
        let fresh = Node::new(0, RAMP_NODE, [0.0; 2]).ports;
        node.ports.drain(gone.clone());
        node.ports.extend(fresh[last.clone()].iter().cloned());
        set_count(node, count - 1);
        let (readings, defaults) = (node.readings(), node_defaults());
        let snapshots = self.snapshots.iter_mut().flat_map(|snapshots| [&mut snapshots.a, &mut snapshots.b]).flatten();
        for values in snapshots.filter_map(|snapshot| snapshot.get_mut(&id)).filter(|values| values.len() == defaults.len()) {
            values.drain(gone.clone());
            values.extend_from_slice(&defaults[last.clone()]);
            // a snapshot holds its own count of stops: one fewer only if the stop gone was one of them
            if let Reading::Steps(steps) = readings[RAMP_STOPS] {
                let had = 2 + steps.index(values[RAMP_STOPS]);
                if stop < had && had > 2 {
                    values[RAMP_STOPS] = steps.value(had - 3);
                }
            }
        }
    }

    /// Turns Ramp `id` round: each stop to the other end (Blender's Flip).
    pub fn flip_ramp(&mut self, id: u32) {
        let Some(node) = self.nodes.iter_mut().find(|node| node.id == id && node.kind == RAMP_NODE) else { return };
        for stop in 0..MOST_STOPS {
            let at = &mut node.ports[ramp_port(stop, 0)].param.value;
            *at = 1.0 - *at;
        }
    }
}

/// Sets how many stops are in use.
fn set_count(node: &mut Node, count: usize) {
    let reading = node.readings()[RAMP_STOPS];
    node.ports[RAMP_STOPS].param.value = reading.from_units(count as f32).unwrap_or(0.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(at: f32, grey: f32) -> RampStop {
        RampStop { at, rgb: [grey; 3] }
    }

    #[test]
    fn stops_are_found_by_place_and_two_at_one_place_are_a_hard_edge() {
        // out of order in the ports
        let stops = [stop(1.0, 1.0), stop(0.0, 0.0), stop(0.5, 0.2), stop(0.5, 0.8)];
        assert_eq!(ramp_colour(&stops, 1, 0.25)[0], 0.1, "black to the first stop at 0.5");
        assert_eq!(ramp_colour(&stops, 1, 0.5)[0], 0.8, "at the edge the later stop");
        assert!((ramp_colour(&stops, 1, 0.75)[0] - 0.9).abs() < 1e-6, "from the later stop on to white");
        assert_eq!(ramp_colour(&stops, 0, 0.75)[0], 0.8, "Constant holds the stop below");
        assert!(ramp_colour(&stops, 2, 0.6)[0] < ramp_colour(&stops, 1, 0.6)[0], "Ease starts slower");
        let inside = [stop(0.3, 0.4), stop(0.7, 0.6)];
        assert_eq!((ramp_colour(&inside, 1, 0.1)[0], ramp_colour(&inside, 1, 0.9)[0]), (0.4, 0.6), "the ends hold");
    }

    #[test]
    fn an_old_ramp_becomes_stops_that_draw_it_as_it_was() {
        let mut node = Node::new(7, RAMP_NODE, [0.0; 2]);
        // Colours 3, then (hue, light) twice dark-to-lit and one mid; one Hue modulated and shown in Perform
        let old = [0.5, 0.55, 0.0, 0.3, 0.5, 0.9, 0.85, 0.2, 0.7];
        node.ports = old.iter().map(|value| Port::new(*value)).collect();
        node.ports[3].exposed = true;
        let mut patch = Patch { nodes: vec![node], ..Patch::default() };
        let mut snapshot = Snapshot::new();
        snapshot.insert(7, old.to_vec());
        patch.snapshots = Some(Snapshots { a: Some(snapshot), ..Snapshots::default() });
        patch.upgrade_ramps();
        let node = &patch.nodes[0];
        assert_eq!(node.ports.len(), node.params().len());
        assert!(node.ports[ramp_port(1, 1)].exposed, "the old second Hue's place in Perform is the new second Hue's");
        let (stops, blend) = ramp_stops(node, &Signals::default());
        assert_eq!((stops.len(), blend), (3, 1));
        let wheel = |hue: f32| [0.0, 1.0 / 3.0, 2.0 / 3.0].map(|shift: f32| 0.5 + 0.5 * (std::f32::consts::TAU * (hue - shift)).cos());
        assert_eq!(stops[0].rgb, [0.0; 3], "Light 0 is black");
        let mid = ramp_colour(&stops, blend, 0.5);
        assert!(mid.iter().zip(wheel(0.3)).all(|(a, b)| (a - b).abs() < 1e-4), "Light 0.5 is the wheel's colour: {mid:?}");
        let lit = ramp_colour(&stops, blend, 1.0);
        let white = wheel(0.9).map(|c| c + (1.0 - c) * 0.7);
        assert!(lit.iter().zip(white).all(|(a, b)| (a - b).abs() < 1e-4), "Light 0.85 is lightened: {lit:?}");
        let values = &patch.snapshots.as_ref().unwrap().a.as_ref().unwrap()[&7];
        let ports: Vec<f32> = node.ports.iter().map(|port| port.param.value).collect();
        assert_eq!(values, &ports, "the snapshot is turned as the ports are");
        let again = patch.clone();
        patch.upgrade_ramps();
        assert_eq!(patch, again, "once only");
    }

    #[test]
    fn a_stop_added_keeps_the_picture_and_one_removed_takes_its_ports_with_it() {
        let mut patch = Patch { nodes: vec![Node::new(3, RAMP_NODE, [0.0; 2])], ..Patch::default() };
        let colours = |patch: &Patch| ramp_stops(&patch.nodes[0], &Signals::default()).0;
        assert_eq!(patch.add_ramp_stop(3, 0.25), Some(2));
        let stops = colours(&patch);
        assert_eq!((stops.len(), stops[2].at), (3, 0.25));
        assert!((stops[2].rgb[0] - 0.25).abs() < 1e-4, "grey a quarter of the way from black to white");
        patch.nodes[0].ports[ramp_port(2, 0)].exposed = true;
        patch.add_ramp_stop(3, 0.75);
        let mut snapshot = Snapshot::new();
        snapshot.insert(3, patch.nodes[0].ports.iter().map(|port| port.param.value).collect());
        patch.snapshots = Some(Snapshots { a: Some(snapshot), ..Snapshots::default() });
        patch.remove_ramp_stop(3, 1);
        let stops = colours(&patch);
        assert_eq!(stops.iter().map(|stop| stop.at).collect::<Vec<_>>(), [0.0, 0.25, 0.75], "the white stop is gone");
        assert!(patch.nodes[0].ports[ramp_port(1, 0)].exposed, "the quarter's port went with it");
        assert_eq!(patch.nodes[0].ports.len(), patch.nodes[0].params().len());
        let ports: Vec<f32> = patch.nodes[0].ports.iter().map(|port| port.param.value).collect();
        assert_eq!(patch.snapshots.as_ref().unwrap().a.as_ref().unwrap()[&3], ports, "and in the snapshot");
        patch.remove_ramp_stop(3, 0);
        patch.remove_ramp_stop(3, 0);
        assert_eq!(colours(&patch).len(), 2, "two stay");
    }
}
