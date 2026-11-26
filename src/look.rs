//! The film's look: the finishing pass laid over every frame of the picture
//! (tone, grade, bloom and halation, lens, grain, gate weave, texture,
//! drawings per second, shutter, matte). It is DOCUMENT DATA, kept with the
//! palette as `settings.theme.look` and set through `set_theme {look}`: the
//! renderer (`21-look.js`) finishes whatever it is given and holds no look of
//! its own. A preset is a starting point written into the document as plain
//! values, so the film keeps its look even if a preset changes later.

use crate::json::Value;

/// One numeric field of the look and the values it may take.
struct Field {
    name: &'static str,
    min: f64,
    max: f64,
}

const fn f(name: &'static str, min: f64, max: f64) -> Field {
    Field { name, min, max }
}

/// The groups of the look: every key in a group is a number in its range.
const GROUPS: &[(&str, &[Field])] = &[
    // the print curve: lifted blacks, a soft shoulder from `knee`, S-contrast, warm-high / cool-low split
    ("tone", &[f("lift", 0.0, 0.15), f("knee", 0.5, 1.0), f("contrast", 0.0, 0.5), f("split", -0.1, 0.1)]),
    // exposure in stops; contrast, saturation and warmth -1…1 around the picture as drawn
    ("grade", &[f("exposure", -1.0, 1.0), f("contrast", -0.5, 0.5), f("saturation", -1.0, 1.0), f("warmth", -1.0, 1.0)]),
    // glow from what is brighter than `threshold`; halation tints that glow warm red-orange
    ("bloom", &[f("threshold", 0.0, 1.0), f("intensity", 0.0, 2.0), f("radius", 0.0, 1.0), f("halation", 0.0, 1.0)]),
    // chromatic: colour fringe in px at 1080 in the corners; distortion: barrel bow; vignette: darker corners
    ("lens", &[f("chromatic", 0.0, 4.0), f("distortion", 0.0, 0.05), f("vignette", 0.0, 1.0)]),
    // amount; size in px at 1080; hold: frames one grain pattern stays (1000 = a static paper fibre); chroma: colour noise
    ("grain", &[f("amount", 0.0, 0.3), f("size", 0.5, 4.0), f("hold", 1.0, 1000.0), f("chroma", 0.0, 1.0)]),
    // a 180° shutter is {angle: 180, samples: 8}: each frame the average of `samples` draws while the shutter is open
    ("shutter", &[f("angle", 1.0, 360.0), f("samples", 2.0, 16.0)]),
];

/// Single numbers: gate weave in px at 1080; drawings per second (12 = on
/// twos; 0 = every frame); a matte's aspect ratio (2.39 = scope bars; 0 = none).
const SCALARS: &[Field] = &[f("weave", 0.0, 3.0), f("hold", 0.0, 30.0), f("matte", 0.0, 3.0)];

/// A texture laid over the picture: its kind and how strongly.
const TEXTURES: &[&str] = &["paper", "scanlines", "halftone"];

#[derive(Debug)]
pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub json: &'static str,
}

