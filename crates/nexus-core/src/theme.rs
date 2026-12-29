//! The colors of each theme. They are worked out here once, for the pages and for what Nexus draws
//! by itself.

use nexus_config::Themes;
use nexus_extras::Tones;
use serde::Serialize;
use std::collections::BTreeMap;

type Rgb = [u8; 3];

/// A theme as the pages wear it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Worn {
    pub id: String,
    pub light: bool,
    /// Name of the CSS variable → color.
    pub colors: BTreeMap<&'static str, String>,
    /// A tiny blurred picture of the wallpaper, behind the glass.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pane: Option<String>,
    /// Back, edge, zone and main color, for what isn't a page.
    #[serde(skip)]
    pub native: [u32; 4],
}

impl Worn {
    pub fn is_glass(&self) -> bool {
        self.id == "glass"
    }
}

impl Default for Worn {
    fn default() -> Self {
        wear("nexus", None, None)
    }
}

const NAMES: [&str; 11] = [
    "bg", "s1", "s2", "s3", "tx", "dim", "blue", "blue-d", "gold", "bad", "good",
];
/// What is written on the main color.
const INKS: [Rgb; 2] = [[0x1b, 0x15, 0x08], [0xff, 0xff, 0xff]];

/// Its surfaces: there is always something behind them.
const GLASS: &str = "#ffffff0d";
/// The brightest they get: over a white window, or on the phone over a bright wallpaper.
const BRIGHTEST: Rgb = [93; 3];

/// `NAMES`, in order.
fn paints(id: &str) -> [&'static str; 11] {
    match id {
        "black" => [
            "#000000", "#0d0d0e", "#18181a", "#2a2a2e", "#f5f5f5", "#8d8d93", "#ffffff", "#2c2c30",
            "#ffb340", "#ff6f66", "#5fd38d",
        ],
        "day" => [
            "#e9edf2", "#f8fafc", "#dce3eb", "#c6d0dc", "#17202b", "#556272", "#1565c8", "#cfe2f8",
            "#965900", "#c23a32", "#1b7a43",
        ],
        "glass" => [
            "#1a2030",
            "#20273a",
            "#ffffff17",
            "#ffffff2b",
            "#ffffff",
            "#d2d8e4",
            "#9fd0ff",
            "#78b4ff47",
            "#ffd58a",
            "#ffb0aa",
            "#7fe0a6",
        ],
        "desk" => [
            "#1d1e1b", "#2a2b27", "#363731", "#4a4b43", "#f0ead8", "#aaa58f", "#ff8a3c", "#5a3a22",
            "#d8e04a", "#ff6a55", "#8fd06a",
        ],
        _ => [
            "#0a0c10", "#13161c", "#1b1f27", "#262b35", "#e9ecf1", "#929bab", "#6fb4f8", "#1a3350",
            "#dcb86f", "#ec7f78", "#6fcf97",
        ],
    }
}

/// `accent`: the main color chosen by the user. `tones`: what the wallpaper is like.
pub fn wear(id: &str, accent: Option<&str>, tones: Option<&Tones>) -> Worn {
    let mut colors: BTreeMap<&'static str, String> = NAMES
        .into_iter()
        .zip(paints(id).map(str::to_owned))
        .collect();
    let light = id == "day";
    if id == "wall" {
        from_wallpaper(&mut colors, tones);
    }
    let solid = |colors: &BTreeMap<&str, String>, name: &str| {
        let over = parse(&colors["s1"]).unwrap_or_default();
        let color = &colors[name];
        let clear = color.get(7..9).and_then(|a| u8::from_str_radix(a, 16).ok());
        let part = clear.map_or(1.0, |a| f32::from(a) / 255.0);
        mix(over, parse(color).unwrap_or_default(), part)
    };
    let back = solid(&colors, "s1");
    let under = if id == "glass" { BRIGHTEST } else { back };
    if let Some(accent) = accent.and_then(parse) {
        colors.insert("gold", hex(readable(accent, under, light)));
    }
    let (gold, bad) = (solid(&colors, "gold"), solid(&colors, "bad"));
    let ink = |on: Rgb| {
        let [dark, white] = INKS;
        hex(if contrast(dark, on) >= contrast(white, on) {
            dark
        } else {
            white
        })
    };
    colors.insert("ink", ink(gold));
    colors.insert("on-bad", ink(bad));
    colors.insert("glow", colors["gold"].clone());
    let (edge, text) = (solid(&colors, "s3"), solid(&colors, "tx"));
    let zone = if id == "nexus" {
        [0x3b, 0x42, 0x50]
    } else {
        mix(edge, text, if light { 0.25 } else { 0.11 })
    };
    let pane = tones.filter(|_| id == "glass").map(|t| t.pane.clone());
    if id == "glass" {
        colors.insert("s1", GLASS.into());
    }
    let number = |[r, g, b]: Rgb| u32::from_be_bytes([0, r, g, b]);
    Worn {
        id: id.to_owned(),
        light,
        pane,
        native: [back, edge, zone, gold].map(number),
        colors,
    }
}

/// The theme of this minute. `tones` is asked only to those that take something from the wallpaper.
pub fn now(themes: &Themes, minute: u16, tones: impl FnOnce() -> Option<Tones>) -> Worn {
    let id = themes.at(minute);
    let tones = looks_at_wallpaper(id).then(tones).flatten();
    wear(
        id,
        themes.colors.get(id).map(String::as_str),
        tones.as_ref(),
    )
}

pub fn looks_at_wallpaper(id: &str) -> bool {
    ["glass", "wall"].contains(&id)
}

