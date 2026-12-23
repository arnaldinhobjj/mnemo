//! The Graphite look for pictures drawn in the older, brighter colours.

/// A picture's colour as it should look on the graphite stage: the night-sky navies become
/// neutral greys, and the rest keep their hue but lose some of their shout.
pub fn graphite(c: [f32; 3]) -> [f32; 3] {
    let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let grey = (max + min) / 2.0;
    let sky = c[2] >= c[0] && c[2] >= c[1];
    // 0 for a dark blue, rising to 1 for everything else.
    let keep = if sky {
        ((grey - 0.22) / 0.2).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let base = if sky && keep < 1.0 {
        grey.max(0.13)
    } else {
        grey
    };
    c.map(|v| (base + (v - grey) * 0.74 * keep).clamp(0.0, 1.0))
}

/// A colour for what only frames the picture: nearly grey, and darker.
pub fn muted(c: [f32; 3]) -> [f32; 3] {
    let grey = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    c.map(|v| (grey + (v - grey) * 0.3) * 0.72)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navy_turns_grey_and_red_stays_red() {
        let [r, g, b] = graphite([0.05, 0.06, 0.19]);
        assert!((r - g).abs() < 0.01 && (g - b).abs() < 0.01);
        let [r, g, _] = graphite([0.94, 0.28, 0.44]);
        assert!(r > 0.8 && r < 0.94 && g < 0.4);
        assert_eq!(graphite([1.0, 1.0, 1.0]), [1.0, 1.0, 1.0]);
    }
}
