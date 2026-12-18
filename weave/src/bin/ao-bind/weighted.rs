//! Passive projection of declared Q4 slot weights. No walk, route, or random draw.
//! A zero-role slot keeps its geometric label. Its neighbour is never a move.
use afc_core::{BoundaryAdmissibility, DirectedQ4State, HalfOpenWindow, Q4Axis, Q4Vertex};
use aod_observe::Rational;
use std::fmt::Write;

fn vertex(raw: &str) -> Result<Q4Vertex, String> {
    if raw.len() == 4 && raw.bytes().all(|b| matches!(b, b'0' | b'1')) {
        return u8::from_str_radix(raw, 2)
            .ok()
            .and_then(Q4Vertex::from_bits)
            .ok_or("Q4 vertex".into());
    }
    Err("expected four binary digits".into())
}
fn axis(raw: &str) -> Result<Q4Axis, String> {
    match raw {
        "E1" => Ok(Q4Axis::E1),
        "E2" => Ok(Q4Axis::E2),
        "E3" => Ok(Q4Axis::E3),
        "E4" => Ok(Q4Axis::E4),
        _ => Err("expected E1 through E4".into()),
    }
}
fn uint(raw: &str) -> Result<u32, String> {
    raw.parse::<u32>()
        .ok()
        .filter(|n| n.to_string() == raw)
        .ok_or("expected unsigned integer".into())
}
fn boundary(header: &str) -> Result<(u64, &str, HalfOpenWindow), String> {
    let (coord, b) = header
        .split_once('⊢')
        .ok_or("expected Fractal coordinate and boundary")?;
    let coord = coord
        .trim()
        .parse::<u64>()
        .map_err(|_| "invalid coordinate")?;
    let (name, other) = b
        .trim()
        .strip_prefix('(')
        .and_then(|s| s.split_once(','))
        .ok_or("boundary")?;
    let name = name.trim();
    let (d, omega) = other
        .trim()
        .strip_suffix(')')
        .and_then(|s| s.split_once(','))
        .ok_or("boundary window")?;
    if !name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || d.trim().strip_prefix("∂_T ") != Some(name)
    {
        return Err("expected matching boundary names".into());
    }
    let (u, v) = omega
        .trim()
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(']'))
        .and_then(|s| s.split_once(','))
        .ok_or("expected (u,v]")?;
    let k = |s: &str| {
        s.trim()
            .parse::<i64>()
            .map_err(|_| "invalid window endpoints")
    };
    let window = HalfOpenWindow::new(k(u)?, k(v)?).ok_or("empty or overflowing window")?;
    Ok((coord, name, window))
}
#[derive(Clone, Copy)]
struct Slot<'a> {
    axis: Q4Axis,
    tag: &'a str,
    sign: i8,
    weight: u32,
}
fn evaluate(src: &str) -> Result<String, String> {
    let mut lines = src
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'));
    let (coord, b, window) = boundary(lines.next().ok_or("empty program")?)?;
    let initial = lines
        .next()
        .ok_or("missing initial vertex")?
        .split_whitespace()
        .collect::<Vec<_>>();
    let (v, incoming) = match initial.as_slice() {
        ["Q4", s] => (vertex(s)?, None),
        ["Q4", s, "incoming", a] => (vertex(s)?, Some(axis(a)?)),
        _ => return Err("expected Q4 vertex with optional incoming axis".into()),
    };
    let mut pool = Vec::<Slot>::new();
    let mut region = None;
    let mut scale = None;
    let mut dwell = None;
    for line in lines {
        let tokens = line.split_whitespace().collect::<Vec<_>>();
        match tokens.as_slice() {
            ["region", members @ ..] if region.is_none() => {
                let mut set = 0u16;
                for m in members {
                    let bit = 1u16 << vertex(m)?.bits();
                    if set & bit != 0 {
                        return Err("duplicate region member".into());
                    }
                    set |= bit;
                }
                if set & (1 << v.bits()) == 0 {
                    return Err("active vertex must be inside the region".into());
                }
                region = Some(set);
            }
            ["duration", rd, "factor", c] if scale.is_none() => {
                let (rd, c) = (uint(rd)?, uint(c)?);
                if rd == 0 || c == 0 {
                    return Err("duration and factor must be positive".into());
                }
                scale = Some((rd, c));
            }
            [mode @ ("admit" | "block"), "0_D"] if dwell.is_none() => {
                dwell = Some(*mode == "admit")
            }
            ["slot", a, t, "w", w] => {
                let a = axis(a)?;
                if let Some(last) = incoming {
                    let fresh = DirectedQ4State::new(v, last).non_backtracking_successors();
                    if !fresh.iter().any(|q| q.incoming == a) {
                        return Err("incoming axis is not fresh".into());
                    }
                }
                let sign = match *t {
                    "-1" => -1,
                    "+1" => 1,
                    "0_H" | "0_D" => 0,
                    _ => return Err("use signed contrast, 0_H or 0_D".into()),
                };
                if pool
                    .iter()
                    .any(|r| (r.axis == a && r.tag == *t) || (sign == 0 && r.sign == 0))
                {
                    return Err("duplicate slot or ambiguous zero role".into());
                }
                pool.push(Slot {
                    axis: a,
                    tag: t,
                    sign,
                    weight: uint(w)?,
                });
            }
            _ => return Err(format!("unknown or repeated boundary operand {line}")),
        }
    }
    if pool.iter().any(|r| r.tag == "0_D") != dwell.is_some() {
        return Err("an optional dwell slot requires exactly one 0_D admissibility".into());
    }
    // Mask the dwell role independently. Its slot can still carry a branch.
    // The hinge is structurally available even when the dwell row vanishes.
    let adm = BoundaryAdmissibility {
        adm_dwell: u8::from(dwell.unwrap_or(true)),
        ..BoundaryAdmissibility::UNIFORM_OPEN
    };
    let admitted = |r: &Slot| r.tag != "0_D" || adm.adm_dwell == 1;
    let exterior =
        |r: &Slot| region.map(|set| r.sign != 0 && set & (1u16 << v.step(r.axis).bits()) == 0);
    let mut mass = [0i128; 3];
    let mut roles = [false; 3];
    let mut out = 0i128;
    for r in pool.iter().filter(|r| admitted(r)) {
        let i = (r.sign + 1) as usize;
        roles[i] = true;
        mass[i] += i128::from(r.weight);
        if exterior(r) == Some(true) {
            out += i128::from(r.weight);
        }
    }
    // At most two oriented rows per axis and one zero row. Even a u32
    // duration and factor keep the weighted numerator below 2^100.
    let z = mass.iter().sum::<i128>();
    if z == 0 {
        return Err("kernel undefined at zero admitted mass".into());
    }
    let prob = |w: i128| Rational::new(w, z);
    let [neg, zero, pos] = mass.map(prob);
    let support = roles.iter().filter(|&&x| x).count();
    let positive = mass.iter().filter(|&&x| x > 0).count();
    let clipped = scale.map(|(rd, _)| i128::from(rd).min(i128::from(window.width())));
    let pressure = scale.zip(clipped).map(|((_, c), rho)| i128::from(c) * rho);
    let projected = pressure.zip(region).map(|(p, _)| prob(out * p));
    let mut result=String::from("coord,boundary,u,v,vertex,incoming,axis,neighbor,role,weight,admitted,p,exterior,z,roles,positive_roles,p_minus,p_zero,p_plus,p_out,rho,pressure,p_out_pressure,hinge_admissible\n");
    let opt = |x: Option<i128>| x.map(|v| v.to_string()).unwrap_or_default();
    let incoming = incoming.map(|x| format!("{x:?}")).unwrap_or_default();
    let outgoing = region.map(|_| prob(out).to_string()).unwrap_or_default();
    let projection = projected.map(|p| p.to_string()).unwrap_or_default();
    for r in &pool {
        let neighbour = v.step(r.axis);
        let p = prob(i128::from(r.weight) * i128::from(admitted(r)));
        writeln!(result,"{coord},{b},{},{},{:04b},{incoming},{:?},{:04b},{},{},{},{p},{},{z},{support},{positive},{neg},{zero},{pos},{outgoing},{},{},{projection},{}",
            window.start(),window.end(),v.bits(),r.axis,neighbour.bits(),r.tag,r.weight,u8::from(admitted(r)),
            opt(exterior(r).map(i128::from)),opt(clipped),opt(pressure),adm.adm_hinge
        ).map_err(|_|"report error")?;
    }
    Ok(result)
}
pub fn run(src: &str) -> Result<(), String> {
    print!("{}", evaluate(src)?);
    Ok(())
}
