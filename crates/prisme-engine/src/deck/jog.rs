//! A controller's jog wheel. Touched, it holds the track like a hand on a record and moves
//! it as it turns (scratching, through [`super::hand`]); let go while it turns fast, it is
//! thrown, and goes on carrying the track until it has slowed, as a record spun back does;
//! turned by its edge while the track plays, it pushes or holds it back for a moment
//! (nudging), but for what it turns by itself once let go; turned while stopped, it moves the
//! track. A record in vinyl control drives the deck: the jog does nothing then.

/// Track time in one turn of a jog wheel: one turn of a record at 33⅓ rpm.
pub const TURN_S: f64 = 1.8;
/// How long a nudge takes to fade to 1/e of itself (exponential decay).
const NUDGE_FADE_S: f64 = 0.1;
/// Turning at least this fast as the hand lets go (turns a second), a wheel is thrown: a record
/// plays at 0.56.
const THROWN: f64 = 1.2;
/// A wheel thrown carries the track no more once slower than this: about as a record plays.
const SPENT: f64 = 0.6;
/// A wheel that tells no turn for this long has stopped (s).
const STOPPED_S: f64 = 0.08;
/// A wheel that tells no touch, held as it turns, is let go once it has told no turn for this long (s).
const HELD_TURNING_S: f64 = 0.15;
/// The speed of a wheel is taken over this long at least (s): its messages come in bunches.
const SPEED_OVER_S: f64 = 0.015;
/// Turning slower than this (turns a second) as the hand lets go, a wheel is as good as stopped.
const TURNING: f64 = 0.1;

#[derive(Debug, Default)]
pub(crate) struct Jog {
    /// Where the track has been taken (s), while a hand or the throw of the wheel holds it.
    held_at_s: Option<f64>,
    /// No hand holds it: the wheel turns by itself.
    thrown: bool,
    /// It tells no touch: a hand holds it as long as it turns.
    by_turning: bool,
    /// Let go as it turned, the wheel goes on by itself: the slowest it was seen to turn since
    /// (turns a second). Its turns push nothing, until it stops or a hand turns it again.
    coasting: Option<f64>,
    spin: Spin,
    /// Speed added by the edge, fading (0.1 = +10 %).
    pub(crate) nudge: f64,
}

/// How fast a wheel turns.
#[derive(Debug, Default)]
struct Spin {
    /// Turns a second, either way.
    speed: f64,
    /// The turns told since `from_s` on the controller's clock.
    turns: f64,
    from_s: Option<f64>,
    /// How long it has told no turn (s), on the engine's clock.
    still_s: f64,
}

impl Spin {
    /// Turned by `turns` at `at_s` on the controller's clock: its speed, when it can be told anew.
    fn turned(&mut self, turns: f64, at_s: f64) -> Option<f64> {
        self.still_s = 0.0;
        // what the first message tells was turned before it
        let Some(from_s) = self.from_s.filter(|from| *from <= at_s) else {
            *self = Self { from_s: Some(at_s), ..Self::default() };
            return None;
        };
        self.turns += turns;
        (at_s - from_s >= SPEED_OVER_S).then(|| {
            *self = Self { speed: self.turns / (at_s - from_s), from_s: Some(at_s), ..Self::default() };
            self.speed
        })
    }

    fn is_still(&self) -> bool {
        self.still_s > STOPPED_S
    }
}

/// What a turn of the jog does to the deck.
#[derive(Debug, PartialEq)]
pub(crate) enum Turn {
    /// The hand holding the track, or the throw of the wheel, moved it there.
    Hand(f64),
    /// The wheel thrown has slowed: the track goes on by itself.
    LetGo,
    /// Moves the stopped track by this much (s).
    Move(f64),
    Nothing,
}

impl Jog {
    /// A hand on the wheel, the track at `position_s`: where the track is under it, on the way of
    /// the wheel if it was thrown.
    pub(crate) fn touch(&mut self, position_s: f64) -> f64 {
        (self.thrown, self.by_turning, self.coasting) = (false, false, None);
        *self.held_at_s.get_or_insert(position_s)
    }

    /// The touch just told was guessed from the wheel turning: it ends as the wheel stops.
    pub(crate) fn held_by_turning(&mut self) {
        self.by_turning = true;
    }

    /// The hand off the wheel: whether the wheel, thrown, still holds the track.
    pub(crate) fn let_go(&mut self) -> bool {
        let speed = if self.spin.is_still() { 0.0 } else { self.spin.speed };
        self.thrown = self.touched() && speed.abs() >= THROWN;
        self.coasting = (speed.abs() >= TURNING).then_some(speed);
        if !self.thrown {
            self.drop_track();
        }
        self.thrown
    }

