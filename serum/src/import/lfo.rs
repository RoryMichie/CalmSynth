//! A Serum LFO as an MSEG: its points, each segment's curve as the MSEG's curved segment, its
//! rate as lengths in seconds, its mode (serum-notes/serum-preset.md, sections 2.4 and 2.5).

use super::{Builder, Curve, Step, Target, p};
use crate::patch::{Lfo, Patch};

/// Serum's tempo lengths for a synced LFO, in bars, where the rate knob is at or past each
/// (read from the host's display at steps of 0.001).
const SYNCED: [(f64, f64); 15] = [
    (0.0, 32.0),
    (0.060, 16.0),
    (0.131, 8.0),
    (0.203, 4.0),
    (0.274, 2.0),
    (0.346, 1.0),
    (0.417, 0.5),
    (0.489, 0.25),
    (0.560, 0.125),
    (0.631, 0.0625),
    (0.703, 1.0 / 32.0),
    (0.774, 1.0 / 64.0),
    (0.846, 1.0 / 128.0),
    (0.917, 1.0 / 256.0),
    (0.989, 1.0 / 512.0),
];

/// Serum's LFO delay and rise, in bars, where the knob is at or past each (the host's display at
/// steps of 0.01): measured, the delay holds and the rise fades in over just these lengths.
const TIMES: [(f64, f64); 15] = [
    (0.0, 0.0),
    (0.06, 1.0 / 256.0),
    (0.14, 1.0 / 128.0),
    (0.21, 1.0 / 64.0),
    (0.28, 1.0 / 32.0),
    (0.35, 1.0 / 16.0),
    (0.42, 0.125),
    (0.49, 0.25),
    (0.56, 0.5),
    (0.64, 1.0),
    (0.71, 2.0),
    (0.78, 4.0),
    (0.85, 8.0),
    (0.92, 16.0),
    (0.99, 32.0),
];

/// A delay's or rise's knob as seconds at 120 BPM, a bar 2 s.
fn time(k: f64) -> f64 {
    TIMES.iter().rev().find(|(at, _)| k >= *at - 1e-6).map_or(0.0, |t| t.1) * 2.0
}

/// An LFO's cycle in seconds at 120 BPM, a bar 2 s; and whether it follows the tempo.
pub(super) fn cycle(lfo: &Lfo, rate: f64) -> (f64, bool) {
    if lfo.flags.free {
        // 100 k^4 Hz.
        return (1.0 / (100.0 * rate.powi(4)).max(0.001), false);
    }
    let bars = SYNCED.iter().rev().find(|(at, _)| rate >= *at - 1e-6).map_or(1.0, |s| s.1);
    let mut seconds = bars * 2.0;
    // With both set, the dotted holds (measured: 0.373 s where a quarter bar is 0.5).
    if lfo.flags.dotted {
        seconds *= 0.75;
    } else if lfo.flags.triplet {
        seconds *= 2.0 / 3.0;
    }
    (seconds, true)
}

/// The MSEG's halfway for a Serum curve c: (1 - c)^2.5 / (c^2.5 + (1 - c)^2.5).
pub(super) fn halfway(c: f64) -> f64 {
    let c = c.clamp(0.001, 0.999);
    let (a, b) = ((1.0 - c).powf(2.5), c.powf(2.5));
    a / (a + b)
}

