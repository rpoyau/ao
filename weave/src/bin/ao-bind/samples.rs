//! Passive evidence only. Callback runs on completed branches. Branch IDs
//! distinguish alternatives and have no meaning as physical arrival times.
use super::frontier::Link;
use ao_runtime::mapped::Fabric;
use ao_tiny::wiring::Plan;
use std::{collections::BTreeSet, fmt::Write};

type SampleKey = (usize, i64, i64, i64, i8, Option<i64>);

#[derive(Default)]
pub struct Samples {
    pub text: String,
    seen: BTreeSet<SampleKey>,
    // One full owner ledger per class, in addition to the summary rows.
    shown: BTreeSet<&'static str>,
}
impl Samples {
    fn ledger(&mut self, group: &'static str, id: u64, f: &Fabric) {
        if !self.shown.insert(group) {
            return;
        }
        writeln!(self.text, "ledger={group} history={id} order=per_owner").unwrap();
        for o in f.owners() {
            for c in o.trace().as_slice() {
                writeln!(self.text,
                    "scope={} cut={} event={:?} prev={:?} next={:?} axis={:?} atom={:?} dwell={} digest={:016x}",
                    c.scope.raw(),c.cut,c.kind,c.prev_vertex,c.vertex,c.incoming.axis(),c.atom,c.dwell_burst_len,c.cert_digest).unwrap();
            }
        }
    }

    pub fn read(&mut self, p: &Plan, site: Option<usize>, id: u64, links: &[Link], f: &Fabric) {
        if self.text.len() > 65536 {
            return;
        }
        let paired = f.states().iter().any(|s| s.contact.is_some());
        if paired {
            self.ledger("paired", id, f);
        } else if !links.is_empty() {
            self.ledger("receipt", id, f);
        }
        for w in links {
            let r = &p.routes[w.route];
            let key = (
                w.route,
                w.parent.first,
                w.parent.cut,
                w.leg.received,
                w.parent.outward.sign_i8(),
                w.recipient.tip.map(|x| x.cut),
            );
            if !paired && !self.seen.insert(key) {
                continue;
            }
            write!(
                self.text,
                "sample_history={id} boundary={} route={}/{} sender={} recipient={} ",
                r.scope,
                r.kind,
                r.support,
                w.leg.from.raw(),
                w.leg.to.raw()
            )
            .unwrap();
            write!(
                self.text,
                "parent={}..{} hinge={} outward={} pressure={} residual={} exo={} ",
                w.parent.first,
                w.parent.cut,
                w.parent.hinge,
                w.parent.outward.sign_i8(),
                w.pressure,
                w.residual,
                w.path.x_exo
            )
            .unwrap();
            write!(
                self.text,
                "source_terms={:?} source_key={:016x} post_cut={} emitted={} axis={:?} received={} ",
                w.leg.source_terms,w.leg.source_binding.root,
                w.post.cut, w.leg.emitted, w.leg.axis, w.leg.received
            )
            .unwrap();
            writeln!(
                self.text,
                "recipient_cut={} recipient_tip={:?} lag={:?}",
                w.recipient.cut,
                w.recipient.tip.map(|r| r.cut),
                w.recipient.contact.and_then(|c| c.lag)
            )
            .unwrap();
        }
        let Some(i) = site else { return };
        let state = f.states()[i];
        if let Some(t) = state.tip.filter(|t| t.reclosures > 0 && t.cut == state.cut) {
            self.ledger("reclosure", id, f);
            writeln!(self.text,"reclosure_sample={id} owner={} start={:?} first={} hinge={} cut={} return_index={} outward={} flipped={}",
                     t.scope.raw(),t.retained_start,t.first,t.hinge,t.cut,t.reclosures,t.outward.sign_i8(),t.flipped).unwrap();
        }
    }
}
