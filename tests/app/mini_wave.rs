use super::*;
use std::time::Duration;

#[test]
fn wave_animates_new_heights_and_stops_requesting_idle_frames() {
    let mut motion = Motion::default();
    let now = Instant::now();
    assert!(!motion.advance(&[], now));
    assert!(motion.advance(&[1.0, 0.0], now));
    assert!((0.0..1.0).contains(&motion.values[0]));
    assert_eq!(motion.values[1], 0.0);
    let step = Duration::from_millis(32);
    assert!(motion.advance(&[1.0, 0.5], now + step));
    assert!(motion.values[0] > motion.values[1]);
    assert!(!motion.advance(&[1.0, 0.5], now + step * 6));
    assert_eq!(motion.values, [1.0, 0.5]);
    assert!(!motion.advance(&[], now + step * 7));
    assert!(motion.values.is_empty());
}
