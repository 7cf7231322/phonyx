//! SmoothType, after Nightcord `src/nightcordplugins/SmoothType` (GPL-3.0-or-later): the caret glides to its new
//! place instead of jumping.

/// The share of the remaining distance covered each frame.
const EASE: f32 = 0.4;

/// Where the caret is drawn this frame, going from `from` to `to`, and whether it has arrived.
pub(crate) fn step(from: (f32, f32), to: (f32, f32)) -> ((f32, f32), bool) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    if dx.abs() < 0.5 && dy.abs() < 0.5 {
        return (to, true);
    }
    ((from.0 + dx * EASE, from.1 + dy * EASE), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_part_of_the_way_each_frame() {
        let (at, done) = step((0.0, 0.0), (10.0, 0.0));
        assert!(at.0 > 0.0 && at.0 < 10.0 && !done);
    }

    #[test]
    fn arrives_and_stops() {
        let mut at = (0.0, 0.0);
        for _ in 0..30 {
            at = step(at, (100.0, 40.0)).0;
        }
        assert_eq!(step(at, (100.0, 40.0)), ((100.0, 40.0), true));
    }
}