    /// The track put at `position_s` by something else (a cue, a jump, a search): the hand on the
    /// wheel holds it there, a wheel thrown lets go of it. Whether a hand holds it.
    pub(crate) fn placed(&mut self, position_s: f64) -> bool {
        if self.touched() {
            self.held_at_s = Some(position_s);
        } else {
            self.drop_track();
        }
        self.touched()
    }

    /// Neither hand nor throw holds the track any more.
    pub(crate) fn drop_track(&mut self) {
        (self.held_at_s, self.thrown, self.by_turning) = (None, false, false);
    }

    /// A hand is on it.
    pub(crate) fn touched(&self) -> bool {
        self.held_at_s.is_some() && !self.thrown
    }

    /// Turned by `turns` (positive forwards) at `at_s` on the controller's clock, the track playing
    /// or not; a turn by the edge adds `nudge` to its speed (1 = +100 %), and half of it at most.
    pub(crate) fn turn(&mut self, turns: f64, nudge: f64, at_s: f64, playing: bool) -> Turn {
        if let Some(speed) = self.spin.turned(turns, at_s) {
            self.coasting = self.coasting.and_then(|slowest| coasts(slowest, speed));
        }
        if self.thrown && self.spin.speed.abs() < SPENT {
            self.drop_track();
            return Turn::LetGo;
        }
        if let Some(held) = self.held_at_s.as_mut() {
            *held += turns * TURN_S;
            Turn::Hand(*held)
        } else if playing {
            if self.coasting.is_none() {
                self.nudge = (self.nudge + turns * nudge).clamp(-nudge / 2.0, nudge / 2.0);
            }
            Turn::Nothing
        } else {
            Turn::Move(turns * TURN_S)
        }
    }

    /// The next `seconds`: the nudge fades. Whether the wheel, thrown or held as it turned, stopped
    /// meanwhile and let go of the track.
    pub(crate) fn step(&mut self, seconds: f64) -> bool {
        self.nudge *= (-seconds / NUDGE_FADE_S).exp();
        if self.nudge.abs() < 1e-6 {
            self.nudge = 0.0;
        }
        self.spin.still_s += seconds;
        if self.spin.is_still() {
            self.coasting = None;
        }
        let spent =
            self.thrown && self.spin.is_still() || self.by_turning && self.spin.still_s > HELD_TURNING_S;
        if spent {
            self.drop_track();
        }
        spent
    }
}