/// Starting points. Motion blur (shutter) and gate weave stay off in every
/// one but the looks that are made of them: they are the film's choice.
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "film",
        description: "photographed, not rendered: print tone, soft halation, a little lens, fine grain",
        json: r#"{"tone": {"lift": 0.035, "knee": 0.72, "contrast": 0.12, "split": 0.02},
          "grade": {"contrast": 0.04, "saturation": -0.06},
          "bloom": {"threshold": 0.8, "intensity": 0.35, "radius": 0.6, "halation": 0.25},
          "lens": {"chromatic": 0.6, "distortion": 0.006, "vignette": 0.3},
          "grain": {"amount": 0.045, "size": 1.4}}"#,
    },
    Preset {
        name: "golden",
        description: "golden hour: warm highlights, cool shadows, a stronger glow around the light",
        json: r#"{"tone": {"lift": 0.03, "knee": 0.7, "contrast": 0.1, "split": 0.045},
          "grade": {"contrast": 0.03, "saturation": 0.04, "warmth": 0.35},
          "bloom": {"threshold": 0.72, "intensity": 0.5, "radius": 0.7, "halation": 0.4},
          "lens": {"chromatic": 0.5, "distortion": 0.006, "vignette": 0.32},
          "grain": {"amount": 0.04, "size": 1.4}}"#,
    },
    Preset {
        name: "monochrome",
        description: "black and white: deep contrast, heavier grain, dark corners",
        json: r#"{"tone": {"lift": 0.02, "knee": 0.7, "contrast": 0.22},
          "grade": {"contrast": 0.16, "saturation": -1},
          "bloom": {"threshold": 0.85, "intensity": 0.2, "radius": 0.5},
          "lens": {"chromatic": 0.3, "distortion": 0.008, "vignette": 0.5},
          "grain": {"amount": 0.08, "size": 1.6}}"#,
    },
    Preset {
        name: "silent",
        description: "a silent-era print: sepia, 16 drawings a second, gate weave, coarse grain",
        json: r#"{"tone": {"lift": 0.05, "knee": 0.68, "contrast": 0.18},
          "grade": {"contrast": 0.1, "saturation": -0.85, "warmth": 0.3},
          "lens": {"distortion": 0.012, "vignette": 0.6},
          "grain": {"amount": 0.11, "size": 2},
          "weave": 0.9, "hold": 16}"#,
    },
    Preset {
        name: "storybook",
        description: "pastel picture book: soft contrast, paper fibre, light grain",
        json: r#"{"tone": {"lift": 0.05, "knee": 0.78},
          "grade": {"exposure": 0.05, "contrast": -0.06, "saturation": -0.12},
          "bloom": {"threshold": 0.8, "intensity": 0.25, "radius": 0.8},
          "lens": {"vignette": 0.15},
          "grain": {"amount": 0.02, "size": 1.6},
          "texture": {"kind": "paper", "amount": 0.5}}"#,
    },
    Preset {
        name: "paper",
        description: "cut paper and stop motion: 12 drawings a second, static fibre",
        json: r#"{"grade": {"contrast": 0.04},
          "lens": {"vignette": 0.1},
          "grain": {"amount": 0.04, "size": 2.2, "hold": 1000},
          "texture": {"kind": "paper", "amount": 0.55},
          "hold": 12}"#,
    },
    Preset {
        name: "ink",
        description: "hand-printed ink: near monochrome, halftone dots, 12 drawings a second",
        json: r#"{"grade": {"contrast": 0.12, "saturation": -0.75, "warmth": 0.1},
          "lens": {"vignette": 0.2},
          "grain": {"amount": 0.04, "size": 2, "hold": 1000},
          "texture": {"kind": "halftone", "amount": 0.35},
          "hold": 12}"#,
    },
    Preset {
        name: "vhs",
        description: "home tape: hot glow, wide colour fringe, scanlines, tape wobble",
        json: r#"{"grade": {"contrast": 0.08, "saturation": 0.2},
          "bloom": {"threshold": 0.45, "intensity": 0.9, "radius": 0.8},
          "lens": {"chromatic": 1.8, "vignette": 0.4},
          "grain": {"amount": 0.06, "size": 1.2, "chroma": 0.6},
          "texture": {"kind": "scanlines", "amount": 0.35},
          "weave": 1.2}"#,
    },
    Preset {
        name: "glossy",
        description: "studio commercial: clean, a gentle shoulder, glow only on the brightest light",
        json: r#"{"tone": {"lift": 0.01, "knee": 0.85, "contrast": 0.05},
          "grade": {"contrast": 0.04, "saturation": 0.04},
          "bloom": {"threshold": 0.9, "intensity": 0.25, "radius": 0.6}}"#,
    },
    Preset {
        name: "scope",
        description: "widescreen cinema: the film look inside 2.39:1 bars (for 16:9 films)",
        json: r#"{"tone": {"lift": 0.035, "knee": 0.72, "contrast": 0.12, "split": 0.02},
          "grade": {"contrast": 0.05, "saturation": -0.05},
          "bloom": {"threshold": 0.8, "intensity": 0.35, "radius": 0.6, "halation": 0.3},
          "lens": {"chromatic": 0.8, "distortion": 0.008, "vignette": 0.3},
          "grain": {"amount": 0.045, "size": 1.4},
          "matte": 2.39}"#,
    },
];