/// Makes the LFO, and gives the target its rate knob sets where a slot moves it: the MSEG's
/// speed, by the ratio of the cycle at rest to the cycle at the knob's value.
pub(super) fn make(b: &mut Builder, name: &str, n_lfo: usize, lfo: &Lfo, patch: &Patch) -> Option<Target> {
    let rate_name = format!("LFO{} Rate", n_lfo + 1);
    let (seconds, synced) = cycle(lfo, p(patch, &rate_name));
    b.add("mseg", name, Some(lfo.flags.retrigger || lfo.flags.envelope));
    b.setting(name, "range", "0 to 1");
    b.setting(name, "mode", if lfo.flags.envelope { "oneshot" } else { "loop" });
    b.setting(name, "retrigger", if lfo.flags.retrigger || lfo.flags.envelope { "every note" } else { "free running" });
    b.setting(name, "tempo sync", if synced { "on" } else { "off" });
    b.setting(name, "edge smoothing", "none");
    // A one-shot LFO's delay is its shape begun that much later: its first level held so long.
    let delay = time(f64::from(patch.params[281 + n_lfo]));
    let held = lfo.flags.envelope && delay > 0.0;
    // A one-shot ends holding the value its shape reaches at the cycle's end from the left: a
    // jump at the very end, two points at 1, is not held (measured: BASS - Mist 08's envelope
    // LFO rises to 1 and drops to 0 at its end, and Serum's oscillator under it sounds on).
    let points: &[_] = match lfo.points.iter().position(|pt| pt.x >= 1.0 - 1e-9) {
        Some(end) if lfo.flags.envelope => &lfo.points[..=end],
        _ => &lfo.points,
    };
    b.setting(name, "points", &(points.len() + usize::from(held)).to_string());
    if held {
        b.set(name, "point 1 start", points[0].value);
        b.set(name, "point 1 length", delay);
        b.setting(name, "point 1 curve", "linear");
    }
    for (i, pt) in points.iter().enumerate() {
        let label = i + 1 + usize::from(held);
        let next = points.get(i + 1).map_or(1.0, |q| q.x);
        // A jump, two points at one x, is a segment as short as the MSEG allows.
        let length = ((next - pt.x).max(0.0) * seconds).max(1e-5);
        b.set(name, &format!("point {label} start"), pt.value);
        b.set(name, &format!("point {label} length"), length);
        if (pt.curve - 0.5).abs() < 0.005 {
            b.setting(name, &format!("point {label} curve"), "linear");
        } else {
            b.setting(name, &format!("point {label} curve"), "curved");
            b.set(name, &format!("point {label} halfway"), halfway(pt.curve));
        }
    }
    let rate_index = super::index(&rate_name);
    let moved = patch.mods.iter().any(|m| m.destination as usize == rate_index);
    let target = moved.then(|| {
        // The ratio of the cycle at rest to the cycle at the knob: a synced rate's lengths a
        // staircase, held from each step to the next as Serum holds them; a free rate at 65
        // points of the knob, in straight lines between.
        let points: Vec<(f64, f64)> = if synced {
            SYNCED.iter().map(|&(at, _)| (at, seconds / cycle(lfo, at).0)).collect()
        } else {
            (0..=64)
                .map(|i| {
                    let k = i as f64 / 64.0;
                    (k, seconds / cycle(lfo, k).0)
                })
                .collect()
        };
        let points = Box::leak(points.into_boxed_slice());
        let curve = if synced { Curve::Stair(points) } else { Curve::Points(points) };
        Target { module: name.into(), input: "speed".into(), curve, offset: 0.0 }
    });
    target
}

/// The module an LFO's slots take it from: the LFO itself, or where it has a rise, or a delay
/// while it loops, the LFO through a gain that a one-shot fade opens. Serum fades the LFO's own
/// level from 0, whatever the slot (measured: under a bipolar slot the pitch begins at the
/// slot's bottom and rises to its middle), in a straight line over the rise.
fn faded_only(b: &mut Builder, name: &str, n_lfo: usize, lfo: &Lfo, patch: &Patch) -> String {
    let (delay, rise) = (time(f64::from(patch.params[281 + n_lfo])), time(f64::from(patch.params[273 + n_lfo])));
    let wait = if lfo.flags.envelope { 0.0 } else { delay };
    if wait <= 0.0 && rise <= 0.0 {
        return name.into();
    }
    let fade = format!("{name} fade");
    b.add("mseg", &fade, Some(true));
    b.setting(&fade, "range", "0 to 1");
    b.setting(&fade, "mode", "oneshot");
    b.setting(&fade, "retrigger", "every note");
    b.setting(&fade, "tempo sync", if lfo.flags.free { "off" } else { "on" });
    b.setting(&fade, "edge smoothing", "none");
    b.setting(&fade, "points", "3");
    for (i, (start, length)) in [(0.0, wait.max(1e-5)), (0.0, rise.max(1e-5)), (1.0, 1e-5)].into_iter().enumerate() {
        b.set(&fade, &format!("point {} start", i + 1), start);
        b.set(&fade, &format!("point {} length", i + 1), length);
        b.setting(&fade, &format!("point {} curve", i + 1), "linear");
    }
    let out = format!("{name} faded");
    b.add("gain", &out, None);
    b.connect(name, "audio", &out, "audio");
    b.modulate(&fade, "audio", &out, "amplitude", 0.0, 1.0, &format!("{fade} in"));
    if delay > 0.0 && !lfo.flags.envelope {
        b.say(format!("{name}: its delay holds it silent and then it fades in, but it runs from the note, where Serum's begins after the delay."));
    }
    out
}

