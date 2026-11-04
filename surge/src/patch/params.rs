//! The parameters of a Surge patch, in the order SurgePatch's constructor makes them: their
//! streaming names, where each sits (global, or scene A or B and its place among the scene's
//! 273), and what Surge holds for one the patch's XML does not name.
//!
//! The order matters, as Surge reads the XML by walking this list: each parameter is looked for
//! after the element the one before it was found at, then from the top. A streaming name is a
//! prefix and a name: `a_` or `b_` for a scene, then `osc1_`, `filter1_`, `env1_` (amp; `env2_`
//! filter) or `fx1_` for a group, then the name the constructor gives (`type`, `param0`, `p0`,
//! `lfo0_shape`). The four send returns, the global volume, the scene and FX switches and
//! the 16 FX slots (type, then p0 to p11) come first; then each scene's 273; then `character`.
//!
//! What Surge holds for a parameter its XML does not name is init_default_values' value after the
//! patch Surge starts with (Init Saw: three Classic oscillators, no effects), read from Surge itself
//! by `surge-host defaults` into defaults.tsv beside this file, with the attributes Surge saves the
//! parameter with, which say what it can do: `extend_range` written means it can be extended,
//! `deactivated` that it can be deactivated, `deform_type` that it has deform options, `porta_*`
//! that it is the portamento. An oscillator's parameters are there as a Classic oscillator's, as
//! that is what they are while a patch is read (an oscillator takes its own type's only after the
//! XML is read); an effect's are not, as Surge makes every effect parameter a plain integer of no
//! type while it reads, and so they default to integer 0 with none of those abilities.
//!
//! What a parameter is once its oscillator or effect has its type is in ranges.tsv, read from
//! Surge by `surge-host ranges`: each effect parameter's value type and the range loadFx holds
//! it to, plain and extended, by effect type (and by Airwindows effect), and each oscillator
//! parameter's value type, by oscillator type. Both tables are Surge XT's of the 1.4.0 nightly of
//! 2 November 2026, and are written again from a newer one by the same commands.

use super::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

pub const N_SCENE_PARAMS: usize = 273;
pub const N_GLOBAL_PARAMS: usize = 11 + 16 * 13;
pub const N_PARAMS: usize = N_GLOBAL_PARAMS + 2 * N_SCENE_PARAMS + 1;

/// One parameter of the list.
#[derive(Clone, Debug)]
pub struct Spec {
    pub name: String,
    /// 0 for a global parameter, 1 for scene A, 2 for scene B, as Surge numbers them.
    pub scene: usize,
    /// Its place among its scene's 273, or in the whole list for a global one: the destination
    /// a modulation routing onto it is stored by.
    pub id: usize,
    /// The value type Surge reads a value of no `type` attribute as: 0 integer, 1 boolean (read
    /// as an integer), 2 float.
    pub valtype: i32,
    pub default: Value,
    pub can_extend: bool,
    pub can_deactivate: bool,
    pub has_deform: bool,
    pub has_porta: bool,
    /// The flags held before the XML is read, as defaults.tsv has them: extend_range,
    /// deactivated, deform_type, and the portamento's four.
    pub extend_range: bool,
    pub deactivated: bool,
    pub deform_type: i32,
    pub porta: (bool, bool, bool, i32),
}

/// The 12 parameters of each LFO, after its `lfoN_` prefix.
pub const LFO_PARAMS: [&str; 13] = [
    "shape",
    "rate",
    "phase",
    "magnitude",
    "deform",
    "trigmode",
    "unipolar",
    "delay",
    "attack",
    "hold",
    "decay",
    "sustain",
    "release",
];

/// The parameters of an envelope, after its `envN_` prefix.
pub const ENV_PARAMS: [&str; 8] =
    ["attack", "attack_shape", "decay", "decay_shape", "sustain", "release", "release_shape", "mode"];

