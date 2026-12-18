//! Emit a detached proposal's node projection. This never submits live work.
use ao_tiny::topology::{compile, compile_fractal, Node};

fn main() -> std::process::ExitCode {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let (fractal, path) = match args.as_slice() {
        [file] if file != "--fractal" => (false, file),
        [flag, file] if flag == "--fractal" => (true, file),
        _ => {
            eprintln!("usage: proposal [--fractal] file.ao");
            return std::process::ExitCode::from(2);
        }
    };
    let src = match std::fs::read_to_string(path) {
        Ok(src) => src,
        Err(error) => {
            eprintln!("{path:?}: {error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let nodes = if fractal {
        compile_fractal(&src).map(|p| p.nodes)
    } else {
        compile(&src).map(|p| p.topology.nodes)
    }
    .unwrap_or_else(|error| {
        eprintln!("line {}: {}", error.line, error.reason);
        std::process::exit(2);
    });
    let rows = nodes.iter().map(project).collect::<Vec<_>>();
    println!("[{}]", rows.join(","));
    std::process::ExitCode::SUCCESS
}

// Fixed keys and numeric fields only. Do not pass untrusted text into this projection.
fn project(node: &Node) -> String {
    use Node::*;
    match node {
        Input => String::from(r#"["input"]"#),
        Counts {
            a,
            b,
            c,
            enclosure,
            yro,
        } => format!(r#"["counts",{a},{b},{c},{enclosure},{yro}]"#),
        Support {
            p,
            q,
            enclosure,
            yro,
        } => format!(r#"["support",{p},{q},{enclosure},{yro}]"#),
        Inner {
            source,
            target,
            root,
        } => format!(r#"["inner",{source},{target},{root}]"#),
        Repeat { template, count } => format!(r#"["repeat",{template},{count}]"#),
        Ring { repeat, gates } => format!(r#"["ring",{repeat},{gates}]"#),
        Enclosure { root, width } => format!(r#"["enclosure",{root},{width}]"#),
        Fusion { inputs } => format!(r#"["fusion",{inputs:?}]"#),
        Cut { sides } => format!(r#"["cut",{sides:?}]"#),
        Chain { links } => format!(
            r#"["chain",[{}]]"#,
            links
                .iter()
                .map(|(l, r, d)| format!("[{l},{r},{d}]"))
                .collect::<Vec<_>>()
                .join(",")
        ),
        Bath { interfaces } => format!(
            r#"["bath",[{}]]"#,
            interfaces
                .iter()
                .map(|(l, r)| format!("[{l},{r}]"))
                .collect::<Vec<_>>()
                .join(",")
        ),
        Union { regions } => format!(r#"["union",{regions:?}]"#),
    }
}