/// The module an LFO's slots take it from: the LFO, faded in as its delay and rise say, and
/// smoothed. Serum's smoothing is a one-pole low pass, the same rising as falling and at any
/// size of step, its time constant 2.446 ms / ((1 - k)^2 + 0.001): 2.4 ms at none, 9.7 at a
/// half, 105 at 0.85, 2.44 s at full (measured on a square into a fine tune small enough not to
/// clip it, at 14 settings each within 2 percent). Made as the core filter's 6 dB low pass at
/// 1 / (2 pi tau) Hz. A square at a full fine tune clips, which first read as a two-pole.
pub(super) fn faded(
    b: &mut Builder,
    name: &str,
    n_lfo: usize,
    lfo: &Lfo,
    patch: &Patch,
    targets: &mut super::Targets,
) -> String {
    let from = faded_only(b, name, n_lfo, lfo, patch);
    let index = if n_lfo < 4 { 223 + n_lfo } else { 260 + n_lfo };
    let k = f64::from(patch.params[index]);
    let moved = patch.mods.iter().any(|m| m.destination as usize == index);
    if k < 0.005 && !moved {
        return from;
    }
    let out = format!("{name} smoothed");
    let oneshot = lfo.flags.envelope.then(|| name.to_string());
    smoother(b, &out, &from, index, 1.0, oneshot.as_deref(), targets);
    b.smoothed.insert(out.clone(), (from, index, oneshot));
    out
}

/// The one-pole low pass `out` of `from`, its cutoff 1 / (2 pi tau) times `quicken` as
/// parameter `index` sets it. Where the LFO is a oneshot, its cutoff falls to nothing, so that
/// it holds still, once the LFO has played through: Serum stops a oneshot's smoothing with it
/// (measured: PLUCK - Pika's LFO 2, a spike into a level, holds where it had smoothed to at the
/// end of its cycle, within 3 percent to 200 ms, where it fell on before).
fn smoother(
    b: &mut Builder,
    out: &str,
    from: &str,
    index: usize,
    quicken: f64,
    oneshot: Option<&str>,
    targets: &mut super::Targets,
) {
    let cutoffs: Vec<(f64, f64)> = (0..=128)
        .map(|i| {
            let k = i as f64 / 128.0;
            (k, quicken * ((1.0 - k).powi(2) + 0.001) / (std::f64::consts::TAU * 0.002446))
        })
        .collect();
    b.add("filter", out, None);
    b.setting(out, "response", "low pass 6 dB");
    b.connect(from, "audio", out, "audio");
    super::put(
        targets,
        index,
        Target {
            module: out.into(),
            input: "cutoff".into(),
            curve: Curve::Points(Box::leak(cutoffs.into_boxed_slice())),
            offset: 0.0,
        },
    );
    if let Some(lfo) = oneshot {
        let stops = format!("{out} stops");
        b.modulate(lfo, "ended", out, "cutoff", 1.0, 0.0, &stops);
        b.step(Step::Combines { modulation: stops, multiplies: true });
    }
}

/// A twin of the smoothed LFO `smoothed` four times as quick, made once, which Serum's
/// oscillators' volumes take: a square into Osc A's volume or the sub's falls with a time
/// constant of 2.6 ms at a smoothing of half and 27 at 0.85, where into a fine tune, a filter's
/// cutoff, the noise's level, a pan, or the distortion's drive it is 9.75 and 104 (measured;
/// Osc A's volume 9.3 dB heard from Serum at the slower and 0.3 at the quicker).
pub(super) fn quicker(b: &mut Builder, smoothed: &str, targets: &mut super::Targets) -> String {
    let out = format!("{smoothed} quickly");
    if !b.names.contains(&out) {
        let (from, index, oneshot) = b.smoothed[smoothed].clone();
        smoother(b, &out, &from, index, 4.0, oneshot.as_deref(), targets);
    }
    out
}