/// Every preset name, for tool descriptions and the editor.
pub fn preset_names() -> Vec<&'static str> {
    PRESETS.iter().map(|p| p.name).collect()
}

fn preset(name: &str) -> Result<Value, String> {
    let p = PRESETS
        .iter()
        .find(|p| p.name == name)
        .ok_or_else(|| format!("no look '{name}'; pick none or one of {}", preset_names().join(", ")))?;
    let mut v = Value::parse(p.json).map_err(|e| e.to_string())?;
    v.set("preset", Value::str(name));
    Ok(v)
}

fn number(path: &str, field: &Field, v: &Value) -> Result<Value, String> {
    let n = v.as_f64().ok_or_else(|| format!("{path}: must be a number"))?;
    if !(field.min..=field.max).contains(&n) {
        return Err(format!("{path}: must be {}…{}", field.min, field.max));
    }
    Ok(Value::from_f64(n))
}

/// Merge one group's keys onto what the look already has; null removes it.
fn merge_group(look: &mut Value, name: &str, fields: &[Field], v: &Value) -> Result<(), String> {
    if v.is_null() {
        look.remove(name);
        return Ok(());
    }
    let entries = v.as_object().ok_or_else(|| format!("look.{name}: must be an object or null"))?;
    let mut group = look.get(name).cloned().filter(|g| g.as_object().is_some()).unwrap_or_else(Value::obj);
    for (key, value) in entries {
        let path = format!("look.{name}.{key}");
        let field = fields.iter().find(|fd| fd.name == key).ok_or_else(|| {
            format!("{path}: unknown; {name} takes {}", fields.iter().map(|fd| fd.name).collect::<Vec<_>>().join(", "))
        })?;
        if value.is_null() {
            group.remove(key);
        } else {
            group.set(key, number(&path, field, value)?);
        }
    }
    look.set(name, group);
    Ok(())
}

fn merge_texture(look: &mut Value, v: &Value) -> Result<(), String> {
    if v.is_null() {
        look.remove("texture");
        return Ok(());
    }
    let kind = v.get("kind").and_then(Value::as_str).ok_or("look.texture.kind: one of paper, scanlines, halftone")?;
    if !TEXTURES.contains(&kind) {
        return Err(format!("look.texture.kind: '{kind}' is not one of {}", TEXTURES.join(", ")));
    }
    let amount = match v.get("amount") {
        Some(a) => number("look.texture.amount", &f("amount", 0.0, 1.0), a)?,
        None => Value::from_f64(0.4),
    };
    if let Some((extra, _)) = v.as_object().into_iter().flatten().find(|(k, _)| k != "kind" && k != "amount") {
        return Err(format!("look.texture.{extra}: unknown; texture takes kind, amount"));
    }
    let mut t = Value::obj();
    t.set("kind", Value::str(kind));
    t.set("amount", amount);
    look.set("texture", t);
    Ok(())
}

