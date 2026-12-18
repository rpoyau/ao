//! The observer takes the entire Q4 chart, including unvisited vertices.
//! Only committed events carry occurrences. The same chart is then inset
//! at each visible ancestor, preserving exact addresses through zoom.
use super::{lookup, Cell, Kind, Reader, Result, Table, Tables};
use afc_core::{Q4Axis, Q4Vertex};
use std::collections::BTreeMap;

fn label(v: Q4Vertex) -> Cell {
    Cell::Label(format!("{:04b}", v.bits()))
}

pub(super) fn bind(reader: &mut Reader<'_>) -> Result<()> {
    use Kind::{Number, Vertex};
    let mut sites = Table::with(&[
        ("vertex", Vertex),
        ("e1", Number),
        ("e2", Number),
        ("e3", Number),
        ("e4", Number),
    ]);
    let mut distances = Table::with(&[
        ("region", Vertex),
        ("vertex", Vertex),
        ("hops", Number),
        ("axis", Number),
        ("forward", Number),
    ]);
    let vertices = || (0..16).filter_map(Q4Vertex::from_bits);
    for source in vertices() {
        let mut row = vec![label(source)];
        for axis in Q4Axis::ALL {
            row.push(Cell::num(i128::from(source.bits() & axis.bit() != 0)));
        }
        sites.rows.push(row);
        for target in vertices() {
            let axis = Q4Axis::ALL
                .into_iter()
                .find(|&a| source.step(a) == target)
                .map_or(0, |a| a.index() as i128 + 1);
            distances.rows.push(vec![
                label(source),
                label(target),
                Cell::num(source.hamming_distance(target).into()),
                Cell::num(axis),
                Cell::num(i128::from(source.bits() < target.bits())),
            ]);
        }
    }
    reader.bind("sites", sites, "Q4 vertices in E1 to E4 order")?;
    reader.bind("distances", distances, "Q4 ordered pairs and H1 axis")
}

fn field(t: &Table, name: &str, ty: Kind) -> Result<usize> {
    let i = t.index(name)?;
    if t.columns[i].1 != ty {
        return Err(format!("nest expects {name} with type {ty:?}"));
    }
    Ok(i)
}

fn text(c: &Cell) -> Result<&str> {
    match c {
        Cell::Label(s) => Ok(s),
        _ => Err("expected a structural label".into()),
    }
}

type Point = (i128, i128);
type Grid<'a> = BTreeMap<&'a str, Point>;

fn chart(points: &Table, radix: i128) -> Result<Grid<'_>> {
    let key = field(points, "vertex", Kind::Vertex)?;
    let x = points.number("x")?;
    let y = points.number("y")?;
    let mut grid = Grid::new();
    let mut bounds = (0u128, 0u128);
    for row in &points.rows {
        let v = text(&row[key])?;
        let p = (row[x].value()?.as_int()?, row[y].value()?.as_int()?);
        if v.len() != 4
            || !v.bytes().all(|c| matches!(c, b'0' | b'1'))
            || grid.insert(v, p).is_some()
        {
            return Err("invalid or repeated Q4 vertex".into());
        }
        bounds.0 = bounds.0.max(p.0.unsigned_abs());
        bounds.1 = bounds.1.max(p.1.unsigned_abs());
    }
    if grid.len() != 16 {
        return Err("nest needs one point for every Q4 vertex".into());
    }
    // At the first differing vertex, the tail on each axis has magnitude
    // at most max_abs / (radix - 1). Require disjoint child boxes even
    // at arbitrary depth. Distances are integers, so round the bound down.
    let span = |m: u128| -> Result<u128> {
        Ok(m.checked_mul(2).ok_or("chart extent overflow")? / (radix - 1) as u128)
    };
    let (w, h) = (span(bounds.0)?, span(bounds.1)?);
    for (i, &(x, y)) in grid.values().enumerate() {
        for &(u, v) in grid.values().skip(i + 1) {
            if x.abs_diff(u) <= w && y.abs_diff(v) <= h {
                return Err("overlapping Q4 insets at this radix".into());
            }
        }
    }
    Ok(grid)
}

// Coordinates are numerators, with a common denominator at each level.
// Repeated vertices consume an address slot, including hinge and dwell.
fn extend(grid: &Grid<'_>, radix: i128, center: Point, vertex: &str) -> Result<Point> {
    let &(u, v) = grid.get(vertex).ok_or("unknown Q4 address component")?;
    let shift = |n: i128, digit| {
        n.checked_mul(radix)
            .and_then(|n| n.checked_add(digit))
            .ok_or("Q4 coordinate overflow")
    };
    Ok((shift(center.0, u)?, shift(center.1, v)?))
}

