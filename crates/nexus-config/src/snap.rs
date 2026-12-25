//! The places a dragged window can go to.

use serde::Serialize;

/// Zones on a screen, in parts of 24: x, y, width and height.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Layout {
    pub id: String,
    pub zones: Vec<[u8; 4]>,
}

/// The ready ones: name and columns, each with its width and in how many rows it's split.
const READY: [(&str, &str); 10] = [
    ("full", "24:1"),
    ("halves", "12:1,12:1"),
    ("left", "16:1,8:1"),
    ("right", "8:1,16:1"),
    ("thirds", "8:1,8:1,8:1"),
    ("middle", "6:1,12:1,6:1"),
    ("side", "12:1,12:2"),
    ("quarters", "12:2,12:2"),
    ("rows", "24:2"),
    ("rows3", "24:3"),
];

/// How many a screen can offer.
pub const MOST: usize = 12;

pub fn ready() -> Vec<Layout> {
    READY.iter().filter_map(|(id, _)| find(id)).collect()
}

/// A ready one by its name, or one made by the user, whose name is its columns: `7:1,10:2,7:1`.
pub fn find(id: &str) -> Option<Layout> {
    let columns = READY.iter().find(|r| r.0 == id).map_or(id, |r| r.1);
    let mut zones = Vec::new();
    let mut x = 0;
    for column in columns.split(',') {
        let (w, rows) = column.split_once(':')?;
        let (w, rows): (u8, u8) = (w.parse().ok()?, rows.parse().ok()?);
        if !(3..=24 - x).contains(&w) || !(1..=4).contains(&rows) {
            return None;
        }
        let h = 24 / rows;
        zones.extend((0..rows).map(|row| [x, row * h, w, h]));
        x += w;
        if x > 21 {
            break;
        }
    }
    let written = columns.split(',').count();
    let used = zones.iter().filter(|z| z[1] == 0).count();
    (x == 24 && written == used).then(|| Layout {
        id: id.to_owned(),
        zones,
    })
}

/// Those offered on a screen of this size until the user chooses.
pub fn usual(w: i32, h: i32) -> Vec<&'static str> {
    if w < h {
        vec!["full", "rows", "rows3", "quarters"]
    } else if w >= h * 2 {
        vec![
            "full", "halves", "left", "right", "thirds", "middle", "quarters",
        ]
    } else {
        vec!["full", "halves", "left", "right", "side", "quarters"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_covers_the_screen() {
        assert_eq!(ready().len(), READY.len());
        for id in READY.iter().map(|r| r.0).chain(["7:1,10:2,7:4"]) {
            let zones = find(id).expect(id).zones;
            let area: u32 = zones
                .iter()
                .map(|z| u32::from(z[2]) * u32::from(z[3]))
                .sum();
            assert_eq!(area, 24 * 24, "{id}");
        }
        for (w, h) in [(1920, 1080), (3440, 1440), (1080, 1920)] {
            assert!(usual(w, h).iter().all(|id| find(id).is_some()));
        }
    }

    #[test]
    fn a_wrong_layout_is_refused() {
        for id in [
            "",
            "no",
            "24",
            "24:0",
            "24:5",
            "12:1",
            "2:1,22:1",
            "12:1,12:1,3:1",
            "12:1,13:1",
            "200:1,80:1",
            "24:1,",
        ] {
            assert_eq!(find(id), None, "{id}");
        }
    }
}