/// Dark surfaces of the main hue, so that any picture can be read on.
fn from_wallpaper(colors: &mut BTreeMap<&'static str, String>, tones: Option<&Tones>) {
    let Some((first, second)) = tones.and_then(|t| t.colors.as_ref()) else {
        return;
    };
    let hue = |c: &str| {
        let [_, a, b] = lab(parse(c).unwrap_or_default());
        b.atan2(a)
    };
    let (first, second) = (hue(first), hue(second));
    for (name, light, strength, hue) in [
        ("bg", 0.17, 0.028, first),
        ("s1", 0.215, 0.038, first),
        ("s2", 0.27, 0.047, first),
        ("s3", 0.355, 0.058, first),
        ("tx", 0.96, 0.012, first),
        ("dim", 0.75, 0.035, first),
        ("blue", 0.80, 0.11, first),
        ("blue-d", 0.36, 0.075, first),
        ("gold", 0.86, 0.105, second),
    ] {
        colors.insert(name, hex(from_lab(light, strength, hue)));
    }
}

/// The same hue, as light or as dark as it takes to be read on `back`.
fn readable(color: Rgb, back: Rgb, darker: bool) -> Rgb {
    let [mut light, a, b] = lab(color);
    let (strength, hue) = (a.hypot(b), b.atan2(a));
    let mut now = color;
    while contrast(now, back) < 4.5 && (0.0..=1.0).contains(&light) {
        light += if darker { -0.02 } else { 0.02 };
        now = from_lab(light, strength, hue);
    }
    now
}

// ---- Colors

fn parse(text: &str) -> Option<Rgb> {
    let part = |i: usize| u8::from_str_radix(text.get(i..i + 2)?, 16).ok();
    text.starts_with('#')
        .then(|| Some([part(1)?, part(3)?, part(5)?]))?
}

fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn mix(from: Rgb, to: Rgb, part: f32) -> Rgb {
    std::array::from_fn(|i| {
        let (a, b) = (f32::from(from[i]), f32::from(to[i]));
        (a + (b - a) * part).round() as u8
    })
}

fn linear(color: Rgb) -> [f32; 3] {
    color.map(|c| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// How well one is read on the other, from 1 to 21.
fn contrast(a: Rgb, b: Rgb) -> f32 {
    let light = |c| {
        let [r, g, b] = linear(c);
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

/// Oklab: the same number looks as light in every hue.
fn lab(color: Rgb) -> [f32; 3] {
    let [r, g, b] = linear(color);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_lab(light: f32, strength: f32, hue: f32) -> Rgb {
    let (a, b) = (strength * hue.cos(), strength * hue.sin());
    let l = (light + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (light - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (light - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
    .map(|c| {
        let c = c.clamp(0.0, 1.0);
        let c = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (c * 255.0).round() as u8
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use nexus_config::THEMES;

    fn tones(first: &str, second: &str) -> Tones {
        Tones {
            colors: Some((first.into(), second.into())),
            pane: "data:".into(),
        }
    }

    fn check(worn: &Worn) {
        let of = |name: &str| match (worn.is_glass(), name) {
            (true, "bg" | "s1") => BRIGHTEST,
            _ => parse(&worn.colors[name]).unwrap(),
        };
        for (text, on, least) in [
            ("tx", "s1", 7.0),
            ("tx", "bg", 7.0),
            ("dim", "s1", 4.5),
            ("dim", "bg", 4.5),
            ("gold", "s1", 4.5),
            ("blue", "s1", 4.5),
            ("bad", "s1", 4.5),
            ("good", "s1", 4.5),
            // Halfway between the two inks neither gets to 4.5.
            ("ink", "gold", 4.2),
            ("on-bad", "bad", 4.5),
        ] {
            let found = contrast(of(text), of(on));
            // Seldom that bright, and more for icons than for words.
            let least = match (worn.is_glass(), text) {
                (true, "blue" | "bad" | "good") => 3.5,
                (true, "tx") => 6.5,
                _ => least,
            };
            assert!(found >= least, "{}: {text} on {on} {found}", worn.id);
        }
    }

    #[test]
    fn everything_can_be_read() {
        for id in THEMES {
            check(&wear(id, None, None));
            for accent in [
                "#000000", "#ffffff", "#0000ff", "#ffff00", "#777777", "#c03028",
            ] {
                check(&wear(id, Some(accent), None));
            }
        }
        for first in [
            "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#00ffff", "#ff00ff",
        ] {
            check(&wear("wall", None, Some(&tones(first, "#3355ff"))));
        }
    }

    #[test]
    fn the_first_theme_is_the_one_of_always() {
        let worn = Worn::default();
        assert_eq!(worn.colors["gold"], "#dcb86f");
        assert_eq!(worn.colors["ink"], "#1b1508");
        assert_eq!(worn.native, [0x13161c, 0x262b35, 0x3b4250, 0xdcb86f]);
    }

    #[test]
    fn the_wallpaper_is_read_only_if_needed() {
        let mut themes = Themes::default();
        assert_eq!(now(&themes, 0, || unreachable!()), Worn::default());
        themes.name = "glass".into();
        let worn = now(&themes, 0, || Some(tones("#ff0000", "#00ff00")));
        assert_eq!(worn.pane.as_deref(), Some("data:"));
        themes.name = "wall".into();
        // A gray picture has no color to give.
        let gray = now(&themes, 0, || None);
        assert_eq!(gray.colors["s1"], Worn::default().colors["s1"]);
    }

    #[test]
    fn a_color_goes_there_and_back() {
        for color in [[0, 0, 0], [255, 255, 255], [220, 184, 111], [12, 200, 90]] {
            let [light, a, b] = lab(color);
            let back = from_lab(light, a.hypot(b), b.atan2(a));
            for i in 0..3 {
                assert!(color[i].abs_diff(back[i]) <= 1, "{color:?} {back:?}");
            }
        }
    }
}
