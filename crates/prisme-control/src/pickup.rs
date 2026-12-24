//! Soft takeover: a fader or knob whose position no longer matches its setting (moved
//! from the screen, or another layer) takes it over only once it reaches it, instead of
//! making it jump. The first it tells is where it stands: its setting goes there, unless the
//! jump would be heard.

/// Positions closer than this are the same (on a 0-1 scale).
const NEAR: f32 = 0.02;

#[derive(Debug, Default, Clone)]
pub struct Pickup {
    /// The control's previous position, to see it cross the setting.
    previous: Option<f32>,
    /// The setting the control last gave, to notice it changed elsewhere.
    given: Option<f32>,
}

impl Pickup {
    /// Whether the control at `position` drives a setting now at `current` (both 0-1), which is
    /// `heard` or not.
    pub fn takes(&mut self, position: f32, current: f32, heard: bool) -> bool {
        let first = self.previous.is_none();
        let held = self.given.is_some_and(|g| (g - current).abs() <= NEAR / 4.0);
        let crossed = self.previous.is_some_and(|p| (p - current) * (position - current) <= 0.0);
        let takes = first && !heard || held || crossed || (position - current).abs() <= NEAR;
        self.previous = Some(position);
        self.given = takes.then_some(position);
        takes
    }

    /// The control moved to `position` without driving its setting, which could not move: it
    /// picks the setting up again before it drives it.
    pub fn lose(&mut self, position: f32) {
        self.previous = Some(position);
        self.given = None;
    }

    /// How far the control came to be at `position`, for a setting it moves from wherever that
    /// stands; none on its first move, its place not known before. It picks the setting up again
    /// before it drives it by its position.
    pub fn travelled(&mut self, position: f32) -> Option<f32> {
        let by = self.previous.map(|previous| position - previous);
        self.lose(position);
        by
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_away_from_the_setting_waits_until_it_reaches_it() {
        let mut pickup = Pickup::default();
        assert!(!pickup.takes(0.2, 0.5, true));
        assert!(!pickup.takes(0.4, 0.5, true));
        // crossed between two messages
        assert!(pickup.takes(0.6, 0.5, true));
        assert!(pickup.takes(0.7, 0.6, true));
    }

    #[test]
    fn a_control_on_the_setting_takes_it_at_once() {
        let mut pickup = Pickup::default();
        assert!(pickup.takes(0.51, 0.5, true));
    }

    #[test]
    fn a_control_telling_where_it_stands_takes_its_setting_there_unless_it_is_heard() {
        let mut pickup = Pickup::default();
        assert!(pickup.takes(0.0, 0.5, false));
        assert!(pickup.takes(0.3, 0.0, false), "it drives it from there");
        assert!(!pickup.takes(0.35, 0.9, false), "moved on the screen since: picked up again");
        let mut playing = Pickup::default();
        assert!(!playing.takes(0.0, 0.5, true));
        assert!(!playing.takes(0.1, 0.5, false), "told already");
    }

    #[test]
    fn a_setting_changed_elsewhere_must_be_picked_up_again() {
        let mut pickup = Pickup::default();
        assert!(pickup.takes(0.5, 0.5, true));
        assert!(pickup.takes(0.6, 0.5, true));
        // the screen moved it to 0.9 meanwhile
        assert!(!pickup.takes(0.62, 0.9, true));
        assert!(pickup.takes(0.95, 0.9, true));
    }

    #[test]
    fn a_control_moving_its_setting_by_as_much_as_it_moves_picks_it_up_again() {
        let mut pickup = Pickup::default();
        assert_eq!(pickup.travelled(0.5), None, "where it was is not known");
        assert_eq!(pickup.travelled(0.75), Some(0.25));
        assert_eq!(pickup.travelled(0.5), Some(-0.25));
        assert!(!pickup.takes(0.51, 0.9, true));
        assert!(pickup.takes(0.95, 0.9, true));
    }

    #[test]
    fn a_control_moved_while_its_setting_could_not_move_picks_it_up_again() {
        let mut pickup = Pickup::default();
        assert!(pickup.takes(0.5, 0.5, true));
        pickup.lose(0.6);
        pickup.lose(0.1);
        assert!(!pickup.takes(0.12, 0.5, true), "the setting stayed at 0.5");
        assert!(pickup.takes(0.55, 0.5, true), "crossed it");
    }
}
