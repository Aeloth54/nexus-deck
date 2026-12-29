//! What is on the desktop, above the wallpaper and below the windows.

use serde::{Deserialize, Serialize};

pub const KINDS: [&str; 9] = [
    "clock", "note", "sound", "voice", "stats", "agenda", "lyrics", "weather", "media",
];
/// How many there can be, on all the screens.
const MOST: usize = 40;
const TEXT_MOST: usize = 20_000;
/// The smallest side, as a part of the screen.
const SMALL: f64 = 0.03;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    pub id: String,
    pub kind: String,
    /// The screen it's on.
    pub screen: String,
    /// From 0 to 1, as parts of the screen.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub look: Look,
    /// What a note says.
    pub text: String,
}

/// How a widget looks. What is missing is chosen by the page that draws it (`ui/src/widgets/look.ts`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Which of the drawings of its kind.
    pub style: Option<String>,
    /// A family installed on the PC.
    pub font: Option<String>,
    pub weight: Option<i32>,
    /// Of the text, as a percentage.
    pub size: Option<i32>,
    /// Between the letters, in hundredths of their size.
    pub spacing: Option<i32>,
    pub align: Option<String>,
    /// The colors are `#rrggbb`.
    pub color: Option<String>,
    pub accent: Option<String>,
    /// Where the accent fades to.
    pub second: Option<String>,
    pub back: Option<String>,
    /// How much of the background can be seen, as a percentage.
    pub fill: Option<i32>,
    pub round: Option<i32>,
    pub border: Option<i32>,
    pub shadow: Option<String>,
    /// How much of the whole widget can be seen, as a percentage.
    pub opacity: Option<i32>,
    /// For the clock.
    pub seconds: Option<bool>,
    pub twelve: Option<bool>,
    pub date: Option<bool>,
    /// For the waves: how close the bars are (as many as this at the size they start from), how thick
    /// and how tall.
    pub bars: Option<i32>,
    pub thick: Option<i32>,
    pub gain: Option<i32>,
    /// From the top down.
    pub flip: Option<bool>,
    /// The accent is the color of the music.
    pub tint: Option<bool>,
}

impl Look {
    /// Without what can't be drawn.
    fn tidy(&mut self) {
        let word = |w: &str| w.len() <= 12 && w.bytes().all(|b| b.is_ascii_lowercase());
        for name in [&mut self.style, &mut self.align, &mut self.shadow] {
            name.take_if(|n| !word(n));
        }
        for color in [
            &mut self.color,
            &mut self.accent,
            &mut self.second,
            &mut self.back,
        ] {
            color.take_if(|c| !is_color(c));
        }
        self.font
            .take_if(|f| f.chars().count() > 80 || f.contains(['"', '\\', '\n', '\r']));
        for (value, low, high) in [
            (&mut self.weight, 100, 900),
            (&mut self.size, 20, 300),
            (&mut self.spacing, -10, 50),
            (&mut self.fill, 0, 100),
            (&mut self.round, 0, 100),
            (&mut self.border, 0, 10),
            (&mut self.opacity, 10, 100),
            (&mut self.bars, 6, 48),
            (&mut self.thick, 10, 100),
            (&mut self.gain, 25, 300),
        ] {
            *value = value.map(|v| v.clamp(low, high));
        }
    }
}

fn is_color(text: &str) -> bool {
    let digits = text.strip_prefix('#');
    digits.is_some_and(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn fit(text: &str) -> String {
    text.chars().take(TEXT_MOST).collect()
}

/// Only those that exist, each inside its screen. What the notes say stays as it was in `old`: it's
/// written on the desktop, and whoever moves a note may have an earlier text.
pub fn tidy(mut new: Vec<Widget>, old: &[Widget]) -> Vec<Widget> {
    let mut seen = Vec::new();
    new.retain(|w| {
        let sizes = [w.x, w.y, w.w, w.h].iter().all(|n| n.is_finite());
        let good = sizes
            && KINDS.contains(&w.kind.as_str())
            && !w.id.is_empty()
            && w.id.len() <= 40
            && !seen.contains(&w.id);
        seen.push(w.id.clone());
        good
    });
    new.truncate(MOST);
    for w in &mut new {
        w.w = w.w.clamp(SMALL, 1.0);
        w.h = w.h.clamp(SMALL, 1.0);
        w.x = w.x.clamp(0.0, 1.0 - w.w);
        w.y = w.y.clamp(0.0, 1.0 - w.h);
        w.look.tidy();
        w.text = match old.iter().find(|o| o.id == w.id) {
            Some(old) => old.text.clone(),
            None => fit(&w.text),
        };
    }
    new
}

/// `false` if that note is gone.
pub fn write(all: &mut [Widget], id: &str, text: &str) -> bool {
    let note = all.iter_mut().find(|w| w.id == id && w.kind == "note");
    note.map(|n| n.text = fit(text)).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widget(id: &str, kind: &str, text: &str) -> Widget {
        Widget {
            id: id.into(),
            kind: kind.into(),
            text: text.into(),
            x: 0.9,
            w: 0.2,
            h: 0.2,
            ..Widget::default()
        }
    }

    #[test]
    fn a_look_keeps_only_what_can_be_drawn() {
        let mut clock = widget("a", "clock", "");
        clock.look = Look {
            style: Some("analog".into()),
            font: Some("A\"; }".into()),
            size: Some(9000),
            color: Some("#A0b1c2".into()),
            back: Some("url(x)".into()),
            ..Look::default()
        };
        let now = tidy(vec![clock], &[]).remove(0).look;
        let good = Look {
            style: Some("analog".into()),
            size: Some(300),
            color: Some("#A0b1c2".into()),
            ..Look::default()
        };
        assert_eq!(now, good);
    }

    #[test]
    fn notes_keep_what_was_written() {
        let mut old = tidy(vec![widget("a", "note", "first")], &[]);
        assert_eq!(old[0].text, "first");
        assert!((old[0].x - 0.8).abs() < 1e-9);
        assert!(write(&mut old, "a", "second"));
        assert!(!write(&mut old, "b", "second"));
        let broken = Widget {
            y: f64::NAN,
            ..widget("c", "clock", "")
        };
        let new = vec![
            widget("a", "note", "first"),
            widget("a", "note", ""),
            widget("b", "what", ""),
            broken,
        ];
        let new = tidy(new, &old);
        assert_eq!(new.len(), 1);
        assert_eq!(new[0].text, "second");
    }
}
