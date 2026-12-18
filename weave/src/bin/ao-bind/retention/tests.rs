use super::*;
use std::collections::HashSet;

const SOURCE: &str = include_str!("../../../../main/book/r02/receiver.ao");
const ID: Boundary = Boundary {
    owner: 31,
    scope: 4,
};
fn transfer(src: &str, bytes: &[u8], invert: bool) -> Result<(Vec<u8>, Totals)> {
    send(
        src,
        ID,
        &vec![("text".into(), bytes.to_vec())],
        invert,
        |_, _, _| {},
    )
}
fn round(bytes: &[u8]) -> Vec<u8> {
    let (state, t) = transfer(SOURCE, bytes, false).unwrap();
    assert_eq!(t.trits, 6 * bytes.len());
    assert_eq!(t.returns, 2 * t.trits as u64);
    assert_eq!(expose(&state, ID, "read").unwrap(), bytes);
    state
}
fn erase(b: u8, collapse: bool) -> Vec<Atom> {
    let c = unspool_bytes_to_adapter_frames(&[b])[0].raw_carrier;
    let mut v = Vec::new();
    for &a in c.as_slice() {
        if a == Atom::DWELL && (!collapse || v.last() == Some(&a)) {
            continue;
        }
        v.push(a);
    }
    v
}

#[test]
fn observed_aliases_are_real_and_ordered_links_separate_them() {
    let projected = (0..=255u8).map(|b| erase(b, false)).collect::<HashSet<_>>();
    assert_eq!(projected.len(), 63);
    for (a, b, collapse) in [(b'i', b'e', false), (b'I', b'K', false), (b'T', b'Z', true)] {
        assert_eq!(erase(a, collapse), erase(b, collapse));
        let left = round(&[a]);
        let right = round(&[b]);
        // Compare equal-length cold cells excluding header, key and checksum.
        assert_ne!(&left[21..35], &right[21..35]);
    }
    let l = round(b"Kai");
    let r = round(b"Kae");
    assert_eq!(l[..53], r[..53]);
    assert_ne!(l[57..71], r[57..71]);
}
#[test]
fn every_octet_survives_omission_rollover_and_a_single_byte_reader() {
    struct Fragments(io::Cursor<Vec<u8>>);
    impl Read for Fragments {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            let n = b.len().min(1);
            self.0.read(&mut b[..n])
        }
    }
    let all = (0..=255u8).chain([0; 97]).collect::<Vec<_>>();
    let data = limited(Fragments(io::Cursor::new(all.clone())), MAX_BYTES).unwrap();
    assert_eq!(data, all);
    let s = round(&data);
    let cells = s[17..s.len() - 8]
        .chunks_exact(18)
        .take(256)
        .map(|r| &r[4..])
        .collect::<HashSet<_>>();
    assert_eq!(cells.len(), 256);
    assert!(limited(&[0; 8][..], 7).is_err());
}
#[test]
fn exact_spelling_survives_changing_carrier_polarity_and_names() {
    let sample = "7 07 1/2 2/4 1:2 2:4 é e\u{301} Ω ⊢ |- ⋈\n";
    let l = round(sample.as_bytes());
    let r = transfer(SOURCE, sample.as_bytes(), true).unwrap().0;
    assert_eq!(l, r);
    let renamed = SOURCE
        .replace(" x ", " east ")
        .replace("\nx ", "\neast ")
        .replace(" x\n", " east\n")
        .replace("links", "result");
    assert_eq!(transfer(&renamed, sample.as_bytes(), true).unwrap().0, l);
}
#[test]
fn one_occurrence_many_returns_and_repeated_exposure() {
    round(b"");
    let s = round(b"a");
    let t = round(b"aa");
    assert_ne!(s, t);
    assert_eq!(t[21..35], t[39..53]);
    for _ in 0..3 {
        assert_eq!(expose(&t, ID, "read").unwrap(), b"aa");
    }
    let wider = SOURCE.replace("(0,4]", "(0,5]");
    let (u, t) = transfer(&wider, b"a", false).unwrap();
    assert_eq!(u, s);
    assert_eq!(t.returns, 108);
    assert_eq!(expose(&u, ID, "read").unwrap(), b"a");
}
#[test]
fn authored_pairing_and_real_contacts_are_both_required() {
    for src in [
        SOURCE.replace("pairs legs", "link legs"),
        SOURCE.replace("pairs legs", "matching legs"),
        SOURCE.replace("port != mate", "port == mate"),
        SOURCE.replace("on outward", "on port"),
        SOURCE.replace("mate=port", "mate=outward"),
        SOURCE.replace("observe links", "observe peers"),
        SOURCE.replace("(0,4]", "(0,2]"),
        SOURCE.replace("(0,12]", "(0,8]"),
    ] {
        assert!(transfer(&src, b"a", false).is_err(), "{src}")
    }
}
#[test]
fn missing_and_wrong_receiver_or_modified_record_refuse() {
    for id in ["", "2", "1:0", "0:1", "1:2:3", "1:+1", "1:01"] {
        assert!(boundary(id).is_err())
    }
    let s = round(b"rr");
    for id in ["1:4", "31:5"] {
        assert!(expose(&s, boundary(id).unwrap(), "read").is_err())
    }
    for n in 0..s.len() {
        assert!(expose(&s[..n], ID, "read").is_err());
        let mut change = s.clone();
        change[n] ^= 1;
        assert!(expose(&change, ID, "read").is_err());
    }
    assert!(expose(&s, ID, "frames").is_err());
}