/// The streaming names in Surge's order, each with its scene and its id within the scene.
fn names() -> Vec<(String, usize, usize)> {
    let mut out = Vec::with_capacity(N_PARAMS);
    for n in ["volume_FX1", "volume_FX2", "volume_FX3", "volume_FX4", "volume", "scene_active", "scenemode"] {
        out.push(n.to_string());
    }
    for n in ["splitkey", "fx_disable", "polylimit", "fx_bypass"] {
        out.push(n.to_string());
    }
    for fx in 1..=16 {
        out.push(format!("fx{fx}_type"));
        for p in 0..12 {
            out.push(format!("fx{fx}_p{p}"));
        }
    }
    let mut list: Vec<(String, usize, usize)> = out.into_iter().enumerate().map(|(i, n)| (n, 0, i)).collect();
    for scene in 1..=2 {
        let s = if scene == 1 { "a" } else { "b" };
        let mut sc = Vec::new();
        sc.extend(["octave", "pitch", "portamento"].map(|n| format!("{s}_{n}")));
        for o in 1..=3 {
            sc.extend(["type", "octave", "pitch"].map(|n| format!("{s}_osc{o}_{n}")));
            sc.extend((0..7).map(|i| format!("{s}_osc{o}_param{i}")));
            sc.extend(["keytrack", "retrigger"].map(|n| format!("{s}_osc{o}_{n}")));
        }
        sc.extend(
            ["polymode", "fm_switch", "fm_depth", "drift", "noisecol", "ktrkroot", "volume", "pan", "pan2"]
                .map(|n| format!("{s}_{n}")),
        );
        sc.extend((1..=4).map(|i| format!("{s}_send_fx_{i}")));
        for src in ["o1", "o2", "o3", "ring12", "ring23", "noise"] {
            sc.extend(["level", "mute", "solo", "route"].map(|n| format!("{s}_{n}_{src}")));
        }
        sc.extend(
            [
                "level_pfg",
                "pbrange_up",
                "pbrange_dn",
                "vca_level",
                "vca_velsense",
                "feedback",
                "fb_config",
                "f_balance",
                "lowcut",
                "ws_type",
                "ws_drive",
            ]
            .map(|n| format!("{s}_{n}")),
        );
        for f in 1..=2 {
            sc.extend(["type", "subtype", "cutoff"].map(|n| format!("{s}_filter{f}_{n}")));
            if f == 2 {
                sc.push(format!("{s}_f2_cf_is_offset"));
            }
            sc.push(format!("{s}_filter{f}_resonance"));
            if f == 2 {
                sc.push(format!("{s}_f2_link_resonance"));
            }
            sc.extend(["envmod", "keytrack"].map(|n| format!("{s}_filter{f}_{n}")));
        }
        for e in 1..=2 {
            sc.extend(ENV_PARAMS.map(|n| format!("{s}_env{e}_{n}")));
        }
        for l in 0..12 {
            sc.extend(LFO_PARAMS.map(|n| format!("{s}_lfo{l}_{n}")));
        }
        assert_eq!(sc.len(), N_SCENE_PARAMS);
        list.extend(sc.into_iter().enumerate().map(|(i, n)| (n, scene, i)));
    }
    list.push(("character".to_string(), 0, N_GLOBAL_PARAMS + 2 * N_SCENE_PARAMS));
    list
}

/// One line of defaults.tsv: value type, value, and attributes.
struct Default {
    valtype: i32,
    value: Value,
    attrs: HashMap<String, i32>,
}

fn defaults() -> HashMap<String, Default> {
    let mut out = HashMap::new();
    for line in include_str!("defaults.tsv").lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        let valtype: i32 = f[1].parse().unwrap();
        let value = if valtype == 2 {
            Value::Float(f[2].parse::<f64>().unwrap() as f32)
        } else {
            Value::Int(f[2].parse().unwrap())
        };
        let attrs = f
            .get(3)
            .unwrap_or(&"")
            .split(' ')
            .filter(|a| !a.is_empty())
            .map(|a| {
                let (k, v) = a.split_once('=').unwrap();
                (k.to_string(), v.parse().unwrap())
            })
            .collect();
        out.insert(f[0].to_string(), Default { valtype, value, attrs });
    }
    out
}

