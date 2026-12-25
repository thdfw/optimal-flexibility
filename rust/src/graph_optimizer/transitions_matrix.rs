//! For every available (state, action) pair, the grid states it leads to and their weights,
//! from the model of the system dynamics (`Asset::successors`), cached as an `.npz` file.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::Instant;

use crate::graph_optimizer::assets::base::{Action, Asset, State, TransitionMatrixParams};
use crate::graph_optimizer::settings::{config_dir, get_logger};

static LOAD_ENV: Once = Once::new();

/// Variables from the repo's `.env`, for those not already set.
fn load_env_file() {
    LOAD_ENV.call_once(|| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.env");
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || !line.contains('=') {
                continue;
            }
            let (key, val) = line.split_once('=').unwrap();
            let key = key.trim();
            let val = val.trim().trim_matches('"').trim_matches('\'');
            if !key.is_empty() && std::env::var_os(key).is_none() {
                std::env::set_var(key, val);
            }
        }
    });
}

/// Successor state indices and weights, indexed `[action, state(, variant), k]`, row-major.
/// Entries past an entry's own number of successors have weight 0.
pub struct TransitionMatrix {
    pub next_state_index: Vec<i32>,
    pub next_state_weight: Vec<f32>,
    /// The shape of both arrays, ending in the successor axis `k`.
    pub shape: Vec<usize>,
}

impl TransitionMatrix {
    pub fn successors(&self, action_index: usize, state_index: usize, variant: usize) -> Vec<(usize, f64)> {
        let k = *self.shape.last().unwrap();
        let entry = if self.shape.len() == 3 {
            action_index * self.shape[1] + state_index
        } else {
            (action_index * self.shape[1] + state_index) * self.shape[2] + variant
        };
        let start = entry * k;
        self.next_state_index[start..start + k]
            .iter()
            .zip(&self.next_state_weight[start..start + k])
            .filter(|(_, &w)| w > 0.0)
            .map(|(&i, &w)| (i as usize, w as f64))
            .collect()
    }
}

fn transition_matrix_path<T: Asset>(asset: &T) -> PathBuf {
    config_dir().join(asset.transition_matrix_params().cache_filename(asset.name()))
}

/// Shape without the trailing successor axis.
fn expected_matrix_shape<T: Asset>(asset: &T) -> Vec<usize> {
    let n_actions = asset.action_space().len();
    let n_states = asset.state_space().len();
    let n_variants = asset.transition_matrix_variant_count();
    if n_variants <= 1 {
        vec![n_actions, n_states]
    } else {
        vec![n_actions, n_states, n_variants]
    }
}

fn shape_string(shape: &[usize]) -> String {
    match shape {
        [one] => format!("({one},)"),
        _ => format!(
            "({})",
            shape.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")
        ),
    }
}

pub fn build_transition_matrix<T: Asset>(asset: &T) -> Result<TransitionMatrix, String> {
    let logger = get_logger("transitions");
    let shape = expected_matrix_shape(asset);
    let path = transition_matrix_path(asset);
    logger.info(&format!(
        "Building transition matrix with shape: {}, will save to {}",
        shape_string(&shape),
        path.display()
    ));
    let n_variants = asset.transition_matrix_variant_count();
    let mut entries: HashMap<Vec<usize>, Vec<(usize, f64)>> = HashMap::new();
    for action in asset.action_space() {
        let st = Instant::now();
        logger.info(&format!("Computing all transitions for action: {action}"));
        let action_i = action.index();
        let variant_range = if asset.action_uses_transition_variants(action) {
            n_variants
        } else {
            1
        };
        for variant in 0..variant_range {
            for state in asset.state_space() {
                let successors: Vec<(usize, f64)> = asset
                    .successors(state, action, variant)
                    .into_iter()
                    .map(|(successor, weight)| (successor.index() as usize, weight))
                    .collect();
                let key = if shape.len() == 2 {
                    vec![action_i, state.index() as usize]
                } else {
                    vec![action_i, state.index() as usize, variant]
                };
                entries.insert(key, successors);
            }
        }
        if shape.len() == 3 && !asset.action_uses_transition_variants(action) {
            for state in asset.state_space() {
                let base = entries[&vec![action_i, state.index() as usize, 0]].clone();
                for variant in 1..n_variants {
                    entries.insert(vec![action_i, state.index() as usize, variant], base.clone());
                }
            }
        }
        logger.info(&format!(
            "Done in {} seconds",
            crate::numerics::py_round(st.elapsed().as_secs_f64())
        ));
    }

    let k = entries.values().map(Vec::len).max().unwrap_or(0);
    let cells: usize = shape.iter().product();
    let mut indices = vec![0i32; cells * k];
    let mut weights = vec![0f32; cells * k];
    for (key, successors) in &entries {
        let flat = key.iter().zip(&shape).fold(0, |acc, (i, n)| acc * n + i);
        for (j, &(index, weight)) in successors.iter().enumerate() {
            indices[flat * k + j] = index as i32;
            weights[flat * k + j] = weight as f32;
        }
    }

    let mut full_shape = shape.clone();
    full_shape.push(k);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    save_npz(&path, &full_shape, &indices, &weights).map_err(|e| e.to_string())?;
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    logger.info(&format!(
        "Saved transition matrix to {} ({:.1} MB)",
        path.display(),
        size as f64 / 1e6
    ));
    Ok(TransitionMatrix {
        next_state_index: indices,
        next_state_weight: weights,
        shape: full_shape,
    })
}

