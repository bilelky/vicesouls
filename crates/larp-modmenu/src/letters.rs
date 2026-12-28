//! The mod's own letters: heavy, narrow, cut with a knife, the launcher's (`type.cs`, 28/12/2026), so that the menus in the
//! game are written as it is and no font has to be installed. A hundred units tall, y down, leaning. A letter missing here is
//! left to the drawer's plain font.
//!
//! ```text
//! width("CHIDORI", 17.0)          how long it is, 17 pixels tall
//! drawn('C', 17, 0.25)            its picture, a quarter of a pixel to the right
//! ```

/// Each letter: its width, its outline; what is after the first outline is cut out of it.
#[rustfmt::skip]
const CUT: &[(char, f32, &str)] = &[
    ('A', 56.0, "M13,0 43,0 56,100 32,100 30,82 26,82 24,100 0,100Z M28,24 31.5,63 24.5,63Z"),
    ('B', 56.0, "M0,0 46,0 55,9 55,42 48,50 56,58 56,91 47,100 0,100Z M24,19 31,19 31,41 24,41Z M24,59 32,59 32,81 24,81Z"),
    ('C', 55.0, "M9,0 47,0 56,9 56,30 52,36 32,36 32,20 24,20 24,80 32,80 32,64 56,64 56,91 47,100 9,100 0,91 0,9Z"),
    ('D', 56.0, "M0,0 46,0 56,10 56,90 46,100 0,100Z M24,20 32,20 32,80 24,80Z"),
    ('E', 48.0, "M0,0 51,0 46,20 24,20 24,40 45,40 40,59 24,59 24,80 50,80 45,100 0,100Z"),
    ('F', 47.0, "M0,0 51,0 46,20 24,20 24,42 45,42 40,62 24,62 24,100 0,100Z"),
    ('G', 56.0, "M9,0 47,0 56,9 56,30 52,35 32,35 32,20 24,20 24,80 32,80 32,64 28,64 28,46 56,46 56,100 43,100 40,93 34,100 9,100 0,91 0,9Z"),
    ('H', 56.0, "M0,0 24,0 24,39 32,39 32,0 56,0 56,100 32,100 32,60 24,60 24,100 0,100Z"),
    ('I', 24.0, "M0,0 24,0 24,100 0,100Z"),
    ('J', 52.0, "M28,0 52,0 52,91 43,100 9,100 0,91 0,62 22,62 22,80 28,80Z"),
    ('K', 58.0, "M0,0 24,0 24,37 33,0 59,0 45,47 59,100 33,100 24,64 24,100 0,100Z"),
    ('L', 46.0, "M0,0 24,0 24,80 49,80 44,100 0,100Z"),
    ('M', 76.0, "M0,0 27,0 38,46 49,0 76,0 76,100 53,100 53,46 43,84 33,84 23,46 23,100 0,100Z"),
    ('N', 57.0, "M0,0 24,0 34,47 34,0 57,0 57,100 34,100 23,52 23,100 0,100Z"),
    ('O', 56.0, "M9,0 47,0 56,9 56,91 47,100 9,100 0,91 0,9Z M24,20 32,20 32,80 24,80Z"),
    ('P', 55.0, "M0,0 46,0 56,10 56,54 46,64 24,64 24,100 0,100Z M24,19 32,19 32,45 24,45Z"),
    ('Q', 56.0, "M9,0 47,0 56,9 56,88 63,106 41,106 38,100 9,100 0,91 0,9Z M24,20 32,20 32,80 24,80Z"),
    ('R', 57.0, "M0,0 46,0 56,10 56,48 48,56 58,100 33,100 26,62 24,62 24,100 0,100Z M24,19 32,19 32,44 24,44Z"),
    ('S', 55.0, "M9,0 47,0 55,9 55,28 51,33 32,33 32,19 23,19 23,34 55,56 55,91 46,100 9,100 0,91 0,66 23,66 23,81 32,81 32,66 0,44 0,9Z"),
    ('T', 53.0, "M0,0 57,0 52,20 40,20 40,100 16,100 16,20 0,20Z"),
    ('U', 56.0, "M0,0 24,0 24,80 32,80 32,0 56,0 56,91 47,100 9,100 0,91Z"),
    ('V', 57.0, "M0,0 25,0 29,58 33,0 58,0 43,100 15,100Z"),
    ('W', 80.0, "M0,0 23,0 26,54 33,10 47,10 54,54 57,0 80,0 68,100 47,100 40,56 33,100 12,100Z"),
    ('X', 60.0, "M0,0 26,0 30,27 34,0 60,0 44,49 60,100 34,100 30,73 26,100 0,100 16,49Z"),
    ('Y', 57.0, "M0,0 25,0 29,36 33,0 58,0 41,62 41,100 17,100 17,62Z"),
    ('Z', 52.0, "M0,0 53,0 53,22 27,80 53,80 48,100 0,100 0,78 25,20 0,20Z"),
    ('0', 56.0, "M9,0 47,0 56,9 56,91 47,100 9,100 0,91 0,9Z M24,20 32,20 32,80 24,80Z"),
    ('1', 34.0, "M12,0 33,0 33,100 9,100 9,25 0,29 0,10Z"),
    ('2', 55.0, "M9,0 46,0 55,9 55,44 26,80 55,80 50,100 0,100 0,78 31,38 31,20 23,20 23,34 0,34 0,9Z"),
    ('3', 55.0, "M9,0 46,0 55,9 55,42 48,50 55,58 55,91 46,100 9,100 0,91 0,66 23,66 23,81 31,81 31,59 18,59 18,41 31,41 31,19 23,19 23,34 0,34 0,9Z"),
    ('4', 56.0, "M22,0 48,0 48,60 57,60 53,78 48,78 48,100 25,100 25,78 0,78 0,58Z M25,32 25,60 15,60Z"),
    ('5', 55.0, "M0,0 53,0 48,20 23,20 23,38 46,38 55,47 55,91 46,100 9,100 0,91 0,68 23,68 23,81 31,81 31,57 0,57Z"),
    ('6', 55.0, "M9,0 46,0 55,9 55,28 51,32 32,32 32,19 23,19 23,40 46,40 55,49 55,91 46,100 9,100 0,91 0,9Z M23,58 32,58 32,81 23,81Z"),
    ('7', 52.0, "M0,0 54,0 54,20 34,100 9,100 29,20 0,20Z"),
    ('8', 56.0, "M9,0 47,0 56,9 56,42 49,50 56,58 56,91 47,100 9,100 0,91 0,58 7,50 0,42 0,9Z M24,18 32,18 32,41 24,41Z M24,59 32,59 32,82 24,82Z"),
    ('9', 55.0, "M9,0 46,0 55,9 55,91 46,100 9,100 0,91 0,72 4,68 23,68 23,81 32,81 32,60 9,60 0,51 0,9Z M23,19 32,19 32,42 23,42Z"),
    ('.', 22.0, "M0,78 22,78 22,100 0,100Z"),
    (',', 22.0, "M2,78 24,78 18,112 0,112Z"),
    ('-', 34.0, "M2,42 38,42 33,60 -3,60Z"),
    ('+', 48.0, "M15,28 33,28 33,42 48,42 48,59 33,59 33,74 15,74 15,59 0,59 0,42 15,42Z"),
    (':', 22.0, "M0,24 22,24 22,46 0,46Z M0,70 22,70 22,92 0,92Z"),
    ('\'', 20.0, "M0,0 22,0 16,34 4,34Z"),
    ('/', 44.0, "M26,0 48,0 20,100 -2,100Z"),
    ('(', 32.0, "M12,0 34,0 24,20 24,80 34,100 12,100 0,82 0,18Z"),
    (')', 32.0, "M22,0 0,0 10,20 10,80 0,100 22,100 34,82 34,18Z"),
    ('!', 24.0, "M0,0 25,0 21,66 4,66Z M1,78 23,78 23,100 1,100Z"),
    ('?', 54.0, "M9,0 46,0 55,9 55,40 38,54 38,66 15,66 15,46 31,34 31,20 23,20 23,34 0,34 0,9Z M15,78 38,78 38,100 15,100Z"),
    ('%', 78.0, "M5,0 25,0 30,5 30,42 25,47 5,47 0,42 0,5Z M12,12 18,12 18,35 12,35Z M52,0 66,0 27,100 13,100Z M53,53 73,53 78,58 78,95 73,100 53,100 48,95 48,58Z M60,65 66,65 66,88 60,88Z"),
];

