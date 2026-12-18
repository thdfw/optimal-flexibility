//! `bruce recommend <request.json> <out.json>`: one recommendation, with the phase timings. `-`
//! for either path is stdin or stdout, as `src/bruce/rust.py` calls it.
//! `bruce successors <request.json> <action_index> <out.json>`: one action's successors over
//! every state, timed, as `[[[state_index, weight], ...], ...]`.
//!
//! A failure is the last line of stderr, after `bruce error: `.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

use bruce::graph_optimizer::assets::base::Asset;
use bruce::graph_optimizer::assets::heat_pump_water_tank::HeatPumpWaterTankAsset;
use bruce::graph_optimizer::settings::Logger;
use bruce::sema::base::SemaType;
use bruce::service::{flo_params_from_bytes, params_from_request, recommend_timed};
use bruce::source_hash::source_hash;

fn read(path: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let result = match path {
        "-" => std::io::stdin().read_to_end(&mut bytes).map(|_| bytes),
        _ => std::fs::read(path),
    };
    result.map_err(|e| format!("{path}: {e}"))
}

fn write(path: &str, bytes: &[u8]) -> Result<(), String> {
    let result = match path {
        "-" => std::io::stdout().write_all(bytes),
        _ => std::fs::write(path, bytes),
    };
    result.map_err(|e| format!("{path}: {e}"))
}

/// Refuses to run when the sources have changed since this binary was built.
fn check_up_to_date() -> Result<(), String> {
    let crate_dir = env!("CARGO_MANIFEST_DIR");
    match source_hash(Path::new(crate_dir)) {
        Ok(hash) if hash == env!("BRUCE_SOURCE_HASH") => Ok(()),
        _ => Err(format!(
            "the Rust bruce does not match its source; run `cargo build --release` in {crate_dir}"
        )),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    check_up_to_date()?;
    match args {
        [cmd, request, out] if cmd == "recommend" => {
            let flo = flo_params_from_bytes(&read(request)?)?;
            let start = Instant::now();
            let (recommendation, phase_seconds) = recommend_timed(flo)?;
            let total = start.elapsed().as_secs_f64();
            let logger = Logger::root();
            for (label, seconds) in phase_seconds {
                logger.info(&format!("phase {label}: {seconds:.3} seconds"));
            }
            logger.info(&format!("recommend total {total:.3} seconds"));
            write(out, &recommendation.to_bytes())
        }
        [cmd, request, action_index, out] if cmd == "successors" => {
            let flo = flo_params_from_bytes(&read(request)?)?;
            let asset = HeatPumpWaterTankAsset::new(params_from_request(&flo, None, None)?);
            let action_index: usize = action_index.parse().map_err(|e| format!("action index: {e}"))?;
            let action = asset.action_space()[action_index].clone();
            let start = Instant::now();
            let landings: Vec<Vec<(i64, f64)>> = asset
                .state_space()
                .iter()
                .map(|state| asset.successors(state, &action, 0).into_iter().map(|(s, w)| (s.index, w)).collect())
                .collect();
            let elapsed = start.elapsed().as_secs_f64();
            println!(
                "action {} heat {} kWh: successors over {} states in {elapsed:.3} seconds",
                action.index,
                bruce::py::float_repr(action.heat_to_store_kwh),
                asset.state_space().len()
            );
            std::fs::write(out, serde_json::to_vec(&landings).unwrap()).map_err(|e| e.to_string())
        }
        _ => Err("usage: bruce recommend <request.json> <out.json> | bruce successors <request.json> <action_index> <out.json>".into()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("bruce error: {e}");
        std::process::exit(1);
    }
}