/// Load or build the transition matrix: successor `state.index` values and their weights.
pub fn get_transition_matrix<T: Asset>(asset: &T) -> Result<TransitionMatrix, String> {
    load_env_file();
    let logger = get_logger("transitions");
    let path = transition_matrix_path(asset);
    let expected_shape = expected_matrix_shape(asset);

    if path.exists() {
        let loaded = load_npz(&path).and_then(|matrix| {
            if matrix.shape[..matrix.shape.len() - 1] != expected_shape[..] {
                return Err(format!(
                    "Transition matrix shape {} != expected {} + (k,)",
                    shape_string(&matrix.shape),
                    shape_string(&expected_shape)
                ));
            }
            Ok(matrix)
        });
        match loaded {
            Ok(matrix) => {
                logger.info(&format!("Loading transition matrix from {}", path.display()));
                return Ok(matrix);
            }
            Err(exc) => logger.warning(&format!("Could not load transition matrix ({exc}); rebuilding")),
        }
    }

    let can_compute = std::env::var("CAN_COMPUTE_TRANSITION_MATRICES").unwrap_or_else(|_| "false".into());
    if can_compute.trim().to_lowercase() != "true" {
        return Err(format!(
            "No cached transition matrix at {}; set CAN_COMPUTE_TRANSITION_MATRICES=true to build it.",
            path.display()
        ));
    }
    build_transition_matrix(asset)
}

/// One `.npy` array: its dtype descriptor, its shape, and its little-endian bytes.
struct NpyArray {
    descr: String,
    shape: Vec<usize>,
    data: Vec<u8>,
}

fn parse_npy(bytes: &[u8]) -> Result<NpyArray, String> {
    if bytes.len() < 10 || &bytes[..6] != b"\x93NUMPY" {
        return Err("not an npy array".into());
    }
    let (header_len, offset) = match bytes[6] {
        1 => (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10),
        _ => (
            u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize,
            12,
        ),
    };
    let header = std::str::from_utf8(&bytes[offset..offset + header_len]).map_err(|e| e.to_string())?;
    let field = |name: &str| -> Result<&str, String> {
        let at = header
            .find(&format!("'{name}':"))
            .ok_or(format!("npy header lacks {name}"))?;
        Ok(header[at + name.len() + 3..].trim_start())
    };
    let descr = field("descr")?;
    let descr = descr[1..descr[1..].find('\'').ok_or("bad descr")? + 1].to_string();
    if field("fortran_order")?.starts_with("True") {
        return Err("fortran-ordered npy arrays are not read".into());
    }
    let shape = field("shape")?;
    let shape = &shape[1..shape.find(')').ok_or("bad shape")?];
    let shape: Vec<usize> = shape
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<usize>().map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    Ok(NpyArray {
        descr,
        shape,
        data: bytes[offset + header_len..].to_vec(),
    })
}

fn npz_member(archive: &mut zip::ZipArchive<File>, name: &str) -> Result<NpyArray, String> {
    let mut member = archive
        .by_name(&format!("{name}.npy"))
        .map_err(|e| format!("'{name}' ({e})"))?;
    let mut bytes = Vec::new();
    member.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    parse_npy(&bytes)
}

fn as_i32(array: &NpyArray) -> Result<Vec<i32>, String> {
    match array.descr.as_str() {
        "<i4" => Ok(array
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| i32::from_le_bytes(*c))
            .collect()),
        "<i8" => Ok(array
            .data
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| i64::from_le_bytes(*c) as i32)
            .collect()),
        other => Err(format!("next_state_index dtype {other} is not read")),
    }
}

fn as_f32(array: &NpyArray) -> Result<Vec<f32>, String> {
    match array.descr.as_str() {
        "<f4" => Ok(array
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect()),
        "<f8" => Ok(array
            .data
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| f64::from_le_bytes(*c) as f32)
            .collect()),
        other => Err(format!("next_state_weight dtype {other} is not read")),
    }
}

fn load_npz(path: &Path) -> Result<TransitionMatrix, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let indices = npz_member(&mut archive, "next_state_index")?;
    let weights = npz_member(&mut archive, "next_state_weight")?;
    if indices.shape != weights.shape {
        return Err(format!(
            "Transition matrix shape {} != weights {}",
            shape_string(&indices.shape),
            shape_string(&weights.shape)
        ));
    }
    Ok(TransitionMatrix {
        next_state_index: as_i32(&indices)?,
        next_state_weight: as_f32(&weights)?,
        shape: indices.shape,
    })
}

fn npy_bytes(descr: &str, shape: &[usize], data: &[u8]) -> Vec<u8> {
    let mut header = format!(
        "{{'descr': '{descr}', 'fortran_order': False, 'shape': {}, }}",
        shape_string(shape)
    );
    let unpadded = 10 + header.len() + 1;
    header.push_str(&" ".repeat((64 - unpadded % 64) % 64));
    header.push('\n');
    let mut out = b"\x93NUMPY\x01\x00".to_vec();
    out.extend((header.len() as u16).to_le_bytes());
    out.extend(header.as_bytes());
    out.extend(data);
    out
}

fn save_npz(path: &Path, shape: &[usize], indices: &[i32], weights: &[f32]) -> std::io::Result<()> {
    let mut writer = zip::ZipWriter::new(File::create(path)?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let index_bytes: Vec<u8> = indices.iter().flat_map(|v| v.to_le_bytes()).collect();
    let weight_bytes: Vec<u8> = weights.iter().flat_map(|v| v.to_le_bytes()).collect();
    writer.start_file("next_state_index.npy", options)?;
    writer.write_all(&npy_bytes("<i4", shape, &index_bytes))?;
    writer.start_file("next_state_weight.npy", options)?;
    writer.write_all(&npy_bytes("<f4", shape, &weight_bytes))?;
    writer.finish()?;
    Ok(())
}