/// Set `theme.look` from a `set_theme {look}` argument: "none" (or null)
/// removes it, a preset name replaces it, and an object merges onto the
/// current look — or onto its `preset` — key by key, null removing a key.
pub fn apply(theme: &mut Value, arg: &Value) -> Result<(), String> {
    let mut look = match arg {
        Value::Null => {
            theme.remove("look");
            return Ok(());
        }
        Value::Str(name) if name == "none" => {
            theme.remove("look");
            return Ok(());
        }
        Value::Str(name) => preset(name)?,
        Value::Object(entries) => {
            let mut look = match arg.get("preset").and_then(Value::as_str) {
                Some(name) => preset(name)?,
                None => theme.get("look").cloned().filter(|l| l.as_object().is_some()).unwrap_or_else(Value::obj),
            };
            for (key, value) in entries {
                if key == "preset" {
                    continue;
                }
                if key == "texture" {
                    merge_texture(&mut look, value)?;
                } else if let Some((name, fields)) = GROUPS.iter().find(|(g, _)| g == key) {
                    merge_group(&mut look, name, fields, value)?;
                } else if let Some(field) = SCALARS.iter().find(|fd| fd.name == key) {
                    if value.is_null() {
                        look.remove(key);
                    } else {
                        look.set(key, number(&format!("look.{key}"), field, value)?);
                    }
                } else {
                    let keys: Vec<&str> =
                        GROUPS.iter().map(|(g, _)| *g).chain(["texture"]).chain(SCALARS.iter().map(|fd| fd.name)).collect();
                    return Err(format!("look.{key}: unknown; a look takes preset, {}", keys.join(", ")));
                }
            }
            look
        }
        _ => return Err("look: a preset name, none, or an object".into()),
    };
    if let Some(entries) = look.as_object_mut() {
        entries.retain(|(_, v)| v.as_object().map_or(true, |o| !o.is_empty()));
    }
    if look.as_object().map_or(true, |o| o.iter().all(|(k, _)| k == "preset")) {
        theme.remove("look");
    } else {
        theme.set("look", look);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look_of(theme: &Value) -> &Value {
        theme.get("look").expect("a look")
    }

    #[test]
    fn every_preset_is_a_valid_look() {
        for p in PRESETS {
            let mut theme = Value::obj();
            // re-applying a preset's own values as an object must pass validation
            let values = Value::parse(p.json).unwrap_or_else(|e| panic!("{}: {e}", p.name));
            apply(&mut theme, &values).unwrap_or_else(|e| panic!("{}: {e}", p.name));
            apply(&mut theme, &Value::str(p.name)).unwrap();
            assert_eq!(look_of(&theme).get("preset").and_then(Value::as_str), Some(p.name));
        }
    }

    #[test]
    fn finishing_choices_stay_off_by_default() {
        // motion blur is the film's choice: no preset turns it on
        for p in PRESETS {
            assert!(Value::parse(p.json).unwrap().get("shutter").is_none(), "{} turns the shutter on", p.name);
        }
    }

    #[test]
    fn an_object_merges_onto_its_preset_and_null_removes() {
        let mut theme = Value::obj();
        let arg = Value::parse(r#"{"preset": "film", "grain": {"amount": 0.1}, "bloom": null, "shutter": {"angle": 180, "samples": 8}}"#).unwrap();
        apply(&mut theme, &arg).unwrap();
        let look = look_of(&theme);
        assert_eq!(look.get("grain").and_then(|g| g.get("amount")).and_then(Value::as_f64), Some(0.1));
        assert_eq!(look.get("grain").and_then(|g| g.get("size")).and_then(Value::as_f64), Some(1.4), "the preset's other keys stay");
        assert!(look.get("bloom").is_none());
        assert_eq!(look.get("shutter").and_then(|s| s.get("samples")).and_then(Value::as_i64), Some(8));

        // without a preset the object merges onto the current look
        apply(&mut theme, &Value::parse(r#"{"weave": 0.6}"#).unwrap()).unwrap();
        assert_eq!(look_of(&theme).get("weave").and_then(Value::as_f64), Some(0.6));
        assert!(look_of(&theme).get("tone").is_some());

        apply(&mut theme, &Value::str("none")).unwrap();
        assert!(theme.get("look").is_none());
    }

    #[test]
    fn bad_values_say_what_is_wrong() {
        let mut theme = Value::obj();
        let err = |arg: &str| apply(&mut Value::obj(), &Value::parse(arg).unwrap()).unwrap_err();
        assert!(apply(&mut theme, &Value::str("sepia")).unwrap_err().contains("film"));
        assert!(err(r#"{"grain": {"amount": 2}}"#).contains("look.grain.amount"));
        assert!(err(r#"{"grain": {"amout": 0.1}}"#).contains("amount"));
        assert!(err(r#"{"glow": 1}"#).contains("look.glow"));
        assert!(err(r#"{"texture": {"kind": "canvas"}}"#).contains("paper"));
        assert!(err(r#"{"hold": "twos"}"#).contains("number"));
    }

    #[test]
    fn emptied_looks_are_removed() {
        let mut theme = Value::obj();
        apply(&mut theme, &Value::str("glossy")).unwrap();
        apply(&mut theme, &Value::parse(r#"{"tone": null, "grade": null, "bloom": null}"#).unwrap()).unwrap();
        assert!(theme.get("look").is_none(), "{theme:?}");
    }
}