const SPACE: f32 = 26.0;
const BETWEEN: f32 = 5.0;
/// How far a letter's top is pushed to the right, of its height.
pub const LEAN: f32 = 0.18;
/// The long vowels of the techniques' Japanese names: the letter under a bar.
const LONG: [(char, char); 5] = [('\u{14c}', 'O'), ('\u{16a}', 'U'), ('\u{100}', 'A'), ('\u{112}', 'E'), ('\u{12a}', 'I')];

fn cut(c: char) -> Option<(&'static (char, f32, &'static str), bool)> {
    let c = c.to_uppercase().next().unwrap_or(c);
    let long = LONG.iter().find(|l| l.0 == c);
    let plain = long.map_or(c, |l| l.1);
    CUT.iter().find(|l| l.0 == plain).map(|l| (l, long.is_some()))
}

/// Whether the letter is one of these (a space is).
pub fn has(c: char) -> bool {
    c == ' ' || cut(c).is_some()
}

/// How far the pen goes after `c`, `tall` pixels high.
pub fn step(c: char, tall: f32) -> f32 {
    cut(c).map_or(SPACE, |(l, _)| l.1 + BETWEEN) * tall / 100.0
}

/// How long `text` is, `tall` pixels high, its lean with it.
pub fn width(text: &str, tall: f32) -> f32 {
    text.chars().map(|c| step(c, tall)).sum::<f32>() + (LEAN - BETWEEN / 100.0) * tall
}