/// Every parameter, in Surge's order.
pub fn specs() -> &'static [Spec] {
    static SPECS: OnceLock<Vec<Spec>> = OnceLock::new();
    SPECS.get_or_init(|| {
        let table = defaults();
        let none = Default { valtype: 0, value: Value::Int(0), attrs: HashMap::new() };
        names()
            .into_iter()
            .map(|(name, scene, id)| {
                let d = table.get(&name).unwrap_or(&none);
                let a = |k: &str| d.attrs.get(k).copied();
                Spec {
                    scene,
                    id,
                    valtype: d.valtype,
                    default: d.value,
                    can_extend: a("extend_range").is_some(),
                    can_deactivate: a("deactivated").is_some(),
                    has_deform: a("deform_type").is_some(),
                    has_porta: a("porta_curve").is_some(),
                    extend_range: a("extend_range") == Some(1),
                    deactivated: a("deactivated").is_none_or(|v| v == 1),
                    deform_type: a("deform_type").unwrap_or(0),
                    porta: (
                        a("porta_const_rate") == Some(1),
                        a("porta_gliss") == Some(1),
                        a("porta_retrigger") == Some(1),
                        a("porta_curve").unwrap_or(0),
                    ),
                    name,
                }
            })
            .collect()
    })
}

/// An effect parameter's value type and the range Surge's loadFx holds it to, unextended and
/// extended (none for a parameter of no type), as ranges.tsv has them.
#[derive(Clone, Copy, Debug)]
pub struct FxRange {
    pub valtype: i32,
    pub plain: Option<(Value, Value)>,
    pub extended: Option<(Value, Value)>,
}

struct Ranges {
    fx: HashMap<(i32, i32, usize), FxRange>,
    osc: HashMap<(i32, usize), i32>,
}

fn ranges() -> &'static Ranges {
    static RANGES: OnceLock<Ranges> = OnceLock::new();
    RANGES.get_or_init(|| {
        let mut r = Ranges { fx: HashMap::new(), osc: HashMap::new() };
        for line in include_str!("ranges.tsv").lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
            let f: Vec<&str> = line.split('\t').collect();
            if f[0] == "osc" {
                r.osc.insert((f[1].parse().unwrap(), f[2].parse().unwrap()), f[3].parse().unwrap());
                continue;
            }
            let valtype: i32 = f[4].parse().unwrap();
            let v = |s: &str| -> Option<Value> {
                if s == "-" {
                    None
                } else if valtype == 2 {
                    Some(Value::Float(s.parse::<f64>().unwrap() as f32))
                } else {
                    Some(Value::Int(s.parse().unwrap()))
                }
            };
            let pair = |a: &str, b: &str| v(a).zip(v(b));
            r.fx.insert(
                (f[1].parse().unwrap(), f[2].parse().unwrap(), f[3].parse().unwrap()),
                FxRange { valtype, plain: pair(f[5], f[6]), extended: pair(f[7], f[8]) },
            );
        }
        r
    })
}

/// An effect parameter's type and range, by effect type, Airwindows effect (-1 for any other
/// type) and parameter.
pub fn fx_range(kind: i32, sub: i32, param: usize) -> Option<FxRange> {
    ranges().fx.get(&(kind, sub, param)).copied()
}

/// An oscillator parameter's value type, by oscillator type and parameter.
pub fn osc_valtype(kind: i32, param: usize) -> Option<i32> {
    ranges().osc.get(&(kind, param)).copied()
}

/// The place of each parameter in the list, by streaming name.
pub fn index() -> &'static HashMap<String, usize> {
    static INDEX: OnceLock<HashMap<String, usize>> = OnceLock::new();
    INDEX.get_or_init(|| specs().iter().enumerate().map(|(i, s)| (s.name.clone(), i)).collect())
}
