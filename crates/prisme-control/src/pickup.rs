//! Soft takeover: a fader or knob whose position no longer matches its setting (moved
//! from the screen, or another layer) takes it over only once it reaches it, instead of
//! making it jump. The first it tells is where it stands: its setting goes there, or waits to
//! while the jump would be heard or the setting cannot move.

/// Positions closer than this are the same (on a 0-1 scale).
const NEAR: f32 = 0.02;

#[derive(Debug, Default, Clone)]
pub struct Pickup {
    /// The control's previous position, to see it cross the setting.
    previous: Option<f32>,
    /// The setting the control last gave, to notice it changed elsewhere.
    given: Option<f32>,
    /// The setting has yet to go where the control stands.
    waits: bool,
}

impl Pickup {
    /// Whether the control at `position` drives a setting now at `current` (both 0-1), which is
    /// `heard` or not.
    pub fn takes(&mut self, position: f32, current: f32, heard: bool) -> bool {
        let first = self.waits();
        let held = self.holds(current);
        let near = |position: f32| (position - current).abs() <= NEAR;
        let reached = self.previous.is_some_and(|p| near(p) || (p - current) * (position - current) <= 0.0);
        let takes = first && !heard || held || reached || near(position);
        *self = Self { previous: Some(position), given: takes.then_some(position), waits: first && !takes };
        takes
    }

    /// The control last gave its setting, still at `current`.
    fn holds(&self, current: f32) -> bool {
        self.given.is_some_and(|given| (given - current).abs() <= NEAR / 4.0)
    }

    /// Whether the control, standing at `position`, has yet to be brought to its setting, now at
    /// `current`, to drive it.
    pub fn apart(&self, position: f32, current: f32) -> bool {
        !self.holds(current) && (position - current).abs() > NEAR
    }

    /// The control moved to `position` without driving its setting, which could not move, or driving
    /// another by then: it is picked up again before it is driven, or still waits to go where the control stands.
    pub fn lose(&mut self, position: f32) {
        *self = Self { previous: Some(position), given: None, waits: self.waits() };
    }

    /// The setting is put where the control stands, at `position`.
    pub fn put(&mut self, position: f32) {
        *self = Self { previous: Some(position), given: Some(position), waits: false };
    }

    /// Whether the setting has yet to go where the control stands: never told, or not able to.
    pub fn waits(&self) -> bool {
        self.previous.is_none() || self.waits
    }

    /// How far the control came to be at `position`, for a setting it moves from wherever that
    /// stands; none on its first move, its place not known before. It picks the setting up again
    /// before it drives it by its position.
    pub fn travelled(&mut self, position: f32) -> Option<f32> {
        let by = self.previous.map(|previous| position - previous);
        *self = Self { previous: Some(position), given: None, waits: false };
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
    }

    #[test]
    fn a_setting_heard_waits_to_go_where_its_control_stands() {
        let mut pickup = Pickup::default();
        assert!(pickup.waits(), "nothing told yet");
        assert!(!pickup.takes(0.0, 0.5, true) && pickup.waits());
        assert!(!pickup.takes(0.1, 0.5, true) && pickup.waits(), "moved meanwhile");
        assert!(pickup.takes(0.1, 0.5, false) && !pickup.waits(), "it stopped");
        assert!(!pickup.takes(0.1, 0.9, false), "moved on the screen since: left there");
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
    fn a_control_is_apart_from_a_setting_changed_elsewhere_until_it_reaches_it() {
        let mut pickup = Pickup::default();
        assert!(pickup.apart(0.2, 0.5) && !pickup.apart(0.51, 0.5));
        assert!(pickup.takes(0.8, 0.8, true));
        assert!(!pickup.apart(0.9, 0.8), "it drives it");
        assert!(pickup.apart(0.8, 0.52), "changed meanwhile");
        assert!(!pickup.takes(0.7, 0.52, true) && pickup.apart(0.7, 0.52));
        assert!(pickup.takes(0.5, 0.52, true) && !pickup.apart(0.5, 0.5));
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

    #[test]
    fn a_control_back_on_its_setting_drives_it_however_fast_it_leaves() {
        let mut pickup = Pickup::default();
        assert!(pickup.takes(0.5, 0.5, true));
        pickup.lose(0.9);
        pickup.lose(0.505);
        assert!(pickup.takes(0.7, 0.5, true));
    }

    #[test]
    fn a_control_telling_where_it_stands_to_a_setting_that_cannot_move_is_not_forgotten() {
        let mut pickup = Pickup::default();
        pickup.lose(0.1);
        pickup.lose(0.2);
        assert!(pickup.waits() && pickup.takes(0.2, 0.5, false));
        pickup.lose(0.3);
        assert!(!pickup.waits(), "from then on, it is picked up");
    }
}
