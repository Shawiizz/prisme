//! What each action does, by its target, with what its control gives: a key pressed or let go,
//! a fader's position, an encoder's steps.

use super::cues::mark_slot;
use super::{deck, fx, general, mixer, sampler, transport, Performing, Source};
use crate::error::{AppError, AppResult};
use crate::state::{lock, Section};
use prisme_actions::available::available;
use prisme_actions::input::{Given, Input, KEY_STEPS};
use prisme_actions::pads::ROLL_BEATS;
use prisme_actions::perform::MainView;
use prisme_actions::position::FX_PERIODS;
use prisme_actions::scales::{
    balance_amount, eq_gain, eq_knob, filter_amount, headphone_gain, live_gain, live_knob, next_tempo_range,
    trim_gain, Tempo,
};
use prisme_actions::screen::{tempo_moved, tempo_shown, Drive, TempoMoved};
use prisme_actions::switch::LiveSource;
use prisme_actions::switch::Switch;
use prisme_actions::view::{band_index, LoopEdge};
use prisme_control::{
    AutoDjAction, Beats, DeckAction, DeckSwitch, Effect, FxAction, GeneralAction, Kind, LibraryAction,
    MixerAction, MixerSwitch, Target, UnitAction, FX_SLOTS,
};
use prisme_engine::CrossfaderCurve;
use prisme_engine::{Chain, Command};
use prisme_library::CueSlot;
use transport::{COARSE_TEMPO_STEP, PITCH_BEND, SMALL_BEND, TEMPO_STEP};