pub(super) fn nest(input: &Table, tables: &Tables, args: &[&str]) -> Result<Table> {
    let [points, "by", history, target, "radix", base] = args else {
        return Err("expected nest POINTS by PATH VERTEX radix N".into());
    };
    let radix = base
        .parse::<i128>()
        .ok()
        .filter(|&n| n >= 2 && n.to_string() == *base)
        .ok_or("nest requires an integer radix of at least two")?;
    let path = field(input, history, Kind::Path)?;
    let to = field(input, target, Kind::Vertex)?;
    let grid = chart(lookup(tables, points)?, radix)?;
    let mut out = Table {
        columns: input.columns.clone(),
        rows: Vec::new(),
    };
    for name in ["cx", "cy", "scale", "tx", "ty"] {
        if input.index(name).is_ok() {
            return Err(format!("nest would shadow {name}"));
        }
        out.columns.push((name.into(), Kind::Number));
    }
    if out.columns.len() > 64 || input.rows.len() > 4_000_000 / out.columns.len() {
        return Err("nest exceeds observation budget".into());
    }
    for row in &input.rows {
        let mut center = (0, 0);
        let mut scale = 1i128;
        for v in text(&row[path])?.split(',') {
            center = extend(&grid, radix, center, v)?;
            scale = scale.checked_mul(radix).ok_or("Q4 scale overflow")?;
        }
        let (tx, ty) = extend(&grid, radix, center, text(&row[to])?)?;
        scale.checked_mul(radix).ok_or("Q4 child scale overflow")?;
        let mut r = row.clone();
        r.extend([center.0, center.1, scale, tx, ty].map(Cell::num));
        out.rows.push(r);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Reader<'static> {
        let mut reader = Reader {
            source: "",
            tables: Tables::new(),
            facts: BTreeMap::new(),
            studied: Default::default(),
            evidence: String::new(),
            cells: 0,
        };
        bind(&mut reader).unwrap();
        for code in [
            "relation lines = sites calc x = e1 + 2 * e2",
            "relation points = lines calc y = e3 + 2 * e4",
        ] {
            reader
                .read(&code.split_whitespace().collect::<Vec<_>>())
                .unwrap();
        }
        reader
    }
    fn inputs() -> Table {
        let mut t = Table::with(&[
            ("path", Kind::Path),
            ("after", Kind::Vertex),
            ("id", Kind::Id),
        ]);
        for (i, (path, v)) in [
            ("0000,0001", "0011"),
            ("0000,0001,0011", "0011"),
            ("0000,0001,0011", "0011"),
            ("0000,0001,0001", "0011"),
        ]
        .into_iter()
        .enumerate()
        {
            t.rows.push(vec![
                Cell::Label(path.into()),
                Cell::Label(v.into()),
                Cell::Label(i.to_string()),
            ]);
        }
        t
    }
    fn run(tables: &Tables, radix: &str) -> Result<Table> {
        nest(
            &inputs(),
            tables,
            &["points", "by", "path", "after", "radix", radix],
        )
    }
    #[test]
    fn chart_uses_four_native_h1_axes_and_both_orientations() {
        let r = scene();
        let pairs = &r.tables["distances"];
        assert_eq!(pairs.rows.len(), 256);
        for axis in 1..=4 {
            for direction in 0..=1 {
                assert_eq!(
                    pairs
                        .rows
                        .iter()
                        .filter(|r| r[2..] == [Cell::num(1), Cell::num(axis), Cell::num(direction)])
                        .count(),
                    8
                );
            }
        }
        assert_eq!(r.tables["sites"].rows[1][1..], [1, 0, 0, 0].map(Cell::num));
    }
    #[test]
    fn parent_target_equals_child_center_without_merging_occurrences() {
        let r = scene();
        let out = run(&r.tables, "10").unwrap();
        let rows = &out.rows;
        assert_eq!(rows[0][6..], rows[1][3..5]);
        assert_eq!(rows[1][3..], [13, 0, 1000, 133, 0].map(Cell::num));
        assert_eq!(rows[1][3..], rows[2][3..]);
        assert_ne!(rows[1][2], rows[2][2]);
        assert_ne!(rows[1][3], rows[3][3]);
        let mut shuffled = r.tables;
        shuffled.get_mut("points").unwrap().rows.reverse();
        assert_eq!(run(&shuffled, "10").unwrap().rows, *rows);
    }
    #[test]
    fn rejects_unbound_colliding_and_overflowing_charts() {
        let mut r = scene();
        for radix in ["1", "7", "-8", "2/3", &i128::MAX.to_string()] {
            assert!(run(&r.tables, radix).is_err());
        }
        assert!(run(&r.tables, "8").is_ok());
        let x = r.tables["points"].number("x").unwrap();
        r.tables.get_mut("points").unwrap().rows[1][x] = Cell::num(0);
        assert!(run(&r.tables, "10").is_err());
        r.tables.get_mut("points").unwrap().rows.remove(1);
        assert!(run(&r.tables, "10").is_err());
    }
}