/// The largest height, `tall` at most, at which `text` is no longer than `room`.
pub fn fit(text: &str, tall: f32, room: f32) -> f32 {
    (tall * room / width(text, tall).max(1.0)).min(tall)
}

type Outline = Vec<Vec<[f32; 2]>>;

fn outline(path: &str) -> Outline {
    let one = |part: &str| {
        let points = part.trim_end_matches([' ', 'Z']).split_whitespace();
        points.filter_map(|p| p.split_once(',').and_then(|(x, y)| Some([x.parse().ok()?, y.parse().ok()?]))).collect()
    };
    path.split('M').skip(1).map(one).collect()
}

/// How far `p` is inside (outside: less than nothing).
fn inside(all: &Outline, p: [f32; 2]) -> f32 {
    let (mut near, mut within) = (f32::MAX, false);
    for part in all {
        for (i, a) in part.iter().enumerate() {
            let b = part[(i + 1) % part.len()];
            let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let t = ((ab[0] * ap[0] + ab[1] * ap[1]) / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-6)).clamp(0.0, 1.0);
            near = near.min((ap[0] - ab[0] * t).hypot(ap[1] - ab[1] * t));
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + ab[0] * ap[1] / ab[1] {
                within = !within;
            }
        }
    }
    if within { near } else { -near }
}

/// A letter's picture: its size, where it goes from the pen (x) and from the top of the line's capitals (y), how much of each
/// pixel it covers, row by row.
#[derive(Debug, Default)]
pub struct Drawn {
    pub size: [usize; 2],
    pub off: [i32; 2],
    pub grey: Vec<u8>,
}

/// `c`, `tall` pixels high, its pen `aside` of a pixel to the right (0 to 1); none: not one of these letters.
pub fn drawn(c: char, tall: u32, aside: f32) -> Option<Drawn> {
    if c == ' ' {
        return Some(Drawn::default());
    }
    let (&(_, wide, path), long) = cut(c)?;
    let mut all = outline(path);
    if long {
        let mid = wide / 2.0;
        all.push(vec![[mid - 21.0, -27.0], [mid + 21.0, -27.0], [mid + 21.0, -9.0], [mid - 21.0, -9.0]]);
    }
    let k = tall as f32 / 100.0;
    // Thinner when small: what is cut out of a letter stays open.
    let thinner = if tall < 34 { 3.75 } else { 1.8 };
    let (mut least, mut most) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in all.iter().flatten() {
        let at = [(p[0] + LEAN * (100.0 - p[1])) * k + aside, p[1] * k];
        for i in 0..2 {
            (least[i], most[i]) = (least[i].min(at[i]), most[i].max(at[i]));
        }
    }
    let off = [least[0].floor() as i32, least[1].floor() as i32];
    let size = [(most[0].ceil() as i32 - off[0]) as usize, (most[1].ceil() as i32 - off[1]) as usize];
    let mut grey = Vec::with_capacity(size[0] * size[1]);
    for j in 0..size[1] {
        for i in 0..size[0] {
            let mut sum = 0.0;
            for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let y = (j as f32 + off[1] as f32 + dy) / k;
                let x = (i as f32 + off[0] as f32 + dx - aside) / k - LEAN * (100.0 - y);
                sum += (0.5 + (inside(&all, [x, y]) - thinner) * k * 2.0).clamp(0.0, 1.0);
            }
            grey.push((sum / 4.0 * 255.0).round() as u8);
        }
    }
    Some(Drawn { size, off, grey })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_is_drawn_whole_and_open() {
        for (c, _, _) in CUT {
            for tall in [10, 17, 30, 60] {
                let d = drawn(*c, tall, 0.5).unwrap();
                assert_eq!(d.grey.len(), d.size[0] * d.size[1]);
                let full = d.grey.iter().filter(|g| **g > 140).count();
                assert!(full > 0, "{c} {tall}: {:?}", d.size);
            }
        }
        // What is cut out of a letter stays open, small too.
        for tall in [10, 14, 17] {
            let d = drawn('D', tall, 0.0).unwrap();
            let middle = &d.grey[d.size[1] / 2 * d.size[0]..][..d.size[0]];
            let open = middle.iter().skip_while(|g| **g < 150).skip_while(|g| **g >= 150).take_while(|g| **g < 150).count();
            assert!(open >= 1 && open < d.size[0] / 2, "{tall}: {middle:?}");
        }
        assert!(drawn('@', 17, 0.0).is_none() && has(' ') && !has('@'));
    }

    #[test]
    fn a_long_vowel_is_its_letter_under_a_bar() {
        let (o, long) = (drawn('O', 40, 0.0).unwrap(), drawn('\u{14d}', 40, 0.0).unwrap());
        assert!(long.size[1] > o.size[1] && long.off[1] < o.off[1]);
        assert_eq!(width("G\u{14c}", 40.0), width("GO", 40.0));
        assert!(fit("CHIDORI", 20.0, 30.0) < 20.0 && fit("CHIDORI", 20.0, 900.0) == 20.0);
    }
}
