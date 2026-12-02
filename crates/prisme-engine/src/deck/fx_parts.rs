//! Where each slot of a deck's chain plays: on the whole deck, or on some parts of the track.
//! The slots on the same parts make a group, read apart from the rest and run through them in
//! their order. A group whose parts hold another's (the instrumental, the drums) takes that
//! one as its effects left it: the drums go through theirs, then with the bass and the other
//! instruments through the instrumental's.

use crate::stems::{Apart, Parts, APART_GROUPS};
use prisme_dsp::FX_SLOTS;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Group {
    pub(crate) parts: Parts,
    /// The group whose parts hold these, which this one goes into.
    pub(crate) into: Option<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct FxParts {
    /// The parts each slot is on (none: the whole deck).
    slots: [Parts; FX_SLOTS],
    /// The groups, fewer parts first: each before the one it goes into.
    groups: [Group; APART_GROUPS],
    count: usize,
}

impl FxParts {
    pub(crate) fn set(&mut self, slot: usize, parts: Parts) {
        let Some(at) = self.slots.get_mut(slot) else { return };
        *at = parts;
        let mut groups = [Parts::NONE; APART_GROUPS];
        let mut count = 0;
        for parts in self.slots {
            if !parts.is_empty() && !groups[..count].contains(&parts) {
                groups[count] = parts;
                count += 1;
            }
        }
        // fewer parts first, in the order of the slots between groups as large
        for i in 1..count {
            let mut j = i;
            while j > 0 && groups[j - 1].count() > groups[j].count() {
                groups.swap(j - 1, j);
                j -= 1;
            }
        }
        self.groups = std::array::from_fn(|g| Group {
            parts: groups[g],
            into: (g < count).then(|| (g + 1..count).find(|&h| groups[h].holds(groups[g]))).flatten(),
        });
        self.count = count;
    }

    /// Whether any slot is on parts of the track.
    pub(crate) fn any(&self) -> bool {
        self.count > 0
    }

    /// Whether `slot` plays on the whole deck.
    pub(crate) fn on_deck(&self, slot: usize) -> bool {
        self.slots[slot].is_empty()
    }

    /// The group `slot` is in, if it is on parts.
    pub(crate) fn group_of(&self, slot: usize) -> Option<usize> {
        let parts = self.slots[slot];
        self.groups[..self.count].iter().position(|g| !parts.is_empty() && g.parts == parts)
    }

    pub(crate) fn groups(&self) -> &[Group] {
        &self.groups[..self.count]
    }

    /// What each group reads apart: its parts but those of the groups before it, which go
    /// into it already (or, sharing parts without holding them, keep them).
    pub(crate) fn apart(&self) -> Apart {
        let mut taken = Parts::NONE;
        std::array::from_fn(|g| {
            let own = self.groups[g].parts.without(taken);
            taken = taken.and(self.groups[g].parts);
            own
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stems::Stem;

    const VOCALS: Parts = Parts::of(Stem::Vocals);
    const DRUMS: Parts = Parts::of(Stem::Drums);
    const INSTRUMENTAL: Parts = Parts::of(Stem::Drums).and(Parts::of(Stem::Bass)).and(Parts::OTHER);

    fn of(slots: [Parts; FX_SLOTS]) -> FxParts {
        let mut parts = FxParts::default();
        for (slot, p) in slots.into_iter().enumerate() {
            parts.set(slot, p);
        }
        parts
    }

    #[test]
    fn slots_on_the_same_parts_make_one_group() {
        let parts = of([VOCALS, Parts::NONE, VOCALS]);
        assert_eq!(parts.groups(), [Group { parts: VOCALS, into: None }]);
        assert_eq!([0, 1, 2].map(|s| parts.group_of(s)), [Some(0), None, Some(0)]);
        assert_eq!([0, 1, 2].map(|s| parts.on_deck(s)), [false, true, false]);
        assert_eq!(parts.apart(), [VOCALS, Parts::NONE, Parts::NONE]);
    }

    #[test]
    fn a_group_inside_another_goes_into_it() {
        let parts = of([INSTRUMENTAL, VOCALS, DRUMS]);
        assert_eq!(
            parts.groups(),
            [
                Group { parts: VOCALS, into: None },
                Group { parts: DRUMS, into: Some(2) },
                Group { parts: INSTRUMENTAL, into: None },
            ]
        );
        assert_eq!([0, 1, 2].map(|s| parts.group_of(s)), [Some(2), Some(0), Some(1)]);
        assert_eq!(parts.apart(), [VOCALS, DRUMS, INSTRUMENTAL.without(DRUMS)]);
    }

    #[test]
    fn groups_sharing_parts_without_holding_them_keep_them_in_the_first() {
        let drums_and_bass = DRUMS.and(Parts::of(Stem::Bass));
        let parts = of([VOCALS.and(DRUMS), drums_and_bass, Parts::NONE]);
        assert!(parts.groups().iter().all(|g| g.into.is_none()));
        assert_eq!(parts.apart(), [VOCALS.and(DRUMS), Parts::of(Stem::Bass), Parts::NONE]);
    }

    #[test]
    fn back_on_the_deck_the_group_goes() {
        let mut parts = of([VOCALS, Parts::NONE, Parts::NONE]);
        parts.set(0, Parts::NONE);
        assert!(!parts.any());
        assert_eq!(parts.apart(), [Parts::NONE; APART_GROUPS]);
    }
}