impl Performing<'_> {
    /// Performs `target` driven by `input`: nothing on a deck not in use, nor for a light, nor
    /// for an action of a deck or of the unit of effects that can do nothing as it stands (see
    /// `available`), whose control picks its setting up again once it can; refused if its deck's
    /// record holds it in place and it would move its track. A key let go goes through, letting
    /// go of what it held.
    pub(super) fn perform(&self, target: &Target, input: Input) -> AppResult<()> {
        if target.kind() == Kind::Light
            || target.deck().is_some_and(|deck| self.state.deck_in_use(deck).is_err())
        {
            return Ok(());
        }
        let decided = matches!(target, Target::Deck(..) | Target::Unit(_));
        if decided && (target.kind() != Kind::Button || input.amount() > 0.0) {
            if !available(self, target) {
                if let Source::Controller(moved) = self.source() {
                    lock(&self.actions.inputs).lose(&moved.device, target, input);
                }
                return Ok(());
            }
            if let Target::Deck(deck, action) = *target {
                transport::record_allows(self.state, deck, action)?;
            }
        }
        if let Target::Deck(deck, action @ (DeckAction::Jog | DeckAction::JogTouch | DeckAction::JogSearch)) =
            *target
        {
            return deck::turn(self, deck, action, input);
        }
        let only_stands = self.actions.only_stands(self.source(), target, input);
        let Some(given) = self.given(target, input) else { return Ok(()) };
        if let (Target::Deck(deck, DeckAction::Volume), true, Given::Value(gain)) =
            (target, only_stands, given)
        {
            // no fader start of a fader that did not move
            return mixer::put_volume(self.state, *deck, gain);
        }
        if let Some((switch, turn)) = Switch::of(target).filter(|_| given.pressed()) {
            return self.switch(switch, turn.turns(switch.is_on(self)));
        }
        match *target {
            Target::Deck(deck, action) => self.deck(deck, action, given),
            Target::Mixer(action) => self.mixer(action, given),
            Target::Unit(UnitAction::Fx(slot, action)) => self.fx(Chain::Unit, slot, action, given),
            Target::Unit(_) if !given.pressed() => Ok(()),
            Target::Unit(UnitAction::SavedNext) => fx::step_fx_chain(self.state, Chain::Unit, 1),
            Target::Unit(UnitAction::SavedPrevious) => fx::step_fx_chain(self.state, Chain::Unit, -1),
            // switched above
            Target::Unit(UnitAction::Chain(_) | UnitAction::On(..)) => {
                Err(AppError::NotPerformed(target.to_string()))
            }
            Target::Library(LibraryAction::PreviewSeek) => match given {
                Given::Steps(steps) => self.skip_preview(steps),
                Given::Value(_) => Ok(()),
            },
            Target::Library(action @ (LibraryAction::Browse | LibraryAction::Lists)) => {
                self.browse(action, given)
            }
            Target::Library(action) if given.pressed() => self.load(action),
            Target::Library(_) => Ok(()),
            Target::General(action) => self.general(action, given),
            Target::AutoDj(action) if given.pressed() => self.auto_dj_key(action),
            Target::AutoDj(_) => Ok(()),
            Target::Shift(_) | Target::Mode { .. } => Err(AppError::NotPerformed(target.to_string())),
        }
    }

    /// A key of the Auto DJ pressed: nothing before it runs.
    fn auto_dj_key(&self, action: AutoDjAction) -> AppResult<()> {
        if let Some(auto_dj) = self.auto_dj() {
            match action {
                AutoDjAction::Toggle => auto_dj.toggle(),
                AutoDjAction::Fade => auto_dj.fade_now(),
                AutoDjAction::Skip => auto_dj.skip(),
            }
        }
        Ok(())
    }

    /// An action of `deck` given `given`, by the kind of control it suits.
    fn deck(&self, deck: usize, action: DeckAction, given: Given) -> AppResult<()> {
        if let DeckAction::Fx(slot, action) = action {
            return self.fx(Chain::Deck(deck), slot, action, given);
        }
        match (action.kind(), given) {
            (Kind::Fader, Given::Value(at)) => self.deck_fader(deck, action, at),
            // never: an encoder's steps on a fader are given as its position
            (Kind::Fader, Given::Steps(_)) => Ok(()),
            (Kind::Encoder, _) => self.deck_encoder(deck, action, given),
            (Kind::Button, _) => self.deck_key(deck, action, given),
            (Kind::Light, _) => Err(AppError::NotPerformed(Target::Deck(deck, action).to_string())),
        }
    }

    /// An encoder of `deck` turned by so many steps.
    fn deck_encoder(&self, deck: usize, action: DeckAction, given: Given) -> AppResult<()> {
        let state = self.state;
        let steps = match given {
            Given::Steps(steps) => steps,
            Given::Value(_) => 0,
        };
        match action {
            DeckAction::GridMove => self.edit_grid(deck, action, given),
            DeckAction::Tempo => self.step_tempo(deck, steps, TEMPO_STEP),
            _ if steps == 0 => Ok(()),
            DeckAction::Size => deck::scale_size(state, deck, 2f64.powi(steps)),
            DeckAction::LoopMove => self.move_loop(deck, steps),
            DeckAction::LoopInMove => self.move_loop_edge(deck, LoopEdge::In, steps),
            DeckAction::LoopOutMove => self.move_loop_edge(deck, LoopEdge::Out, steps),
            // turned by `perform`
            _ => Err(AppError::NotPerformed(Target::Deck(deck, action).to_string())),
        }
    }

    /// A key of `deck` pressed or let go: an action while held, else one when pressed.
    fn deck_key(&self, deck: usize, action: DeckAction, given: Given) -> AppResult<()> {
        if let DeckAction::Sample(slot, action) = action {
            return self.sample_key(deck, slot, action, given);
        }
        match self.deck_held(deck, action, given.pressed()) {
            Some(done) => done,
            None if given.pressed() => self.deck_pressed(deck, action, given),
            None => Ok(()),
        }
    }

    /// An action of `deck` its key drives while `held`, stopped when it is let go; none for the
    /// others, done when it is pressed.
    fn deck_held(&self, deck: usize, action: DeckAction, held: bool) -> Option<AppResult<()>> {
        let state = self.state;
        let send = |command| transport::send(state, deck, command);
        let bend =
            |amount: f64| send(Command::SetPitchBend { deck, amount: if held { amount } else { 0.0 } });
        Some(match action {
            DeckAction::Spinback => send(Command::SpinBack { deck, held }),
            DeckAction::Censor => send(Command::Censor { deck, active: held }),
            DeckAction::ReverseHeld => send(Command::HoldReverse { deck, held }),
            DeckAction::SlipHeld => send(Command::SetSlip { deck, enabled: held }),
            DeckAction::BendDown => bend(-PITCH_BEND),
            DeckAction::BendUp => bend(PITCH_BEND),
            DeckAction::BendDownSmall => bend(-SMALL_BEND),
            DeckAction::BendUpSmall => bend(SMALL_BEND),
            DeckAction::PushSlower => send(Command::Push { deck, way: if held { -1.0 } else { 0.0 } }),
            DeckAction::PushFaster => send(Command::Push { deck, way: if held { 1.0 } else { 0.0 } }),
            DeckAction::EqKill(band) => mixer::set_eq_kill(state, deck, band, held),
            DeckAction::Cue => self.cue(deck, held),
            DeckAction::Roll(roll) => self.roll(deck, Beats(ROLL_BEATS[roll]), held),
            DeckAction::RollBeats(beats) => self.roll(deck, beats, held),
            DeckAction::Slice(slice) => self.slice(deck, slice, held),
            DeckAction::Cut(cut) => self.cut(deck, cut, held),
            DeckAction::PadFx(pad) => self.pad_fx(deck, pad, held),
            DeckAction::SearchBack => self.search(deck, -1.0, held),
            DeckAction::SearchForward => self.search(deck, 1.0, held),
            _ => return None,
        })
    }

    /// A key of `deck` pressed whose action is done then.
    fn deck_pressed(&self, deck: usize, action: DeckAction, given: Given) -> AppResult<()> {
        if let Some(done) = self.loop_key(deck, action) {
            return done;
        }
        let state = self.state;
        let send = |command| transport::send(state, deck, command);
        let size = || lock(&state.decks)[deck].size_beats;
        let key = || state.with_track(deck, |t| i32::from(t.key_shift)).unwrap_or(0);
        match action {
            DeckAction::Play => self.play(deck),
            DeckAction::CuePlay => self.to_cue(deck, Some(true)),
            DeckAction::CueStop => self.to_cue(deck, Some(false)),
            DeckAction::CueGoto => self.to_cue(deck, None),
            DeckAction::CueSet => self.set_cue_here(deck),
            DeckAction::Start => self.to(deck, 0.0, Some(false)),
            DeckAction::StartPlay => self.to(deck, 0.0, Some(true)),
            DeckAction::StartKeep => self.to(deck, 0.0, None),
            DeckAction::End => match state.deck_status(deck) {
                Ok(status) if status.duration_s > 0.0 => self.seek(deck, status.duration_s),
                _ => Ok(()),
            },
            DeckAction::HotCue(slot) => self.hot_cue(deck, slot),
            DeckAction::HotCueDelete(slot) => self.delete_cue(deck, CueSlot::Hot(slot as u8)),
            DeckAction::Mark(mark) => self.mark(deck, mark),
            DeckAction::MarkDelete(mark) => self.delete_cue(deck, mark_slot(mark)),
            DeckAction::FxPart => self.next_fx_part(deck),
            DeckAction::FxSavedNext => fx::step_fx_chain(state, Chain::Deck(deck), 1),
            DeckAction::FxSavedPrevious => fx::step_fx_chain(state, Chain::Deck(deck), -1),
            DeckAction::FilterToggle => self.toggle_filter(deck),
            DeckAction::EqKillToggle(band) => {
                let killed = lock(&state.decks)[deck].strip.kills[band_index(band)];
                mixer::set_eq_kill(state, deck, band, !killed)
            }
            DeckAction::Tap => self.tap(deck),
            DeckAction::KeySync => self.sync_key(deck),
            DeckAction::Stem(part) => deck::toggle_stem(state, deck, part),
            DeckAction::Brake => send(Command::Brake { deck }),
            DeckAction::JumpBeats(Beats(beats)) => self.jump(deck, beats),
            DeckAction::JumpBack => self.jump(deck, -size()),
            DeckAction::JumpForward => self.jump(deck, size()),
            DeckAction::SizeHalve => deck::scale_size(state, deck, 0.5),
            DeckAction::SizeDouble => deck::scale_size(state, deck, 2.0),
            DeckAction::SyncLeader => deck::toggle_leader(state, deck),
            DeckAction::SyncOnce => deck::match_once(state, deck),
            DeckAction::TempoReset => self.set_tempo(deck, 1.0),
            DeckAction::TempoUp => self.step_tempo(deck, 1, TEMPO_STEP),
            DeckAction::TempoDown => self.step_tempo(deck, -1, TEMPO_STEP),
            DeckAction::TempoUpCoarse => self.step_tempo(deck, 1, COARSE_TEMPO_STEP),
            DeckAction::TempoDownCoarse => self.step_tempo(deck, -1, COARSE_TEMPO_STEP),
            DeckAction::VinylAbsolute => deck::set_mode(state, deck, Drive::Absolute),
            DeckAction::VinylRelative => deck::set_mode(state, deck, Drive::Relative),
            DeckAction::VinylNext => {
                let chosen = {
                    let d = &lock(&state.decks)[deck];
                    Drive::of(d.passthrough, d.vinyl_enabled, d.vinyl_mode, false)
                };
                deck::set_mode(state, deck, chosen.next())
            }
            DeckAction::TempoRange => self.next_tempo_range(Some(deck), 1),
            DeckAction::TempoRangePrevious => self.next_tempo_range(Some(deck), -1),
            DeckAction::KeyUp => deck::key_to(state, deck, key() + 1),
            DeckAction::KeyDown => deck::key_to(state, deck, key() - 1),
            DeckAction::KeyReset => deck::key_to(state, deck, 0),
            DeckAction::KeyTo(semitones) => deck::key_to(state, deck, semitones),
            DeckAction::HeadphonesSolo => mixer::solo_cue(state, deck),
            DeckAction::CrossfaderSide(side) => mixer::set_crossfader_side(state, deck, side),
            DeckAction::Eject => self.eject(deck),
            DeckAction::GridHere
            | DeckAction::GridBar
            | DeckAction::GridPin
            | DeckAction::GridUnpin
            | DeckAction::GridEarlier
            | DeckAction::GridLater
            | DeckAction::GridFaster
            | DeckAction::GridSlower => self.edit_grid(deck, action, given),
            // switched by `perform`, the touch of a jog wheel too, or held above
            _ => Err(AppError::NotPerformed(Target::Deck(deck, action).to_string())),
        }
    }

    /// A fader of `deck` put `at` a position (0 to 1), on its scale.
    fn deck_fader(&self, deck: usize, action: DeckAction, at: f32) -> AppResult<()> {
        let state = self.state;
        let target = Target::Deck(deck, action);
        match action {
            DeckAction::Pitch => {
                let tempo = Tempo { ratio: tempo_shown(self, deck), range: state.tempo_range(deck) };
                self.set_tempo(deck, tempo.at(at))
            }
            DeckAction::Volume => mixer::set_volume(state, deck, at),
            DeckAction::Trim => mixer::set_trim(state, deck, trim_gain(at)),
            DeckAction::Eq(band) => {
                let cut = state.preferences.read(|p| p.mixer.eq_cut);
                let gain = eq_gain(at, cut);
                mixer::set_eq(state, deck, band, gain)?;
                self.memory().faders.give_silent_end(&target, at, eq_knob(gain, cut));
                state.moved(Section::Decks);
                Ok(())
            }
            DeckAction::Filter => mixer::set_filter(state, deck, filter_amount(at)),
            DeckAction::Position => match state.deck_status(deck).map(|s| s.duration_s) {
                Ok(duration_s) if duration_s > 0.0 => self.seek(deck, f64::from(at) * duration_s),
                _ => Ok(()),
            },
            // a track's key, 12 semitones down to 12 up
            DeckAction::Key => {
                let step = self.memory().faders.give_stepped(&target, at, KEY_STEPS);
                deck::set_key_shift(state, deck, step as i8 - 12)
            }
            DeckAction::SamplerGain => sampler::set_sampler_gain(state, deck, at),
            DeckAction::StemLevel(part) => deck::set_stem_level(state, deck, part, at),
            DeckAction::FxKnob(knob) => self.deck(deck, self.fx_knob(deck, knob), Given::Value(at)),
            DeckAction::FxSuper => {
                (0..FX_SLOTS).try_for_each(|slot| fx::set_fx_amount(state, Chain::Deck(deck), slot, at))
            }
            // a key or an encoder, never given a position here (see `Performing::deck`)
            _ => Err(AppError::NotPerformed(target.to_string())),
        }
    }

    /// `switch` turned `on` or off.
    fn switch(&self, switch: Switch, on: bool) -> AppResult<()> {
        let state = self.state;
        match switch {
            Switch::Deck(deck, switch) => {
                if on && matches!(switch, DeckSwitch::Passthrough | DeckSwitch::Vinyl) {
                    deck::need_input(self.state, deck)?;
                }
                let send = |command| transport::send(state, deck, command);
                match switch {
                    DeckSwitch::Sync => deck::set_sync(state, deck, on),
                    DeckSwitch::Slip => send(Command::SetSlip { deck, enabled: on }),
                    DeckSwitch::Reverse => send(Command::SetReverse { deck, enabled: on }),
                    DeckSwitch::Repeat => deck::set_repeat(state, deck, on),
                    DeckSwitch::FaderStart => mixer::set_fader_start(state, deck, on),
                    DeckSwitch::KeyLock => deck::set_key_lock(state, deck, on),
                    DeckSwitch::Headphones => mixer::set_deck_cue(state, deck, on),
                    DeckSwitch::Mute => mixer::set_mute(state, deck, on),
                    DeckSwitch::Passthrough => deck::set_passthrough(state, deck, on),
                    DeckSwitch::Vinyl => deck::set_vinyl_enabled(state, deck, on),
                    DeckSwitch::JogScratch => deck::set_jog_scratch(state, deck, on),
                    DeckSwitch::LoopInAdjust => self.adjust_loop(deck, LoopEdge::In, on),
                    DeckSwitch::LoopOutAdjust => self.adjust_loop(deck, LoopEdge::Out, on),
                    DeckSwitch::FxChain => fx::set_fx_chain_enabled(state, Chain::Deck(deck), on),
                }
            }
            Switch::Fx(deck, slot) => fx::set_fx_enabled(state, Chain::Deck(deck), slot, on),
            Switch::UnitFx(slot) => fx::set_fx_enabled(state, Chain::Unit, slot, on),
            Switch::UnitChain => fx::set_fx_chain_enabled(state, Chain::Unit, on),
            Switch::UnitOn(on_what) => fx::set_unit_on(state, on_what, on),
            Switch::Mixer(MixerSwitch::HeadphonesSplit) => mixer::set_split_cue(state, on),
            Switch::Mixer(MixerSwitch::Talkover) => mixer::set_talkover(state, on),
            Switch::Mixer(MixerSwitch::CrossfaderReverse) => mixer::set_crossfader_reverse(state, on),
            Switch::LiveOn(live) => mixer::set_live_on(state, live, on),
            Switch::LiveCue(live) => mixer::set_live_cue(state, live, on),
            Switch::Quantize => general::set_quantize(state, on),
        }
    }

    /// An action of slot `slot` of `chain` given `given`: a key's held or pressed, a fader's
    /// position on its scale, an encoder's steps.
    fn fx(&self, chain: Chain, slot: usize, action: FxAction, given: Given) -> AppResult<()> {
        let state = self.state;
        let target = match chain {
            Chain::Deck(deck) => Target::Deck(deck, DeckAction::Fx(slot, action)),
            Chain::Unit => Target::Unit(UnitAction::Fx(slot, action)),
        };
        let current = || fx::slot(state, chain, slot);
        let scale_period = |steps: i32| {
            let (shortest, longest) = (FX_PERIODS[0], FX_PERIODS[FX_PERIODS.len() - 1]);
            let beats = current().beats * 2f32.powi(steps);
            fx::set_fx_beats(state, chain, slot, beats.clamp(shortest, longest))
        };
        match (action, given) {
            (FxAction::Held, _) => fx::set_fx_enabled(state, chain, slot, given.pressed()),
            (FxAction::Beats, Given::Steps(steps)) if steps != 0 => scale_period(steps),
            (FxAction::Mix, Given::Value(at)) => fx::set_fx_mix(state, chain, slot, at),
            (FxAction::Amount, Given::Value(at)) => fx::set_fx_amount(state, chain, slot, at),
            (FxAction::Param2, Given::Value(at)) => fx::set_fx_param2(state, chain, slot, at),
            (FxAction::Period, Given::Value(at)) => {
                let beats = FX_PERIODS[self.memory().faders.give_stepped(&target, at, FX_PERIODS.len())];
                if current().beats == beats {
                    return Ok(());
                }
                fx::set_fx_beats(state, chain, slot, beats)
            }
            (FxAction::Kind, Given::Value(at)) => {
                let kind = Effect::NAMED[self.memory().faders.give_stepped(&target, at, Effect::NAMED.len())];
                if current().kind == kind {
                    return Ok(());
                }
                fx::set_fx(state, chain, slot, kind)
            }
            // no steps, or an encoder given a position and a fader given steps: never
            (
                FxAction::Beats
                | FxAction::Mix
                | FxAction::Amount
                | FxAction::Param2
                | FxAction::Period
                | FxAction::Kind,
                _,
            ) => Ok(()),
            (FxAction::Effect(effect), _) => self.hold_fx(chain, slot, effect, given.pressed()),
            _ if !given.pressed() => Ok(()),
            (FxAction::BeatsHalve, _) => scale_period(-1),
            (FxAction::BeatsDouble, _) => scale_period(1),
            (FxAction::Next, _) => fx::cycle_fx(state, chain, slot, 1),
            (FxAction::Previous, _) => fx::cycle_fx(state, chain, slot, -1),
            (FxAction::Focus, _) => match chain {
                Chain::Deck(deck) => self.focus_fx(deck, slot),
                Chain::Unit => Err(AppError::NotPerformed(target.to_string())),
            },
            // switched by `perform`
            (FxAction::Enabled(_), _) => Err(AppError::NotPerformed(target.to_string())),
        }
    }

    /// So many beats ahead, or back below zero.
    fn jump(&self, deck: usize, beats: f64) -> AppResult<()> {
        transport::beat_jump(self.state, self.auto_dj().as_deref(), deck, beats)
    }

    /// The tempo of `deck` moved by so many steps from where it is, and kept: on the step, so
    /// that steps back bring it to the track's own again. A controller's go past its fader's
    /// range too, from a tempo there (kept from a sync, given by the Auto DJ) as from any; the
    /// interface's stop at its ends, as its fader's cap does.
    fn step_tempo(&self, deck: usize, steps: i32, step: f64) -> AppResult<()> {
        if steps == 0 {
            return Ok(());
        }
        let ratio = tempo_shown(self, deck) + f64::from(steps) * step;
        let mut ratio = ((ratio / TEMPO_STEP).round() * TEMPO_STEP).max(0.0);
        if matches!(self.source(), Source::Interface { .. }) {
            let range = self.state.tempo_range(deck);
            ratio = ratio.clamp(1.0 - range, 1.0 + range);
        }
        self.set_tempo(deck, ratio)
    }

    /// `deck` at the tempo `ratio` of its track: on its own, or locked by SYNC by moving the deck it
    /// follows, both keeping together.
    fn set_tempo(&self, deck: usize, ratio: f64) -> AppResult<()> {
        match tempo_moved(self, deck) {
            TempoMoved::Own => deck::set_pitch(self.state, deck, ratio),
            TempoMoved::Leader { deck: leader, ratio: between } => {
                deck::set_pitch(self.state, leader, ratio / between)
            }
            TempoMoved::Nothing => Ok(()),
        }
    }

    /// The range of the tempo fader of `deck`, or of them all (`None`), `step` places on.
    fn next_tempo_range(&self, deck: Option<usize>, step: isize) -> AppResult<()> {
        let range = match deck {
            Some(deck) => self.state.tempo_range(deck),
            None => self.state.preferences.read(|p| p.dj.pitch_range),
        };
        deck::set_tempo_range(self.state, deck, next_tempo_range(range, step))
    }

    /// An action of the mixer, given `given`.
    fn mixer(&self, action: MixerAction, given: Given) -> AppResult<()> {
        let state = self.state;
        let target = Target::Mixer(action);
        let Given::Value(at) = given else { return Ok(()) };
        let mixer = state.preferences.read(|p| p.mixer);
        let live = |source: LiveSource| {
            let gain = live_gain(at);
            mixer::set_live_level(state, source, gain)?;
            self.memory().faders.give_silent_end(&target, at, live_knob(gain));
            state.moved(Section::Mixer);
            Ok(())
        };
        match action {
            MixerAction::Crossfader => {
                mixer::set_crossfader(state, self.auto_dj().as_deref(), at * 2.0 - 1.0)
            }
            MixerAction::CueMix => mixer::set_cue_mix(state, at),
            MixerAction::Balance => mixer::set_balance(state, balance_amount(at)),
            MixerAction::Booth => mixer::set_booth_gain(state, at),
            MixerAction::Headphones => mixer::set_headphone_gain(state, headphone_gain(at)),
            MixerAction::Main => mixer::set_main_gain(state, at),
            MixerAction::Mic => live(LiveSource::Mic),
            MixerAction::Aux => live(LiveSource::Aux),
            MixerAction::CrossfaderCurve => {
                let sharp = self.memory().faders.give_stepped(&target, at, 2) == 1;
                let curve = if sharp { CrossfaderCurve::Sharp } else { CrossfaderCurve::Smooth };
                if state.preferences.read(|p| p.mixer.crossfader_curve) == curve {
                    return Ok(());
                }
                mixer::set_crossfader_curve(state, curve)
            }
            // every deck in use
            MixerAction::SamplerGain => {
                let decks = state.decks_in_use();
                (0..decks).try_for_each(|deck| sampler::set_sampler_gain(state, deck, at))
            }
            // a key let go
            _ if !given.pressed() => Ok(()),
            MixerAction::CrossfaderCurveNext => {
                let sharp = mixer.crossfader_curve == CrossfaderCurve::Sharp;
                let curve = if sharp { CrossfaderCurve::Smooth } else { CrossfaderCurve::Sharp };
                mixer::set_crossfader_curve(state, curve)
            }
            MixerAction::CrossfaderCurveSmooth => mixer::set_crossfader_curve(state, CrossfaderCurve::Smooth),
            MixerAction::CrossfaderCurveSharp => mixer::set_crossfader_curve(state, CrossfaderCurve::Sharp),
            // switched by `perform`, or a light
            MixerAction::MicOn
            | MixerAction::AuxOn
            | MixerAction::MicCue
            | MixerAction::AuxCue
            | MixerAction::Switch(..)
            | MixerAction::MainClip => Err(AppError::NotPerformed(target.to_string())),
        }
    }

    /// An action of every deck, given `given`.
    fn general(&self, action: GeneralAction, given: Given) -> AppResult<()> {
        match action {
            _ if !given.pressed() => Ok(()),
            GeneralAction::TempoRange => self.next_tempo_range(None, 1),
            GeneralAction::TempoRangePrevious => self.next_tempo_range(None, -1),
            GeneralAction::Record => self.record(),
            GeneralAction::ZoomIn | GeneralAction::ZoomOut | GeneralAction::ZoomReset => {
                let steps = match action {
                    GeneralAction::ZoomIn => Some(1),
                    GeneralAction::ZoomOut => Some(-1),
                    _ => None,
                };
                general::zoom_waveforms(self.state, steps);
                Ok(())
            }
            GeneralAction::Library | GeneralAction::View => {
                let mut perform = lock(&self.state.perform);
                perform.view = match action {
                    GeneralAction::Library => perform.view.toggled(MainView::Library),
                    _ => perform.view.next(),
                };
                Ok(())
            }
            // switched by `perform`, or the interface's
            GeneralAction::Quantize(_)
            | GeneralAction::Help
            | GeneralAction::Palette
            | GeneralAction::Settings
            | GeneralAction::FullScreen
            | GeneralAction::Decks
            | GeneralAction::Assign
            | GeneralAction::Close => Err(AppError::NotPerformed(Target::General(action).to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::bench::Bench;
    use crate::actions::Source;
    use crate::error::AppError;
    use crate::state::lock;
    use prisme_actions::input::Input;
    use prisme_actions::perform::MainView;
    use prisme_control::{Owner, Target};
    use prisme_engine::CrossfaderCurve;
    use prisme_engine::{Chain, Command, LoopRegion};

    /// What pressing then letting go of `id` sends the engine.
    fn pressed(bench: &Bench, id: &str) -> Vec<Command> {
        bench.press(id, 1.0).unwrap();
        bench.press(id, 0.0).unwrap();
        bench.sent()
    }

    #[test]
    fn the_view_keys_lay_the_library_over_the_window_and_back() {
        let bench = Bench::new();
        let before = bench.state.revision();
        let view = || lock(&bench.state.perform).view;
        pressed(&bench, "general.library");
        assert_eq!(view(), MainView::Library);
        assert_eq!(bench.state.moved_since(before), [crate::state::Section::Perform]);
        pressed(&bench, "general.library");
        assert_eq!(view(), MainView::Whole, "pressed again: the whole window back");
        for shown in [MainView::Library, MainView::Whole] {
            pressed(&bench, "general.view");
            assert_eq!(view(), shown, "the other view each time");
        }
    }

    #[test]
    fn a_key_sends_its_deck_its_command_once_when_pressed() {
        let bench = Bench::new();
        assert!(matches!(pressed(&bench, "deck2.brake")[..], [Command::Brake { deck: 1 }]));
        assert!(matches!(pressed(&bench, "deck1.loop.in")[..], [Command::LoopIn { deck: 0 }]));
        assert!(matches!(pressed(&bench, "deck1.loop.out")[..], [Command::LoopOut { deck: 0 }]));
        assert!(matches!(pressed(&bench, "deck2.reloop")[..], [Command::Reloop { deck: 1 }]));
        let halved = pressed(&bench, "deck1.loop.halve");
        assert!(matches!(halved[..], [Command::ScaleLoop { deck: 0, factor }] if factor == 0.5));
        let doubled = pressed(&bench, "deck1.loop.double");
        assert!(matches!(doubled[..], [Command::ScaleLoop { deck: 0, factor }] if factor == 2.0));
        let looped = pressed(&bench, "deck2.loop.0.5");
        assert!(matches!(looped[..], [Command::BeatLoop { deck: 1, beats }] if beats == 0.5));
        let jumped = pressed(&bench, "deck1.jump.-8");
        assert!(matches!(jumped[..], [Command::BeatJump { deck: 0, beats }] if beats == -8.0));
        let cleared = pressed(&bench, "deck1.loop.clear");
        assert!(matches!(cleared[..], [Command::SetLoop { deck: 0, region: None, active: false }]));
        let soft = 20.0 / 127.0;
        bench.press("deck1.sample3", soft).unwrap();
        bench.press("deck1.sample3.stop", 1.0).unwrap();
        assert!(matches!(
            bench.sent()[..],
            [
                Command::TriggerSample { deck: 0, slot: 2, gain: 1.0 },
                Command::StopSample { deck: 0, slot: 2 }
            ]
        ));
    }

    #[test]
    fn a_held_key_acts_while_held() {
        let bench = Bench::new();
        assert!(matches!(
            pressed(&bench, "deck2.spinback")[..],
            [Command::SpinBack { deck: 1, held: true }, Command::SpinBack { deck: 1, held: false }]
        ));
        assert!(matches!(
            pressed(&bench, "deck1.censor")[..],
            [Command::Censor { active: true, .. }, Command::Censor { active: false, .. }]
        ));
        assert!(matches!(
            pressed(&bench, "deck1.reverse.held")[..],
            [Command::HoldReverse { held: true, .. }, Command::HoldReverse { held: false, .. }]
        ));
        assert!(matches!(
            pressed(&bench, "deck1.slip.held")[..],
            [Command::SetSlip { enabled: true, .. }, Command::SetSlip { enabled: false, .. }]
        ));
        assert!(matches!(
            pressed(&bench, "deck2.sample16.held")[..],
            [Command::TriggerSample { deck: 1, slot: 15, .. }, Command::StopSample { deck: 1, slot: 15 }]
        ));
        let bends: Vec<f64> =
            ["deck1.bend.up", "deck1.bend.down", "deck1.bend.up.small", "deck1.bend.down.small"]
                .into_iter()
                .flat_map(|id| pressed(&bench, id))
                .filter_map(|c| match c {
                    Command::SetPitchBend { deck: 0, amount } => Some(amount),
                    _ => None,
                })
                .collect();
        assert_eq!(bends, [0.03, 0.0, -0.03, 0.0, 0.01, 0.0, -0.01, 0.0]);
    }

    #[test]
    fn a_kill_toggled_and_a_curve_chosen_by_name_follow_the_settings() {
        let bench = Bench::new();
        let killed = || lock(&bench.state.decks)[1].strip.kills[2];
        bench.press("deck2.eq.high.kill.toggle", 1.0).unwrap();
        bench.press("deck2.eq.high.kill.toggle", 0.0).unwrap();
        assert!(killed(), "on the press, kept on the release");
        bench.press("deck2.eq.high.kill.toggle", 1.0).unwrap();
        assert!(!killed());
        let curve = || bench.state.preferences.read(|p| p.mixer.crossfader_curve);
        bench.press("mixer.crossfaderCurve.sharp", 1.0).unwrap();
        assert_eq!(curve(), CrossfaderCurve::Sharp);
        bench.press("mixer.crossfaderCurve.smooth", 1.0).unwrap();
        assert_eq!(curve(), CrossfaderCurve::Smooth);
    }

    #[test]
    fn a_held_key_keeps_what_it_holds_in_the_decks_settings() {
        let bench = Bench::new();
        bench.press("deck2.eq.low.kill", 1.0).unwrap();
        bench.press("deck1.fx2.held", 1.0).unwrap();
        assert!(lock(&bench.state.decks)[1].strip.kills[0]);
        assert!(lock(&bench.state.decks)[0].fx.slots[1].enabled);
        bench.press("deck2.eq.low.kill", 0.0).unwrap();
        bench.press("deck1.fx2.held", 0.0).unwrap();
        assert!(!lock(&bench.state.decks)[1].strip.kills[0]);
        assert!(!lock(&bench.state.decks)[0].fx.slots[1].enabled);
        assert!(matches!(
            bench.sent()[..],
            [
                Command::SetEqKill { deck: 1, kill: true, .. },
                Command::SetFxEnabled { chain: Chain::Deck(0), slot: 1, enabled: true },
                Command::SetEqKill { deck: 1, kill: false, .. },
                Command::SetFxEnabled { chain: Chain::Deck(0), slot: 1, enabled: false },
            ]
        ));
    }

    #[test]
    fn a_pad_plays_its_sample_as_hard_as_it_is_hit() {
        let bench = Bench::new();
        bench.press("deck2.sample3.velocity", 0.25).unwrap();
        bench.press("deck2.sample3.velocity", 0.0).unwrap();
        assert!(matches!(bench.sent()[..], [Command::TriggerSample { deck: 1, slot: 2, gain: 0.25 }]));
    }

    #[test]
    fn a_deck_not_in_use_does_nothing() {
        let bench = Bench::new();
        bench.press("deck3.brake", 1.0).unwrap();
        assert!(bench.sent().is_empty());
    }

    #[test]
    fn a_loop_stored_without_playing_it_reaches_the_engine_inactive() {
        let bench = Bench::new();
        crate::actions::transport::set_loop(&bench.state, 0, Some(1.0), Some(3.0), false).unwrap();
        let stored = bench.sent();
        assert!(matches!(
            stored[..],
            [Command::SetLoop { region: Some(LoopRegion { start_s: 1.0, end_s: 3.0 }), active: false, .. }]
        ));
    }

    #[test]
    fn the_interface_hears_whole_steps_by_controller_a_keys_value_and_no_encoder_on_a_key() {
        let bench = Bench::new();
        let heard =
            |device, id: &str, input| bench.actions.interface_value(device, &id.parse().unwrap(), input);
        let half = Input::Steps { steps: 0.5, step: None };
        assert_eq!(heard("DDJ", "library.browse", half), None);
        assert_eq!(heard("Xone", "library.browse", half), None, "its own steps");
        assert_eq!(heard("DDJ", "library.browse", half), Some(1.0));
        assert_eq!(heard("DDJ", "library.lists", Input::Steps { steps: -2.0, step: None }), Some(-2.0));
        assert_eq!(heard("DDJ", "library.load1", Input::Value(0.3)), Some(0.3));
        assert_eq!(heard("DDJ", "library.load1", Input::Steps { steps: 1.0, step: None }), None);
    }

    #[test]
    fn every_action_rust_owns_is_performed_here() {
        let listed = Target::all().iter().map(Target::to_string).collect::<Vec<_>>();
        let measured = ["deck1.jump.-8", "deck2.loop.0.5", "deck4.key.+2", "deck1.sample3.velocity"];
        let bench = Bench::new();
        for id in listed.iter().map(String::as_str).chain(measured) {
            let target: Target = id.parse().unwrap();
            if target.owner() != Owner::Rust {
                continue;
            }
            for value in [1.0, 0.0] {
                let outcome = bench.perform(id, Input::Value(value), Source::Interface { confirmed: false });
                assert!(!matches!(outcome, Err(AppError::NotPerformed(_))), "{id}");
            }
        }
    }
}

#[cfg(test)]
mod faders {
    use crate::actions::bench::Bench;
    use crate::actions::mixer::set_eq_cut;
    use crate::actions::Source;
    use crate::state::lock;
    use prisme_actions::input::Input;
    use prisme_actions::scales::EqCut;
    use prisme_engine::{ChannelSet, CrossfaderCurve, OutputRouting};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    /// `id` set to `value` on the screen.
    fn set(bench: &Bench, id: &str, value: f32) {
        bench.perform(id, Input::Value(value), Source::Interface { confirmed: false }).unwrap();
    }

    /// A 7-bit knob from full left to `to`.
    fn knob(to: f32) -> Vec<f32> {
        (0..=(to * 127.0).round() as u32).map(|i| i as f32 / 127.0).collect()
    }

    fn turn(bench: &Bench, id: &str, values: &[f32]) {
        for &value in values {
            bench.press(id, value).unwrap();
        }
    }

    #[test]
    fn a_controllers_fader_reaches_its_setting_through_its_own_pickup() {
        let bench = Bench::new();
        bench.load(0, 10.0, None);
        bench.press("deck1.play", 1.0).unwrap();
        bench.run(0.05);
        let volume = || lock(&bench.state.decks)[0].volume;
        set(&bench, "deck1.volume", 0.5);
        bench.press("deck1.volume", 0.49).unwrap();
        assert_eq!(volume(), 0.49);
        bench.moved("Xone", "deck1.volume", Input::Value(0.1)).unwrap();
        assert_eq!(volume(), 0.49, "the other controller's fader is elsewhere");
        bench.press("deck1.volume", 0.6).unwrap();
        bench.moved("Xone", "deck1.volume", Input::Value(0.7)).unwrap();
        assert_eq!(volume(), 0.7, "crossed it");
        set(&bench, "deck1.volume", 0.2);
        bench.press("deck1.volume", 0.9).unwrap();
        assert_eq!(volume(), 0.2, "moved on the screen: picked up again");
    }

    #[test]
    fn a_controllers_fader_gives_where_it_stands_unless_its_jump_would_be_heard() {
        let bench = Bench::new();
        let settings = || {
            let trims = lock(&bench.state.decks).map(|d| d.strip.trim);
            (trims[0], trims[1], *lock(&bench.state.crossfader))
        };
        let (_, untouched, middle) = settings();
        bench.press("deck1.trim", 0.0).unwrap();
        let (trim, ..) = settings();
        assert!(trim < untouched, "at its lowest, as the knob");
        bench.load(1, 10.0, None);
        bench.press("deck2.play", 1.0).unwrap();
        bench.run(0.05);
        bench.press("deck2.trim", 0.0).unwrap();
        bench.press("mixer.crossfader", 1.0).unwrap();
        assert_eq!(settings(), (trim, untouched, middle), "deck B plays");
        bench.moved("Xone", "deck1.trim", Input::Value(1.0)).unwrap();
        assert!(settings().0 > untouched, "deck A does not");
    }

    #[test]
    fn an_encoder_moves_a_fader_from_where_it_stands_by_its_step_without_picking_it_up() {
        let bench = Bench::new();
        set(&bench, "deck1.volume", 0.5);
        bench.moved("DDJ", "deck1.volume", Input::Steps { steps: 2.0, step: None }).unwrap();
        assert!(close(lock(&bench.state.decks)[0].volume, 0.5 + 2.0 / 64.0));
        bench.moved("DDJ", "deck1.volume", Input::Steps { steps: -4.0, step: Some(0.25) }).unwrap();
        assert_eq!(lock(&bench.state.decks)[0].volume, 0.0, "within its travel");
    }

    #[test]
    fn the_knobs_are_the_external_mixers_until_prismes_mixer_is_driven_or_mixes() {
        let bench = Bench::new();
        bench.route(OutputRouting::external([Some(0), Some(1), None, None], ChannelSet::pair(2)));
        set(&bench, "deck1.trim", 0.9);
        assert_eq!(lock(&bench.state.decks)[0].strip.trim, 1.0, "the external mixer's");
        let mut driven = OutputRouting::external([Some(0), Some(1), None, None], ChannelSet::pair(2));
        driven.decks.iter_mut().for_each(|deck| deck.channel = true);
        bench.route(driven);
        set(&bench, "deck1.trim", 0.2);
        set(&bench, "deck1.volume", 0.2);
        let (trim, volume) = {
            let deck = &lock(&bench.state.decks)[0];
            (deck.strip.trim, deck.volume)
        };
        assert!(trim < 1.0 && volume == 1.0, "Prisme's, but for the fader: {trim} {volume}");
        bench.route(OutputRouting::software(ChannelSet::pair(0), ChannelSet::pair(2), ChannelSet::NONE));
        set(&bench, "deck1.trim", 0.9);
        assert!(lock(&bench.state.decks)[0].strip.trim > 1.0, "the software mixer's, in its place");
    }

    #[test]
    fn an_eq_band_given_its_silent_end_stands_where_it_was_left() {
        let bench = Bench::new();
        set(&bench, "deck1.eq.low", 0.01);
        assert_eq!(lock(&bench.state.decks)[0].strip.eq[0], 0.0, "silent");
        assert_eq!(bench.position("deck1.eq.low"), Some(0.01));
        bench.press("deck1.eq.low", 0.03).unwrap();
        assert!(lock(&bench.state.decks)[0].strip.eq[0] > 0.0, "a controller's knob there picks it up");
        assert_eq!(bench.position("deck2.eq.low"), Some(0.5), "the other deck's");
    }

    #[test]
    fn the_silent_end_memories_of_the_eq_and_the_mic_reach_their_settings() {
        let bench = Bench::new();
        set(&bench, "deck1.eq.low", 0.0);
        set(&bench, "mixer.mic", 0.0);
        turn(&bench, "deck1.eq.low", &knob(0.5));
        turn(&bench, "mixer.mic", &knob(0.75));
        assert!((lock(&bench.state.decks)[0].strip.eq[0] - 1.0).abs() < 0.1);
        assert!((bench.state.preferences.read(|p| p.mixer.mic.level) - 1.0).abs() < 0.1);
        // silent, an encoder brings it back
        set(&bench, "deck2.eq.mid", 0.0);
        for _ in 0..4 {
            bench.moved("DDJ", "deck2.eq.mid", Input::Steps { steps: 1.0, step: None }).unwrap();
        }
        assert!(lock(&bench.state.decks)[1].strip.eq[1] > 0.0);
    }

    #[test]
    fn the_eq_knobs_stay_where_they_stand_as_what_they_do_full_left_changes() {
        let bench = Bench::new();
        let low = || lock(&bench.state.decks)[0].strip.eq[0];
        set(&bench, "deck1.eq.low", 0.0);
        assert_eq!(low(), 0.0, "gone");
        set_eq_cut(&bench.state, EqCut::Part).unwrap();
        assert!((low() - 0.0501).abs() < 1e-4, "26 dB down: {}", low());
        assert_eq!(bench.position("deck1.eq.low"), Some(0.0));
        assert_eq!(bench.position("deck1.eq.mid"), Some(0.5), "flat, as it was");
        set_eq_cut(&bench.state, EqCut::Whole).unwrap();
        assert_eq!(low(), 0.0);
    }

    #[test]
    fn the_crossfader_curve_knob_reaches_the_mixer_both_ways() {
        let bench = Bench::new();
        let curve = || bench.state.preferences.read(|p| p.mixer.crossfader_curve);
        turn(&bench, "mixer.crossfaderCurve", &knob(1.0));
        assert_eq!(curve(), CrossfaderCurve::Sharp);
        let back: Vec<f32> = knob(1.0).into_iter().rev().collect();
        turn(&bench, "mixer.crossfaderCurve", &back);
        assert_eq!(curve(), CrossfaderCurve::Smooth);
    }

    #[test]
    fn what_the_actions_keep_for_themselves_is_not_sent_to_the_interface() {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        let revision = bench.state.revision();
        turn(&bench, "mixer.crossfaderCurve", &knob(0.3));
        bench.press("deck1.tap", 1.0).unwrap();
        bench.press("deck1.tap", 0.0).unwrap();
        assert_eq!(bench.state.moved_since(revision), []);
    }

    #[test]
    fn the_period_and_the_effect_move_along_a_knob_keeping_a_controller_within_a_step() {
        let bench = Bench::new();
        let slot = || lock(&bench.state.decks)[0].fx.slots[2];
        assert!(close(bench.position("deck1.fx3.period").unwrap(), 3.5 / 7.0));
        set(&bench, "deck1.fx3.period", 1.0);
        assert_eq!(slot().beats, 8.0);
        set(&bench, "deck1.fx3.period", 0.2);
        assert_eq!(slot().beats, 0.25);
        assert_eq!(bench.position("deck1.fx3.period"), Some(0.2));
        crate::actions::fx::set_fx_beats(&bench.state, prisme_engine::Chain::Deck(0), 2, 2.0).unwrap();
        assert!(close(bench.position("deck1.fx3.period").unwrap(), 4.5 / 7.0), "changed elsewhere");

        set(&bench, "deck1.fx3.kind", 0.99);
        assert_eq!(slot().kind, prisme_control::Effect::Bitcrusher);
        set(&bench, "deck1.fx3.kind", 0.4);
        assert_eq!(slot().kind, prisme_control::Effect::Flanger);
        assert_eq!(bench.position("deck1.fx3.kind"), Some(0.4));
    }

    #[test]
    fn the_faders_set_their_settings_on_their_scales() {
        let bench = Bench::new();
        set(&bench, "mixer.headphones", 1.0);
        assert_eq!(bench.state.preferences.read(|p| p.mixer.headphone_gain), 1.5);
        assert_eq!(bench.position("mixer.headphones"), Some(1.0));
        set(&bench, "mixer.crossfader", 0.25);
        assert_eq!(*lock(&bench.state.crossfader), -0.5);
        set(&bench, "deck2.filter", 0.0);
        assert_eq!(lock(&bench.state.decks)[1].strip.filter, -1.0);
        set(&bench, "deck1.fx.super", 0.7);
        assert!(lock(&bench.state.decks)[0].fx.slots.iter().all(|s| s.amount == 0.7));
        set(&bench, "sampler.gain", 0.3);
        let gains = lock(&bench.state.decks).map(|d| d.sampler_gain);
        assert_eq!(gains, [0.3, 0.3, 1.0, 1.0], "the decks in use");
        set(&bench, "deck1.fx2.mix", 0.6);
        assert_eq!(lock(&bench.state.decks)[0].fx.slots[1].mix, 0.6);
    }

    #[test]
    fn the_key_and_the_stems_of_no_track_and_the_place_in_none_do_nothing() {
        let bench = Bench::new();
        set(&bench, "deck1.key", 1.0);
        set(&bench, "deck1.vocals.level", 0.2);
        set(&bench, "deck1.position", 0.5);
        assert!(bench.sent().is_empty());
    }
}

#[cfg(test)]
mod switches {
    use crate::actions::bench::Bench;
    use crate::state::{lock, LoadedTrack};
    use prisme_actions::input::Input;
    use prisme_engine::Command;
    use prisme_engine::{CrossfaderCurve, VinylMode};

    /// `id` pressed then let go.
    fn press(bench: &Bench, id: &str) {
        bench.press(id, 1.0).unwrap();
        bench.press(id, 0.0).unwrap();
    }

    fn turn(bench: &Bench, id: &str, steps: f32) {
        bench.moved("DDJ", id, Input::Steps { steps, step: None }).unwrap();
    }

    #[test]
    fn a_switch_turned_on_or_off_stays_so_and_one_turned_over_flips() {
        let bench = Bench::new();
        let key_lock = |bench: &Bench| lock(&bench.state.decks)[0].key_lock;
        press(&bench, "deck1.keylock.on");
        press(&bench, "deck1.keylock.on");
        assert!(key_lock(&bench));
        press(&bench, "deck1.keylock");
        assert!(!key_lock(&bench));
        press(&bench, "deck1.keylock.off");
        assert!(!key_lock(&bench));

        press(&bench, "mixer.talkover.on");
        press(&bench, "mixer.talkover.on");
        assert!(bench.state.preferences.read(|p| p.mixer.talkover));
        press(&bench, "general.quantize.off");
        press(&bench, "general.quantize.off");
        assert!(!bench.state.preferences.read(|p| p.dj.quantize));
        press(&bench, "deck2.fx2.on");
        press(&bench, "deck2.fx2.on");
        assert!(lock(&bench.state.decks)[1].fx.slots[1].enabled);
        press(&bench, "deck2.fx2");
        assert!(!lock(&bench.state.decks)[1].fx.slots[1].enabled);
        bench.sent();

        // the engine's own: on twice is on
        press(&bench, "deck1.slip.on");
        press(&bench, "deck1.slip.on");
        assert!(matches!(
            bench.sent()[..],
            [Command::SetSlip { deck: 0, enabled: true }, Command::SetSlip { deck: 0, enabled: true }]
        ));
    }

    #[test]
    fn the_vinyl_key_turns_the_vinyl_control_from_what_the_deck_shows() {
        let bench = Bench::new();
        bench.state.update_preferences(|p| p.dj.deck_count = crate::preferences::DeckCount::Four);
        bench.layer_four_decks();
        // decks A and C on one turntable, both kept on: C shows off, A has the record
        for deck in [0, 2] {
            lock(&bench.state.decks)[deck].vinyl_enabled = true;
        }
        press(&bench, "deck3.vinyl");
        let vinyl = lock(&bench.state.decks).map(|d| d.vinyl_enabled);
        assert_eq!([vinyl[0], vinyl[2]], [false, true], "put on, taking the turntable");
    }

    #[test]
    fn the_size_is_halved_and_doubled_within_a_sixteenth_and_64_beats() {
        let bench = Bench::new();
        let size = || lock(&bench.state.decks)[0].size_beats;
        turn(&bench, "deck1.size", 3.0);
        assert_eq!(size(), 32.0);
        for _ in 0..4 {
            press(&bench, "deck1.size.double");
        }
        assert_eq!(size(), 64.0);
        turn(&bench, "deck1.size", -20.0);
        assert_eq!(size(), 1.0 / 16.0);
        press(&bench, "deck1.size.halve");
        assert_eq!(size(), 1.0 / 16.0);
        assert_eq!(bench.state.preferences.read(|p| p.decks[0].size_beats), 1.0 / 16.0, "kept");
    }

    #[test]
    fn a_jump_and_a_sized_loop_go_by_the_size_the_loop_key_by_four_beats() {
        let bench = Bench::new();
        press(&bench, "deck2.size.double");
        press(&bench, "deck2.jump.back");
        press(&bench, "deck2.loop.size");
        press(&bench, "deck2.loop");
        assert!(matches!(
            bench.sent()[..],
            [
                Command::BeatJump { deck: 1, beats: -8.0 },
                Command::BeatLoop { deck: 1, beats: 8.0 },
                Command::BeatLoop { deck: 1, beats: 4.0 },
            ]
        ));
    }

    #[test]
    fn a_loop_key_leaves_its_own_loop_and_moves_to_its_length_from_another() {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        press(&bench, "deck1.loop.4");
        bench.run(0.01);
        assert!(bench.status(0).looping.active);
        press(&bench, "deck1.loop.2");
        let sent = bench.sent();
        assert!(matches!(sent[..], [Command::BeatLoop { deck: 0, beats }] if beats == 2.0));
        bench.load(0, 60.0, Some(120.0));
        press(&bench, "deck1.loop.2");
        bench.run(0.01);
        press(&bench, "deck1.loop.2");
        assert!(matches!(bench.sent()[..], [Command::ExitLoop { deck: 0 }]));
    }

    fn light(bench: &Bench, id: &str) -> bool {
        let light = prisme_actions::light::light(&id.parse().unwrap(), &bench.view()).unwrap();
        light.state != prisme_actions::light::State::Off
    }

    #[test]
    fn the_sized_loop_key_leaves_a_loop_of_the_size_as_its_light_shows_and_no_other() {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        press(&bench, "deck1.loop.2");
        bench.run(0.01);
        press(&bench, "deck1.size.double");
        // a loop of two beats playing, the size eight
        assert_eq!(bench.view().decks[0].size_beats, 8.0);
        assert!(!light(&bench, "deck1.loop.size"));
        press(&bench, "deck1.loop.size");
        bench.run(0.01);
        assert_eq!(bench.status(0).looping.beats, Some(8.0), "a loop of the size");
        assert!(light(&bench, "deck1.loop.size"));
        press(&bench, "deck1.loop.size");
        assert!(matches!(bench.sent()[..], [Command::ExitLoop { deck: 0 }]));
    }

    #[test]
    fn the_tempo_moves_by_a_tenth_of_a_percent_a_step_and_back_to_the_track() {
        let bench = Bench::new();
        let pitch = || lock(&bench.state.decks)[0].pitch;
        press(&bench, "deck1.tempo.up");
        press(&bench, "deck1.tempo.up");
        assert!((pitch() - 1.002).abs() < 1e-9);
        turn(&bench, "deck1.tempo", -5.0);
        assert!((pitch() - 0.997).abs() < 1e-9);
        turn(&bench, "deck1.tempo", 3.0);
        assert_eq!(pitch(), 1.0, "on the step");
        turn(&bench, "deck1.tempo", 200.0);
        assert!((pitch() - 1.2).abs() < 1e-9, "past the fader's range: {}", pitch());
        press(&bench, "deck1.tempo.reset");
        assert_eq!(pitch(), 1.0);
        press(&bench, "deck1.tempo.up.coarse");
        press(&bench, "deck1.tempo.up");
        assert!((pitch() - 1.006).abs() < 1e-9, "{}", pitch());
        press(&bench, "deck1.tempo.down.coarse");
        press(&bench, "deck1.tempo.down.coarse");
        assert!((pitch() - 0.996).abs() < 1e-9, "{}", pitch());
    }

    #[test]
    fn the_vinyl_mode_keys_choose_who_drives_the_deck_their_lights_showing_it() {
        let bench = Bench::new();
        let mode = || {
            let d = lock(&bench.state.decks)[1];
            (d.vinyl_enabled, d.vinyl_mode)
        };
        let lights = || {
            ["deck2.vinyl.absolute", "deck2.vinyl.relative", "deck2.vinyl.next"].map(|id| light(&bench, id))
        };
        press(&bench, "deck2.vinyl.next");
        assert_eq!(mode(), (true, VinylMode::Absolute));
        assert_eq!(lights(), [true, false, true]);
        press(&bench, "deck2.vinyl.next");
        assert_eq!(mode(), (true, VinylMode::Relative));
        assert_eq!(lights(), [false, true, true]);
        press(&bench, "deck2.vinyl.next");
        assert_eq!(mode(), (false, VinylMode::Relative), "internal");
        assert_eq!(lights(), [false, false, false]);
        press(&bench, "deck2.vinyl.relative");
        assert_eq!(mode(), (true, VinylMode::Relative));
        press(&bench, "deck2.vinyl.absolute");
        assert_eq!(mode(), (true, VinylMode::Absolute));
        assert!(bench.state.preferences.read(|p| p.decks[1].vinyl_enabled), "kept");
    }

    #[test]
    fn the_waveforms_zoom_in_and_out_within_their_steps_and_back() {
        let bench = Bench::new();
        let zoom = || bench.state.preferences.read(|p| p.ui.waveform_zoom);
        for _ in 0..5 {
            press(&bench, "general.zoom.in");
        }
        assert_eq!(zoom(), 3);
        press(&bench, "general.zoom.reset");
        assert_eq!(zoom(), 0);
        for _ in 0..5 {
            press(&bench, "general.zoom.out");
        }
        assert_eq!(zoom(), -3);
    }

    #[test]
    fn a_tempo_past_the_faders_range_moves_by_a_step_from_where_it_is() {
        let bench = Bench::new();
        let pitch = || lock(&bench.state.decks)[0].pitch;
        // kept from a sync to a deck 16 % faster, on a fader of ±8 %
        crate::actions::deck::set_pitch(&bench.state, 0, 1.16).unwrap();
        press(&bench, "deck1.tempo.up");
        assert!((pitch() - 1.161).abs() < 1e-9, "{}", pitch());
        press(&bench, "deck1.tempo.down");
        press(&bench, "deck1.tempo.down");
        assert!((pitch() - 1.159).abs() < 1e-9, "{}", pitch());
    }

    #[test]
    fn the_interface_s_tempo_keys_stop_at_the_faders_ends() {
        let bench = Bench::new();
        let pitch = || lock(&bench.state.decks)[0].pitch;
        let range = bench.state.tempo_range(0);
        let screen = |id: &str| {
            bench.perform(id, Input::Value(1.0), super::Source::Interface { confirmed: false }).unwrap();
        };
        crate::actions::deck::set_pitch(&bench.state, 0, 1.0 + range).unwrap();
        screen("deck1.tempo.up");
        assert!((pitch() - (1.0 + range)).abs() < 1e-9, "{}", pitch());
        crate::actions::deck::set_pitch(&bench.state, 0, 1.0 - range - 0.05).unwrap();
        screen("deck1.tempo.down");
        assert!((pitch() - (1.0 - range)).abs() < 1e-9, "brought within: {}", pitch());
    }

    #[test]
    fn a_tempo_range_goes_round_on_a_deck_or_on_them_all() {
        let bench = Bench::new();
        press(&bench, "deck2.tempoRange");
        assert_eq!(bench.state.tempo_range(1), 0.16);
        press(&bench, "deck2.tempoRange.previous");
        press(&bench, "deck2.tempoRange.previous");
        assert_eq!(bench.state.tempo_range(1), 0.5);
        press(&bench, "general.tempoRange.previous");
        assert_eq!(bench.state.preferences.read(|p| p.dj.pitch_range), 0.5);
        assert_eq!(bench.state.tempo_range(1), 0.5, "every deck follows the general one again");
    }

    #[test]
    fn the_key_moves_by_a_semitone_within_twelve_either_way() {
        let bench = Bench::new();
        press(&bench, "deck1.key.up");
        assert!(bench.sent().is_empty(), "no track");
        lock(&bench.state.tracks)[0] = Some(LoadedTrack::silent("drop.flac", 1.0, None));
        let key = |bench: &Bench| bench.state.with_track(0, |t| t.key_shift).unwrap();
        press(&bench, "deck1.key.up");
        press(&bench, "deck1.key.up");
        assert_eq!(key(&bench), 2);
        press(&bench, "deck1.key.down");
        assert_eq!(key(&bench), 1);
        press(&bench, "deck1.key.+11");
        press(&bench, "deck1.key.up");
        assert_eq!(key(&bench), 12);
        press(&bench, "deck1.key.reset");
        assert_eq!(key(&bench), 0);
    }

    #[test]
    fn the_headphones_on_one_deck_alone_and_the_mixer_keys() {
        let bench = Bench::new();
        press(&bench, "deck2.headphones.on");
        press(&bench, "deck1.headphones.solo");
        assert_eq!(lock(&bench.state.decks).map(|d| d.cue)[..2], [true, false]);
        press(&bench, "mixer.mic.on");
        assert!(lock(&bench.state.live)[0].on);
        press(&bench, "mixer.mic.on");
        assert!(!lock(&bench.state.live)[0].on, "a toggle");
        press(&bench, "mixer.crossfaderCurve.next");
        assert_eq!(bench.state.preferences.read(|p| p.mixer.crossfader_curve), CrossfaderCurve::Sharp);
        press(&bench, "deck1.crossfader.right");
        assert_eq!(lock(&bench.state.decks)[0].side, Some(prisme_control::Side::Right));
    }

    fn on_a_relative_record(bench: &Bench, deck: usize) {
        let mut decks = lock(&bench.state.decks);
        (decks[deck].vinyl_enabled, decks[deck].vinyl_mode) = (true, VinylMode::Relative);
    }

    #[test]
    fn sync_locks_a_deck_or_matches_a_record_once() {
        let bench = Bench::new();
        press(&bench, "deck1.sync.on");
        on_a_relative_record(&bench, 1);
        press(&bench, "deck2.sync");
        press(&bench, "deck1.sync.once");
        assert!(matches!(
            bench.sent()[..],
            [
                Command::SetSyncLocked { deck: 0, locked: true },
                Command::SyncOnce { deck: 1 },
                Command::SyncOnce { deck: 0 },
            ]
        ));
    }

    #[test]
    fn a_deck_matched_once_takes_the_tempo_of_the_other_on_its_fader_but_on_a_record() {
        let bench = Bench::new();
        bench.load(0, 10.0, Some(125.0));
        bench.load(1, 10.0, Some(128.0));
        bench.sent();
        press(&bench, "deck1.sync.once");
        assert!((lock(&bench.state.decks)[0].pitch - 1.024).abs() < 1e-9);
        assert!(matches!(
            bench.sent()[..],
            [Command::SetPitch { deck: 0, .. }, Command::SyncOnce { deck: 0 }]
        ));
        on_a_relative_record(&bench, 1);
        press(&bench, "deck2.sync.once");
        assert_eq!(lock(&bench.state.decks)[1].pitch, 1.0, "the record keeps its tempo");
        assert!(matches!(bench.sent()[..], [Command::SyncOnce { deck: 1 }]));
    }

    #[test]
    fn an_effects_period_is_halved_or_doubled_within_an_eighth_and_eight_beats() {
        let bench = Bench::new();
        let beats = || lock(&bench.state.decks)[0].fx.slots[2].beats;
        turn(&bench, "deck1.fx3.beats", 2.0);
        assert_eq!(beats(), 4.0);
        turn(&bench, "deck1.fx3.beats", 5.0);
        assert_eq!(beats(), 8.0);
        turn(&bench, "deck1.fx3.beats", -9.0);
        assert_eq!(beats(), 0.125);
    }
}

#[cfg(test)]
mod under_a_record {
    //! A record holding its deck in place (ABS) refuses what would move its track, or start or
    //! stop it; one in REL, or a deck playing by itself, does all of it.

    use crate::actions::bench::Bench;
    use crate::actions::deck::set_mode;
    use crate::actions::{Answer, Gesture, Moved, Source, FAILED_EVENT};
    use crate::error::AppError;
    use crate::state::lock;
    use prisme_actions::input::Input;
    use prisme_actions::screen::Drive;
    use prisme_control::Target;
    use prisme_engine::Command;
    use prisme_library::{Cue, CueSlot};
    use std::sync::Arc;

    /// Pressed, held or turned: each family of what moves the track.
    const MOVING: [&str; 40] = [
        "deck1.play",
        "deck1.cue",
        "deck1.cue.play",
        "deck1.cue.stop",
        "deck1.cue.goto",
        "deck1.start",
        "deck1.start.play",
        "deck1.start.keep",
        "deck1.end",
        "deck1.hotcue1",
        "deck1.loop",
        "deck1.loop.4",
        "deck1.loop.size",
        "deck1.loop.in",
        "deck1.loop.out",
        "deck1.loop.halve",
        "deck1.loop.double",
        "deck1.reloop",
        "deck1.reloop.stop",
        "deck1.loop.in.goto",
        "deck1.loop.out.goto",
        "deck1.loop.move.forward",
        "deck1.loop.clear",
        "deck1.roll3",
        "deck1.roll.0.5",
        "deck1.slice2",
        "deck1.jump.back",
        "deck1.jump.forward",
        "deck1.jump.-8",
        "deck1.search.back",
        "deck1.search.forward",
        "deck1.censor",
        "deck1.reverse.held",
        "deck1.reverse",
        "deck1.slip.held",
        "deck1.slip.on",
        "deck1.brake",
        "deck1.spinback",
        "deck1.sync.on",
        "deck1.sync.once",
    ];

    /// Deck A with a minute of track at 120 BPM, at 10 s, its hot cue 1 at 30 s and its cue
    /// point at 20 s, driven by `drive`.
    fn deck_a(drive: Drive) -> Bench {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        bench.load(1, 60.0, Some(120.0));
        bench.at(0, 10.0);
        let mut tracks = lock(&bench.state.tracks);
        let track = tracks[0].as_mut().unwrap();
        track.put_cue(Cue::point(CueSlot::Hot(0), 30.0));
        track.put_cue(Cue::point(CueSlot::Main, 20.0));
        drop(tracks);
        set_mode(&bench.state, 0, drive).unwrap();
        bench.run(0.01);
        bench.sent();
        bench
    }

    fn held(outcome: Result<(), AppError>) -> bool {
        matches!(outcome, Err(AppError::RecordHolds { deck: 0 }))
    }

    #[test]
    fn in_abs_every_key_moving_the_track_is_refused_and_its_release_lets_go() {
        let bench = deck_a(Drive::Absolute);
        for id in MOVING {
            assert!(held(bench.press(id, 1.0)), "{id}");
            assert!(bench.sent().is_empty(), "{id} sent nothing");
            bench.press(id, 0.0).unwrap();
            bench.sent();
        }
        let turned = Input::Steps { steps: 2.0, step: None };
        for id in ["deck1.loop.move", "deck1.jog.search"] {
            assert!(held(bench.moved("DDJ", id, turned)), "{id}");
        }
        let screen = Source::Interface { confirmed: false };
        assert!(held(bench.perform("deck1.position", Input::Value(0.5), screen)));
        bench.run(0.01);
        let status = bench.status(0);
        assert!((status.position_s - 10.0).abs() < 0.01 && !status.playing, "{status:?}");
    }

    #[test]
    fn in_abs_a_hot_cue_is_marked_the_mixer_the_effects_and_the_cues_kept_go_on() {
        let bench = deck_a(Drive::Absolute);
        for id in [
            "deck1.hotcue2",
            "deck1.hotcue1.delete",
            "deck1.cue.set",
            "deck1.cut2",
            "deck1.fx",
            "deck1.keylock",
            "deck1.sync.leader",
            "deck1.headphones",
            "deck1.eq.low.kill",
            "deck1.jog.touch",
        ] {
            bench.press(id, 1.0).unwrap_or_else(|e| panic!("{id}: {e}"));
            bench.press(id, 0.0).unwrap();
        }
        bench.press("deck1.volume", 0.5).unwrap();
        let cue = |slot| bench.state.with_track(0, |t| t.cue(slot).map(|c| c.position_s)).unwrap();
        assert_eq!(cue(CueSlot::Hot(1)), Some(10.0), "marked where the record is");
        assert_eq!(cue(CueSlot::Hot(0)), None, "deleted");
        assert_eq!(cue(CueSlot::Main), Some(10.0));
        let sent = bench.sent();
        assert!(!sent.iter().any(|c| matches!(c, Command::Seek { .. } | Command::Jump { .. })));
    }

    #[test]
    fn in_rel_and_played_by_itself_every_key_moving_the_track_does() {
        for drive in [Drive::Relative, Drive::Internal] {
            let bench = deck_a(drive);
            for id in MOVING {
                bench.press(id, 1.0).unwrap_or_else(|e| panic!("{drive:?} {id}: {e}"));
                bench.press(id, 0.0).unwrap();
            }
            assert!(!bench.sent().is_empty());
        }
    }

    #[test]
    fn in_rel_a_cue_a_hot_cue_a_jump_and_a_loop_put_the_track_where_they_say() {
        let bench = deck_a(Drive::Relative);
        let at = |id: &str| {
            bench.press(id, 1.0).unwrap();
            bench.press(id, 0.0).unwrap();
            bench.run(0.01);
            bench.status(0).position_s
        };
        assert_eq!(at("deck1.hotcue1"), 30.0);
        assert_eq!(at("deck1.jump.-8"), 26.0);
        assert_eq!(at("deck1.cue.goto"), 20.0);
        assert_eq!(at("deck1.start"), 0.0);
        at("deck1.loop.4");
        assert!(bench.status(0).looping.active);
        bench.at(0, 12.0);
        assert!((bench.status(0).position_s - 12.0).abs() < 1e-3, "the screen's place");
    }

    #[test]
    fn a_controller_is_told_a_refusal_once_for_the_messages_of_a_gesture() {
        let bench = Arc::new(deck_a(Drive::Absolute));
        let send = |id: &str, value: f32| {
            let source =
                Source::Controller(Moved { device: "DDJ".into(), at_s: 0.0, jog_steps_per_turn: 720.0 });
            let target: Target = id.parse().unwrap();
            bench.actions.perform(&bench, &target, Input::Value(value), source, Answer::Told, Gesture::new());
        };
        for value in [0.2, 0.4, 0.6, 0.8] {
            send("deck1.position", value);
        }
        send("deck1.cue", 1.0);
        send("deck1.cue", 0.0);
        bench.actions.flush();
        let told = bench.told();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].0, FAILED_EVENT);
        assert_eq!(told[0].1["code"], "recordHolds");
        assert_eq!(told[0].1["deck"], 0);
    }

    #[test]
    fn the_fader_start_leaves_a_deck_its_record_holds_in_place_alone() {
        let bench = deck_a(Drive::Absolute);
        lock(&bench.state.decks)[0].fader_start = true;
        for gain in [0.0, 1.0, 0.0] {
            crate::actions::mixer::set_volume(&bench.state, 0, gain).unwrap();
        }
        let sent = bench.sent();
        assert!(sent.iter().all(|c| matches!(c, Command::SetVolume { .. })));
    }
}
