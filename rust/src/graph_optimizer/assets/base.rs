//! What the graph needs from an asset: its state and action spaces, the actions each node
//! offers, where they lead, and what they cost.

use std::borrow::Cow;
use std::path::Path;
use std::process::Command;

use sha2::{Digest, Sha256};

/// The checkout's HEAD, found by walking up from this crate's directory; `default` when there
/// is none.
pub fn resolve_bruce_git_commit(default: &str) -> String {
    let mut path = Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf();
    for _ in 0..8 {
        if path.join(".git").is_dir() {
            let output = Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&path)
                .output();
            return match output {
                Ok(output) if output.status.success() && !output.stdout.trim_ascii().is_empty() => {
                    String::from_utf8_lossy(output.stdout.trim_ascii()).into_owned()
                }
                _ => default.to_string(),
            };
        }
        if !path.pop() {
            break;
        }
    }
    default.to_string()
}

pub trait State: Clone + PartialEq + std::fmt::Display {
    /// Position in the asset's `state_space`; matches the transition matrix column. -1 if not
    /// in the space.
    fn index(&self) -> i64;
}

pub trait Action: Clone + PartialEq + std::fmt::Display {
    /// Position in the asset's `action_space`; matches the transition matrix row.
    fn index(&self) -> usize;
}

/// horizon: number of optimization steps. elec_price_mwh: electricity price forecast per step,
/// in currency units per MWh. bid_min_price_mwh / bid_max_price_mwh: the bid's price domain.
pub trait Params: Clone {
    fn horizon(&self) -> usize;
    fn elec_price_mwh(&self) -> &[f64];
    fn bid_min_price_mwh(&self) -> f64;
    fn bid_max_price_mwh(&self) -> f64;
    /// Reject bid-time changes that would require rebuilding the graph.
    fn validate_bid_params_update(&self, _updated: &Self) -> Result<(), String> {
        Ok(())
    }
}

/// What the graph reads from an asset's `edge_terms`.
pub trait EdgeTerms {
    fn elec_used_kwh(&self) -> f64;
}

/// The parameters a transition matrix depends on, which name its cache file.
pub trait TransitionMatrixParams {
    /// `json.dumps(model_dump(), sort_keys=True, separators=(",", ":"))`.
    fn sorted_compact_json(&self) -> String;

    fn hash(&self) -> String {
        let digest = Sha256::digest(self.sorted_compact_json().as_bytes());
        digest.iter().take(4).map(|b| format!("{b:02x}")).collect()
    }

    fn cache_filename(&self, asset_name: &str) -> String {
        format!("{asset_name}_{}.successors.matrix.npz", self.hash())
    }
}

pub trait Model {
    type S: State;
    type A: Action;
    fn next_state(&self, state: &Self::S, action: &Self::A, transition_variant: usize) -> Self::S;
}

pub trait Asset {
    type S: State;
    type A: Action;
    type P: Params;
    type Terms: EdgeTerms;
    type MatrixParams: TransitionMatrixParams;

    fn name(&self) -> &str;
    fn params(&self) -> &Self::P;
    fn state_space(&self) -> &[Self::S];
    fn action_space(&self) -> &[Self::A];

    fn get_modes(&self) -> Vec<i32> {
        vec![0]
    }

    fn initial_mode(&self) -> i32 {
        self.get_modes()[0]
    }

    /// House deficit levels: a node dimension like modes, kept out of the state and the
    /// transition matrix.
    fn get_deficit_levels_kwh(&self) -> Vec<f64> {
        vec![0.0]
    }

    fn initial_deficit_index(&self) -> usize {
        0
    }

    /// Deficit level indices the transition leads to and their weights, which sum to 1.
    fn deficit_successors(
        &self,
        _state: &Self::S,
        deficit_index: usize,
        _action: &Self::A,
        _time_step: usize,
    ) -> Vec<(usize, f64)> {
        vec![(deficit_index, 1.0)]
    }

    /// The edge cost that depends on the deficit, added to the edge's cost.
    fn deficit_cost(&self, _state: &Self::S, _deficit_index: usize, _action: &Self::A, _time_step: usize) -> f64 {
        0.0
    }

    fn get_available_actions(
        &self,
        state: &Self::S,
        time_step: usize,
        mode: i32,
        deficit: usize,
    ) -> Cow<'_, [(Self::A, i32)]>;

    fn next_state(&self, state: &Self::S, action: &Self::A, transition_variant: usize) -> Self::S;

    fn transition_matrix_variant_count(&self) -> usize {
        1
    }

    fn action_uses_transition_variants(&self, _action: &Self::A) -> bool {
        false
    }

    fn transition_variant(&self, _state: &Self::S, _action: &Self::A, _time_step: usize) -> usize {
        0
    }

    fn closest_state(&self, state: &Self::S, _from_state: Option<&Self::S>, _action: Option<&Self::A>) -> Self::S {
        crate::py::min_by_key(self.state_space(), |candidate| self.state_distance(state, candidate))
            .unwrap()
            .clone()
    }

    /// Grid states the transition leads to and their weights, which sum to 1.
    fn successors(&self, state: &Self::S, action: &Self::A, transition_variant: usize) -> Vec<(Self::S, f64)> {
        let predicted = self.next_state(state, action, transition_variant);
        vec![(self.closest_state(&predicted, Some(state), Some(action)), 1.0)]
    }

    /// The quantity the successor weights preserve, or None to follow the heaviest successor.
    fn rollout_quantity(&self, _state: &Self::S) -> Option<f64> {
        None
    }

    fn state_distance(&self, state1: &Self::S, state2: &Self::S) -> f64;

    fn cost(
        &self,
        state: &Self::S,
        next_state: &Self::S,
        action: &Self::A,
        time_step: usize,
        mode: i32,
        deficit: usize,
    ) -> f64;

    /// The asset's cost terms for an edge that do not depend on the successor state.
    fn edge_terms(&self, state: &Self::S, action: &Self::A, time_step: usize, mode: i32, deficit: usize)
        -> Self::Terms;

    /// The edge cost to `next_state`, given the `edge_terms` of the same state and action.
    fn cost_to_successor(
        &self,
        terms: &Self::Terms,
        state: &Self::S,
        next_state: &Self::S,
        action: &Self::A,
        time_step: usize,
    ) -> f64;

    fn elec_used_kwh(&self, state: &Self::S, action: &Self::A, time_step: usize) -> f64;

    fn initial_state(&self) -> Self::S;

    fn transition_matrix_params(&self) -> Self::MatrixParams;

    fn update_params(&mut self, params: Self::P);

    fn allow_transition(&self, _state: &Self::S, _next_state: &Self::S, _action: &Self::A, _time_step: usize) -> bool {
        true
    }

    fn terminal_node_cost(&self, _state: &Self::S) -> f64 {
        0.0
    }

    /// Cost of the deficit left at the end of the horizon, added to the terminal node cost.
    fn terminal_deficit_cost(&self, _deficit_index: usize) -> f64 {
        0.0
    }
}