/// The slowest a wheel left alone has turned, `slowest` until then, now that it turns at `speed`;
/// none if a hand turns it: left alone, it only slows down.
fn coasts(slowest: f64, speed: f64) -> Option<f64> {
    let alone = speed * slowest >= 0.0 && speed.abs() <= slowest.abs() * 1.5 + TURNING;
    alone.then(|| if speed.abs() < slowest.abs() { speed } else { slowest })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NUDGE: f64 = 0.6;

    /// The wheel turned at `speed` turns a second for `seconds` from `from_s`, a message a
    /// millisecond, the engine running: what each did.
    fn turned(jog: &mut Jog, speed: f64, from_s: f64, seconds: f64, playing: bool) -> Vec<Turn> {
        let messages = (seconds * 1000.0).round() as usize;
        (0..messages)
            .map(|n| {
                jog.step(0.001);
                jog.turn(speed / 1000.0, NUDGE, from_s + n as f64 / 1000.0, playing)
            })
            .collect()
    }

    fn at(turn: &Turn) -> f64 {
        match turn {
            Turn::Hand(position_s) => *position_s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn touched_it_carries_the_track() {
        let mut jog = Jog::default();
        assert_eq!(jog.touch(10.0), 10.0);
        assert!((at(&jog.turn(0.5, NUDGE, 0.0, true)) - 10.9).abs() < 1e-9);
        assert!((at(&jog.turn(-1.0, NUDGE, 1.0, true)) - 9.1).abs() < 1e-9);
        assert!(!jog.let_go(), "slow, it holds nothing by itself");
        assert!(!jog.touched());
    }

    #[test]
    fn thrown_it_carries_the_track_until_it_slows() {
        let mut jog = Jog::default();
        jog.touch(10.0);
        let back = turned(&mut jog, -3.0, 0.0, 0.1, true);
        assert!(jog.let_go(), "spun back");
        assert!(!jog.touched());
        let spinning = turned(&mut jog, -2.0, 0.1, 0.3, true);
        assert!((at(&spinning[299]) - (at(&back[99]) - 0.6 * TURN_S)).abs() < 1e-9, "with the wheel");
        let slowed = turned(&mut jog, -0.4, 0.4, 0.1, true);
        assert_eq!(slowed.iter().filter(|t| **t == Turn::LetGo).count(), 1);
        assert_eq!(slowed[99], Turn::Nothing);
        assert_eq!(jog.nudge, 0.0, "nobody turns it");
    }

    #[test]
    fn what_a_wheel_let_go_turns_by_itself_pushes_nothing_until_a_hand_turns_it() {
        let released = |speed: f64| {
            let mut jog = Jog::default();
            jog.touch(10.0);
            turned(&mut jog, speed, 0.0, 0.1, true);
            assert!(!jog.let_go());
            jog
        };
        let mut slowing = released(0.8);
        for (n, speed) in [0.8, 0.6, 0.4, 0.2].into_iter().enumerate() {
            turned(&mut slowing, speed, 0.1 + 0.05 * n as f64, 0.05, true);
        }
        assert_eq!(slowing.nudge, 0.0);
        slowing.step(0.1);
        turned(&mut slowing, 0.2, 0.4, 0.05, true);
        assert!(slowing.nudge > 0.0, "it had stopped");

        let mut pushed = released(0.3);
        turned(&mut pushed, 1.0, 0.1, 0.05, true);
        assert!(pushed.nudge > 0.0, "faster, a hand does");
        let mut turned_back = released(0.3);
        turned(&mut turned_back, -0.3, 0.1, 0.05, true);
        assert!(turned_back.nudge < 0.0, "the other way too");
    }

    #[test]
    fn a_wheel_thrown_that_stops_dead_lets_go_of_the_track() {
        let mut jog = Jog::default();
        jog.touch(10.0);
        turned(&mut jog, 3.0, 0.0, 0.1, true);
        assert!(jog.let_go());
        assert!(!jog.step(0.05), "between two messages");
        assert!(jog.step(0.05), "stopped, or unplugged");
        assert!(!jog.step(0.05), "told once");
    }

    #[test]
    fn a_wheel_that_tells_no_touch_is_held_while_it_turns() {
        let mut jog = Jog::default();
        jog.touch(10.0);
        jog.held_by_turning();
        assert!((at(&jog.turn(0.5, 0.0, 0.0, true)) - 10.9).abs() < 1e-9);
        assert!(!jog.step(0.1), "between two messages of a slow scratch");
        jog.turn(-0.1, 0.0, 0.1, true);
        assert!(!jog.step(0.1));
        assert!(jog.step(0.1), "stopped");
        assert!(!jog.touched());
        jog.touch(10.0);
        assert!(!jog.step(1.0), "a hand that is told stays");
    }

    #[test]
    fn a_wheel_caught_as_it_spins_is_held_where_it_took_the_track() {
        let mut jog = Jog::default();
        jog.touch(10.0);
        turned(&mut jog, 3.0, 0.0, 0.1, true);
        jog.let_go();
        let spun = turned(&mut jog, 2.0, 0.1, 0.1, true);
        assert_eq!(jog.touch(99.0), at(&spun[99]), "not where the engine shows it, a moment behind");
        assert!(jog.touched());
        turned(&mut jog, 0.1, 0.2, 0.1, true);
        assert!(!jog.let_go(), "held still, then let go");
    }

    #[test]
    fn a_track_put_elsewhere_stays_under_the_hand_and_leaves_a_wheel_thrown() {
        let mut jog = Jog::default();
        assert!(!jog.placed(50.0), "no hand");
        jog.touch(10.0);
        assert!(jog.placed(50.0));
        assert!((at(&jog.turn(0.5, NUDGE, 0.0, true)) - 50.9).abs() < 1e-9);
        turned(&mut jog, -3.0, 0.1, 0.1, true);
        assert!(jog.let_go());
        assert!(!jog.placed(20.0));
        assert_eq!(jog.turn(-0.01, NUDGE, 0.3, true), Turn::Nothing, "its edge nudges the track playing");
    }

    #[test]
    fn a_touch_let_go_long_after_a_fast_turn_throws_nothing() {
        let mut jog = Jog::default();
        jog.touch(10.0);
        turned(&mut jog, 3.0, 0.0, 0.1, true);
        jog.step(0.2);
        assert!(!jog.let_go());
    }

    #[test]
    fn its_edge_nudges_a_playing_track_for_a_moment_by_so_much_a_turn() {
        let mut jog = Jog::default();
        assert_eq!(jog.turn(0.1, NUDGE, 0.0, true), Turn::Nothing);
        assert!((jog.nudge - 0.06).abs() < 1e-9);
        jog.step(NUDGE_FADE_S);
        assert!((jog.nudge - 0.06 / std::f64::consts::E).abs() < 1e-9);
        jog.turn(10.0, NUDGE, 1.0, true);
        assert_eq!(jog.nudge, 0.3);
    }

    #[test]
    fn it_moves_a_stopped_track() {
        let mut jog = Jog::default();
        assert!(matches!(jog.turn(-0.25, NUDGE, 0.0, false), Turn::Move(s) if (s + 0.45).abs() < 1e-9));
        assert_eq!(jog.nudge, 0.0);
    }
}
