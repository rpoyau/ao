//! A direct, directed contact at the same coordinate and local cut.
//!
//! The compiler selects an ordered contact + RCD pair and its common window.
//! The caller presents both committed states from one branch, starting at 1.
//! This finite realization compares fully enclosed retained returns. It does
//! not claim a fold, outer certificate, transit time or shed continuation.
//! All live state is fixed size apart from the optional evidence in history.
//! Neither the previous comparison nor a response is read back from history.

use crate::motion::{Return, State};
use afc_core::{HalfOpenWindow, OctalAnchor, RelationBinding, ScopeId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub a: Return,
    pub b: Return,
    pub bindings: [RelationBinding; 2],
    /// Independent in-window reclosure counts, including unpaired events.
    pub counts: [u64; 2],
    pub pressure: u64,
    pub lag: Option<i128>,
    pub attention: Option<i128>,
    pub change: Option<i128>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    scope: ScopeId,
    anchor: OctalAnchor,
    binding: RelationBinding,
    tip: Option<Return>,
    local_returns: u64,
    count: u64,
}

impl Source {
    pub(crate) fn advance(
        prior: Option<Self>,
        s: &State,
        window: HalfOpenWindow,
    ) -> Result<(Self, Option<Return>), String> {
        let binding = s.binding;
        if binding.arena == 0 || binding.site == 0 || binding.root == 0 || s.channel.is_some() {
            return Err("expected a bound local owner".into());
        }
        let mut src = prior.unwrap_or(Self {
            scope: s.scope,
            anchor: s.anchor,
            binding,
            tip: None,
            local_returns: 0,
            count: 0,
        });
        if src.scope != s.scope || src.anchor != s.anchor || src.binding != binding {
            return Err("changed direct lineage or direction".into());
        }
        let growth = s
            .local_returns
            .checked_sub(src.local_returns)
            .ok_or("regressed local count")?;
        if growth > 1 || s.local_returns > s.cut as u64 / 3 {
            return Err("invalid local count".into());
        }
        src.local_returns = s.local_returns;
        // An unchanged retained tip remains available as ancestry only.
        if s.tip == src.tip {
            return Ok((src, None));
        }
        let t = s.tip.ok_or("lost retained tip")?;
        let prior_count = src.tip.map_or(0, |p| p.reclosures + 1);
        if growth != 1
            || t.cut != s.cut
            || t.scope != src.scope
            || t.anchor != src.anchor
            || t.retained_start != s.vertex
            || t.first < 1
            || t.first >= t.hinge
            || t.hinge >= t.cut
            || t.hinge - t.first != 1
            || t.cut - t.hinge != 1 + i64::from(s.completed_dwell)
            || t.reclosures != prior_count
            || t.flipped != src.tip.is_some_and(|p| p.outward != t.outward)
            || src
                .tip
                .is_some_and(|p| p.retained_start != t.retained_start || p.cut >= t.first)
        {
            return Err("stale or incompatible local return".into());
        }
        src.tip = Some(t);
        if !window.contains(t.first) || !window.contains(t.cut) {
            return Ok((src, None));
        }
        if t.reclosures != 0 {
            src.count += 1;
        }
        Ok((src, Some(t)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Direct {
    window: HalfOpenWindow,
    weight: u32,
    cut: i64,
    sources: Option<[Source; 2]>,
    previous: Option<Option<i128>>,
    pending: Option<i128>,
    pub current: i128,
    pub applied: usize,
    pub history: Vec<Hit>,
}

impl Direct {
    pub fn new(window: (i64, i64), weight: u32) -> Result<Self, String> {
        let window = HalfOpenWindow::new(window.0, window.1).ok_or("invalid direct window")?;
        if weight == 0 {
            return Err("zero direct weight".into());
        }
        Ok(Self {
            window,
            weight,
            cut: 0,
            sources: None,
            previous: None,
            pending: None,
            current: 0,
            applied: 0,
            history: Vec::new(),
        })
    }

    /// Validate both observations before consuming any response. A pending
    /// response applies exactly at k+1, including the cut just beyond a window.
    pub fn step(&mut self, a: &State, b: &State) -> Result<(), String> {
        if let Some(hit) = self.advance(a, b)? {
            self.history.push(hit);
        }
        Ok(())
    }

    /// Online operation. A fresh event is returned directly to the caller.
    /// No saved evidence is consulted or appended.
    pub fn advance(&mut self, a: &State, b: &State) -> Result<Option<Hit>, String> {
        if a.cut != b.cut || self.cut.checked_add(1) != Some(a.cut) {
            return Err("direct comparison needs both exact successors".into());
        }
        if a.scope == b.scope
            || a.anchor != b.anchor
            || a.binding.arena != b.binding.arena
            || a.binding.site == b.binding.site
        {
            return Err("direct comparison needs two sites in one arena and coordinate".into());
        }
        let (left, x) = Source::advance(self.sources.map(|p| p[0]), a, self.window)?;
        let (right, y) = Source::advance(self.sources.map(|p| p[1]), b, self.window)?;
        self.accept(a.cut, (left, x), (right, y))
    }

    // Numeric contact transition shared by the full product and the timing
    // quotient. Source::advance has already verified each local commitment.
    pub(crate) fn accept(
        &mut self,
        cut: i64,
        (left, x): (Source, Option<Return>),
        (right, y): (Source, Option<Return>),
    ) -> Result<Option<Hit>, String> {
        if self.cut.checked_add(1) != Some(cut)
            || left.anchor != right.anchor
            || left.scope == right.scope
            || left.binding.site == right.binding.site
            || left.binding.arena != right.binding.arena
            || [x, y].into_iter().flatten().any(|r| r.cut != cut)
        {
            return Err("incompatible contact frame".into());
        }
        let mut current = self.current;
        let mut applied = self.applied;
        if let Some(increment) = self.pending {
            current = current
                .checked_add(increment)
                .ok_or("direct current overflow")?;
            applied = applied.checked_add(1).ok_or("response counter overflow")?;
        }
        let mut event = None;
        let mut next = None;
        if let (Some(x), Some(y)) = (x, y) {
            // A fresh local RD is 3 + m. Reject unrepresentable pressure
            // before publishing any state. Count <= i64::MAX / 3, so the
            // product of any admitted pressure and lag fits i128.
            let duration = (x.cut - x.first + 1).min(self.window.width()) as u64;
            let pressure = u64::from(self.weight)
                .checked_mul(duration)
                .ok_or("direct pressure overflow")?;
            let lag = (self.previous.is_some() && left.count != 0 && right.count != 0)
                .then_some(i128::from(left.count) - i128::from(right.count));
            let change = lag.zip(self.previous.flatten()).map(|(now, old)| now - old);
            let attention = lag.map(|l| l * i128::from(pressure));
            next = attention.map(|v| v / i128::from(pressure));
            self.previous = Some(lag);
            event = Some(Hit {
                a: x,
                b: y,
                bindings: [left.binding, right.binding],
                counts: [left.count, right.count],
                pressure,
                lag,
                attention,
                change,
            });
        }
        self.current = current;
        self.applied = applied;
        self.pending = next;
        self.cut = cut;
        self.sources = Some([left, right]);
        Ok(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mapped::{Action, Fabric, Input, Site};
    use crate::relations::horizon::Alternative;
    use afc_core::{BoundaryAdmissibility, LocalContrast, Q4Axis};

    fn pair() -> Fabric {
        let sites = [1, 2].map(|id| Site {
            scope: ScopeId::new(id),
            anchor: OctalAnchor::new(7),
            boundary: BoundaryAdmissibility::UNIFORM_OPEN,
        });
        let bindings = [1, 2].map(|id| RelationBinding {
            arena: 7,
            site: id,
            root: id as u64,
            parents: 0,
        });
        Fabric::bound(&sites, &[], &[], &bindings).unwrap()
    }
    // Test-only local paths. Every edge after the initial contrast is
    // checked against the actual live support before commitment.
    fn path(lengths: &[usize]) -> Vec<Input> {
        let mut sign = LocalContrast::Pos;
        let mut word = Vec::new();
        for (index, &n) in lengths.iter().enumerate() {
            let axis = Q4Axis::ALL[index % 4];
            word.push(Input::Edge(axis, sign));
            word.push(Input::Hinge);
            word.extend(std::iter::repeat_n(Input::Dwell, n - 3));
            sign = sign.mirror();
            word.push(Input::Edge(axis, sign));
        }
        word
    }
    fn steps() -> Vec<[State; 2]> {
        let mut f = pair();
        let mut rows = Vec::new();
        for (x, y) in path(&[3; 7]).into_iter().zip(path(&[3, 5, 5, 5, 3])) {
            for (id, input) in [x, y].into_iter().enumerate() {
                if !rows.is_empty() {
                    let alt = match input {
                        Input::Edge(axis, sign) => Alternative::Edge(axis, sign),
                        Input::Hinge => Alternative::Hinge,
                        Input::Dwell => Alternative::Dwell,
                    };
                    assert!(f.horizon(id).unwrap().iter().any(|v| v == alt));
                }
                f.commit(Action::Local(id, input)).unwrap();
            }
            rows.push([f.states()[0], f.states()[1]]);
        }
        rows
    }
    #[test]
    fn simultaneous_hits_count_unilateral_reclosures_and_apply_once() {
        let mut d = Direct::new((0, 21), 3).unwrap();
        let mut reversed = d.clone();
        for [a, b] in steps() {
            d.step(&a, &b).unwrap();
            reversed.step(&b, &a).unwrap();
            if a.cut == 3 {
                assert_eq!(d.history[0].lag, None);
            }
            if a.cut == 18 {
                let hit = d.history[1];
                assert_eq!(hit.bindings, [a.binding, b.binding]);
                assert_eq!(hit.counts, [5, 3]);
                assert_eq!(
                    (hit.lag, hit.pressure, hit.attention, hit.change),
                    (Some(2), 9, Some(18), None)
                );
                let rev = reversed.history[1];
                assert_eq!(
                    (rev.lag, rev.pressure, rev.attention),
                    (Some(-2), 15, Some(-30))
                );
            }
            if a.cut <= 18 {
                assert_eq!((d.current, d.applied), (0, 0));
            } else {
                assert_eq!((d.current, d.applied), (2, 1));
            }
        }
        assert_eq!(
            d.history.iter().map(|h| h.a.cut).collect::<Vec<_>>(),
            [3, 18, 21]
        );
        assert_eq!(d.history[2].change, Some(0));
        assert_eq!(reversed.current, -2);
    }
    #[test]
    fn moving_window_and_history_removal() {
        let mut d = Direct::new((0, 18), 3).unwrap();
        let mut shifted = Direct::new((3, 21), 3).unwrap();
        let mut silent = d.clone();
        for [a, b] in steps() {
            for s in [&mut d, &mut shifted, &mut silent] {
                s.step(&a, &b).unwrap();
            }
            silent.history.clear();
        }
        assert_eq!((d.current, d.applied, d.history.len()), (2, 1, 2));
        assert_eq!((silent.current, silent.applied), (d.current, d.applied));
        assert_eq!(shifted.history[0].a.cut, 18);
        assert_eq!(shifted.history[0].lag, None);
        assert_eq!(shifted.history[1].lag, Some(2));
        assert_eq!(shifted.applied, 0);
    }
    #[test]
    fn replay_gap_alias_staleness_and_rebind_are_atomic() {
        for w in [(0, 0), (2, 1), (i64::MIN, i64::MAX)] {
            assert!(Direct::new(w, 3).is_err());
        }
        assert!(Direct::new((0, 21), 0).is_err());
        let rows = steps();
        let mut d = Direct::new((0, 21), 3).unwrap();
        for [a, b] in &rows[..18] {
            d.step(a, b).unwrap();
        }
        let before = d.clone();
        let [a, b] = rows[18];
        let mut rebound = a;
        rebound.binding.root += 1;
        let mut alias = b;
        alias.binding.site = a.binding.site;
        let mut foreign = b;
        foreign.anchor = OctalAnchor::new(9);
        let mut stale = b;
        stale.tip = rows[2][1].tip;
        let mut missing = b;
        missing.tip = None;
        for [x, y] in [
            rows[17],
            rows[19],
            [a, a],
            [b, a],
            [a, rows[19][1]],
            [a, alias],
            [rebound, b],
            [a, foreign],
            [a, stale],
            [a, missing],
        ] {
            assert!(d.step(&x, &y).is_err());
            assert_eq!(d, before);
        }
        d.step(&a, &b).unwrap();
        assert_eq!((d.current, d.applied), (2, 1));
    }
    #[test]
    fn odd_and_long_dwells_reach_direct_contact_once_with_their_full_rd() {
        let durations = [4, 6, 260];
        let mut d = Direct::new((0, 270), 3).unwrap();
        let mut f = pair();
        for input in path(&durations) {
            for i in [0, 1] {
                f.commit(Action::Local(i, input)).unwrap();
            }
            d.step(&f.states()[0], &f.states()[1]).unwrap();
        }
        assert_eq!(d.history.len(), durations.len());
        for (i, (h, rd)) in d.history.iter().zip(durations).enumerate() {
            assert_eq!(h.pressure, 3 * rd as u64);
            assert_eq!(h.counts, [i as u64; 2]);
            assert_eq!(h.lag, (i > 0).then_some(0));
            assert_eq!(h.a.flipped, i > 0);
        }
    }

    #[test]
    fn direct_pressure_overflow_does_not_publish_a_partial_transition() {
        // Exercise the endpoint arithmetic boundary without billions of cuts.
        let cut = i64::from(u32::MAX) + 3;
        let mut d = Direct::new((0, cut), u32::MAX).unwrap();
        d.cut = cut - 1;
        let [a, b] = steps()[2].map(|mut s| {
            s.completed_dwell = u32::MAX;
            s.cut = cut;
            s.tip.as_mut().unwrap().cut = cut;
            s
        });
        let before = d.clone();
        assert_eq!(d.step(&a, &b).unwrap_err(), "direct pressure overflow");
        assert_eq!(d, before);
    }

    #[test]
    fn a_bound_zero_lag_and_a_missing_lag_are_distinct() {
        let mut d = Direct::new((0, 21), 3).unwrap();
        let mut f = pair();
        for input in path(&[3, 3, 3]) {
            for i in [0, 1] {
                f.commit(Action::Local(i, input)).unwrap();
            }
            d.step(&f.states()[0], &f.states()[1]).unwrap();
        }
        assert_eq!(d.history[0].lag, None);
        assert_eq!(d.history[1].lag, Some(0));
        assert_eq!(d.history[1].attention, Some(0));
        assert_eq!((d.current, d.applied), (0, 1));
    }
}
