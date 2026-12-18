//! The time-expanded graph: a node per (time step, deficit level, mode, state), an edge per
//! offered action, solved backward for the cheapest path, then read for a bid.

use std::collections::HashMap;
use std::fmt;
use std::time::Instant;

use crate::graph_optimizer::assets::base::{Action, Asset, EdgeTerms, Params, State};
use crate::graph_optimizer::settings::{get_logger, Logger};
use crate::graph_optimizer::transitions_matrix::{get_transition_matrix, TransitionMatrix};
use crate::numerics::python_sum;
use crate::py;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PriceQuantityPair {
    pub price_mwh: f64,
    pub quantity_kwh: f64,
}

/// A node's place: its time step and its position in that step's layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    pub time_step: usize,
    pub i: usize,
}

/// A node's `(state.index, mode, deficit)`, unique within its time step.
pub type NodeKey = (i64, i32, usize);

/// An edge's position in `Graph::edge_list`.
pub type EdgeId = usize;

pub struct Node<S> {
    pub state: S,
    pub time_step: usize,
    pub mode: i32,
    /// Position in the asset's `get_deficit_levels_kwh`.
    pub deficit: usize,
    pub pathcost: f64,
    pub best_edge: Option<EdgeId>,
}

impl<S: State> Node<S> {
    pub fn new(state: S, time_step: usize, mode: i32, deficit: usize) -> Self {
        Self {
            state,
            time_step,
            mode,
            deficit,
            pathcost: 1e9,
            best_edge: None,
        }
    }
}

impl<S: State> fmt::Display for Node<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}|{}", self.time_step, self.mode)?;
        if self.deficit != 0 {
            write!(f, "|D{}", self.deficit)?;
        }
        write!(f, "]{}", self.state)
    }
}

/// A transition to one or more heads; `cost` is the weighted cost over the heads.
pub struct Edge<A> {
    pub tail: NodeId,
    pub heads: Vec<NodeId>,
    pub weights: Vec<f64>,
    pub cost: f64,
    pub action: A,
    pub elec_used_kwh: f64,
}

impl<A> Edge<A> {
    pub fn head_pathcost<S>(&self, nodes: &[Vec<Node<S>>]) -> f64 {
        python_sum(
            self.heads
                .iter()
                .zip(&self.weights)
                .map(|(head, w)| w * nodes[head.time_step][head.i].pathcost),
        )
    }

    pub fn value<S>(&self, nodes: &[Vec<Node<S>>]) -> f64 {
        self.cost + self.head_pathcost(nodes)
    }
}

pub struct Graph<T: Asset> {
    logger: Logger,
    pub asset: T,
    #[allow(non_snake_case)]
    pub N: usize,
    pub initial_node: Option<NodeId>,
    transition_matrix: Option<TransitionMatrix>,
    /// Each time step's layer of nodes. After `trim_graph_for_waiting`, only the layers the
    /// bid edges reach.
    pub nodes: Vec<Vec<Node<T::S>>>,
    /// Each time step's nodes by `(state.index, mode, deficit)`; `None` once trimmed.
    pub nodes_by: Option<Vec<HashMap<NodeKey, NodeId>>>,
    pub bid_nodes: Vec<NodeId>,
    /// Every edge; `edges` and `bid_edges` hold positions in it.
    pub edge_list: Vec<Edge<T::A>>,
    /// Each node's edges, by time step and position in the layer, for every step before `N`;
    /// `None` once trimmed.
    pub edges: Option<Vec<Vec<Vec<EdgeId>>>>,
    pub bid_edges: HashMap<NodeId, Vec<EdgeId>>,
    /// Each phase `_time_and_log` timed, with its unrounded seconds.
    pub phase_seconds: Vec<(String, f64)>,
}

impl<T: Asset> Graph<T> {
    pub fn new(asset: T) -> Result<Self, String> {
        let n = asset.params().horizon();
        let mut graph = Self {
            logger: get_logger("graph"),
            asset,
            N: n,
            initial_node: None,
            transition_matrix: None,
            nodes: Vec::new(),
            nodes_by: None,
            bid_nodes: Vec::new(),
            edge_list: Vec::new(),
            edges: None,
            bid_edges: HashMap::new(),
            phase_seconds: Vec::new(),
        };
        let start = Instant::now();
        graph.load_transitions()?;
        graph.time_and_log(start, "Loaded transition matrix");
        let start = Instant::now();
        graph.create_nodes();
        graph.time_and_log(start, "Created nodes");
        let start = Instant::now();
        graph.create_edges();
        graph.time_and_log(start, "Created edges");
        Ok(graph)
    }

    fn time_and_log(&mut self, start: Instant, label: &str) {
        let seconds = start.elapsed().as_secs_f64();
        let elapsed = py::round_ndigits(seconds, 1);
        self.logger
            .info(&format!("{label} in {} seconds", py::float_repr(elapsed)));
        self.phase_seconds.push((label.to_string(), seconds));
    }

    pub fn load_transitions(&mut self) -> Result<(), String> {
        self.transition_matrix = Some(get_transition_matrix(&self.asset)?);
        Ok(())
    }

    pub fn node(&self, id: NodeId) -> &Node<T::S> {
        &self.nodes[id.time_step][id.i]
    }

    pub fn edge(&self, id: EdgeId) -> &Edge<T::A> {
        &self.edge_list[id]
    }

    /// For every time step, create a layer of nodes for each (state, mode, deficit) triple.
    pub fn create_nodes(&mut self) {
        let modes = self.asset.get_modes();
        let deficits = 0..self.asset.get_deficit_levels_kwh().len();
        self.nodes = Vec::with_capacity(self.N + 1);
        let mut nodes_by = Vec::with_capacity(self.N + 1);
        for time_step in 0..=self.N {
            let mut layer = Vec::new();
            let mut by_index = HashMap::new();
            for deficit in deficits.clone() {
                for &mode in &modes {
                    for state in self.asset.state_space() {
                        by_index.insert(
                            (state.index(), mode, deficit),
                            NodeId {
                                time_step,
                                i: layer.len(),
                            },
                        );
                        layer.push(Node::new(state.clone(), time_step, mode, deficit));
                    }
                }
            }
            self.nodes.push(layer);
            nodes_by.push(by_index);
        }
        self.nodes_by = Some(nodes_by);

        let asset = &self.asset;
        for node in &mut self.nodes[self.N] {
            node.pathcost = asset.terminal_node_cost(&node.state) + asset.terminal_deficit_cost(node.deficit);
        }

        self.bid_nodes = (0..self.nodes[0].len()).map(|i| NodeId { time_step: 0, i }).collect();
    }

    /// Create edges for each available (node, action) pair with the corresponding cost.
    pub fn create_edges(&mut self) {
        let asset = &self.asset;
        let matrix = self
            .transition_matrix
            .as_ref()
            .expect("load_transitions runs before create_edges");
        let nodes_by = self.nodes_by.as_ref().expect("create_nodes runs before create_edges");
        let mut edge_list = Vec::new();
        let mut edges: Vec<Vec<Vec<EdgeId>>> = Vec::with_capacity(self.N);
        let mut bid_edges: HashMap<NodeId, Vec<EdgeId>> = HashMap::new();

        for time_step in 0..self.N {
            let mut layer_edges = Vec::with_capacity(self.nodes[time_step].len());
            for (i, node) in self.nodes[time_step].iter().enumerate() {
                let tail = NodeId { time_step, i };
                let mut node_edges = Vec::new();

                let available_actions = asset.get_available_actions(&node.state, time_step, node.mode, node.deficit);
                for (action, next_mode) in available_actions.iter() {
                    let variant = asset.transition_variant(&node.state, action, time_step);
                    let successors = matrix.successors(action.index(), node.state.index() as usize, variant);
                    let next_states: Vec<&T::S> = successors
                        .iter()
                        .map(|&(index, _)| &asset.state_space()[index])
                        .collect();
                    if !next_states
                        .iter()
                        .all(|next_state| asset.allow_transition(&node.state, next_state, action, time_step))
                    {
                        continue;
                    }
                    let deficit_successors = asset.deficit_successors(&node.state, node.deficit, action, time_step);
                    let next_layer = &nodes_by[time_step + 1];
                    let head_count = successors.len() * deficit_successors.len();
                    let mut heads: Vec<NodeId> = Vec::with_capacity(head_count);
                    let mut weights: Vec<f64> = Vec::with_capacity(head_count);
                    for &(index, weight) in successors.iter() {
                        for &(deficit, deficit_weight) in &deficit_successors {
                            heads.push(next_layer[&(index as i64, *next_mode, deficit)]);
                            weights.push(weight * deficit_weight);
                        }
                    }
                    let terms = asset.edge_terms(&node.state, action, time_step, node.mode, node.deficit);
                    let mut cost = python_sum(next_states.iter().zip(successors.iter()).map(
                        |(next_state, &(_, weight))| {
                            weight * asset.cost_to_successor(&terms, &node.state, next_state, action, time_step)
                        },
                    ));
                    cost += asset.deficit_cost(&node.state, node.deficit, action, time_step);
                    let edge = Edge {
                        tail,
                        heads,
                        weights,
                        cost,
                        action: action.clone(),
                        elec_used_kwh: terms.elec_used_kwh(),
                    };
                    node_edges.push(edge_list.len());
                    edge_list.push(edge);
                }
                if time_step <= 1 {
                    bid_edges.insert(tail, node_edges.clone());
                }
                layer_edges.push(node_edges);
            }
            edges.push(layer_edges);
        }

        self.edge_list = edge_list;
        self.edges = Some(edges);
        self.bid_edges = bid_edges;
        self.transition_matrix = None;
    }

    pub fn find_shortest_path(&mut self) {
        let start = Instant::now();
        self.find_shortest_path_backward();
        self.time_and_log(start, "Found shortest path");
    }

    /// `_find_shortest_path`: walk backward, keeping each node's edge of least `value`.
    fn find_shortest_path_backward(&mut self) {
        let edges = self.edges.as_ref().expect("the graph is trimmed");
        for time_step in (0..self.N).rev() {
            let (earlier, later) = self.nodes.split_at_mut(time_step + 1);
            let layer = &mut earlier[time_step];
            for (i, node) in layer.iter_mut().enumerate() {
                let node_edges = &edges[time_step][i];
                if node_edges.is_empty() {
                    self.logger.warning(&format!("No edges found for node {node}"));
                    continue;
                }
                let value = |id: &EdgeId| {
                    let edge = &self.edge_list[*id];
                    edge.cost
                        + python_sum(
                            edge.heads
                                .iter()
                                .zip(&edge.weights)
                                .map(|(head, w)| w * later[head.time_step - time_step - 1][head.i].pathcost),
                        )
                };
                let best_edge = *py::min_by_key(node_edges.iter(), |id| value(id)).unwrap();
                node.pathcost = value(&best_edge);
                node.best_edge = Some(best_edge);
            }
        }
    }

    /// The plan from `first_edge` on: each step's edge and the head the plan moves to.
    ///
    /// Each step moves to the head that keeps the plan's `rollout_quantity` closest to the
    /// weighted one, so the plan does not drift from it (or to the heaviest head if the asset
    /// has no such quantity).
    pub fn rollout(&self, first_edge: EdgeId, max_steps: Option<usize>) -> Vec<(EdgeId, NodeId)> {
        let mut steps = Vec::new();
        let mut drift = 0.0;
        let deficit_levels = self.asset.get_deficit_levels_kwh();
        let mut deficit_drift = 0.0;
        let mut edge_id = Some(first_edge);
        while let Some(id) = edge_id {
            if max_steps.is_some_and(|max| steps.len() >= max) {
                break;
            }
            let edge = &self.edge_list[id];
            let quantities: Vec<Option<f64>> = edge
                .heads
                .iter()
                .map(|head| self.asset.rollout_quantity(&self.node(*head).state))
                .collect();
            let known: Vec<f64> = quantities.iter().flatten().copied().collect();
            let mut head = if edge.heads.len() == 1 || known.len() < quantities.len() {
                py::max_by_key(edge.heads.iter().zip(&edge.weights), |(_, w)| **w)
                    .unwrap()
                    .0
                    .to_owned()
            } else {
                let target = python_sum(edge.weights.iter().zip(&known).map(|(w, q)| w * q));
                let (head, q) =
                    py::min_by_key(edge.heads.iter().zip(&known), |(_, q)| (drift + **q - target).abs()).unwrap();
                drift += q - target;
                *head
            };
            if deficit_levels.len() > 1 {
                // Same for the deficit: among the heads with the chosen tank state, keep the
                // deficit level that keeps the plan's deficit closest to the weighted one.
                let level = |head: &NodeId| deficit_levels[self.node(*head).deficit];
                let target_deficit = python_sum(edge.heads.iter().zip(&edge.weights).map(|(h, w)| w * level(h)));
                let state_index = self.node(head).state.index();
                let same_state = edge
                    .heads
                    .iter()
                    .filter(|h| self.node(**h).state.index() == state_index);
                head = *py::min_by_key(same_state, |h| (deficit_drift + level(h) - target_deficit).abs()).unwrap();
                deficit_drift += level(&head) - target_deficit;
            }
            steps.push((id, head));
            edge_id = self.node(head).best_edge;
        }
        steps
    }

    pub fn find_initial_node(&self) -> Result<NodeId, String> {
        let closest = self.asset.closest_state(&self.asset.initial_state(), None, None);
        let mode = self.asset.initial_mode();
        let deficit = self.asset.initial_deficit_index();
        if let Some(nodes_by) = &self.nodes_by {
            if let Some(node) = nodes_by[0].get(&(closest.index(), mode, deficit)) {
                return Ok(*node);
            }
        } else if let Some(node) = self.bid_nodes.iter().find(|id| {
            let node = self.node(**id);
            node.state == closest && node.mode == mode && node.deficit == deficit
        }) {
            return Ok(*node);
        }
        Err(format!(
            "No step-0 node for initial state {closest}, mode {mode} and deficit {deficit}"
        ))
    }

    /// Keep only nodes and edges for the first time step to generate a bid later.
    pub fn trim_graph_for_waiting(&mut self) {
        let start = Instant::now();
        if self.N >= 2 {
            for node in &mut self.nodes[2] {
                node.best_edge = None;
            }
        }
        self.nodes_by = None;
        self.edges = None;
        self.nodes.truncate(3);
        let kept = self.edge_list.partition_point(|edge| edge.tail.time_step <= 1);
        self.edge_list.truncate(kept);
        self.edge_list.shrink_to_fit();
        let elapsed = py::round_ndigits(start.elapsed().as_secs_f64(), 1);
        self.logger
            .info(&format!("Trimmed graph in {} seconds", py::float_repr(elapsed)));
    }

    fn bid_edges_of(&self, initial_node: NodeId) -> Result<&Vec<EdgeId>, String> {
        match self.bid_edges.get(&initial_node) {
            Some(bid_edges) if !bid_edges.is_empty() => Ok(bid_edges),
            _ => Err(format!("No bid edges from initial node {}", self.node(initial_node))),
        }
    }

    /// The hour-0 edge a trial price selects: future path cost, electricity at the trial
    /// price, and the edge's penalties (its cost less electricity at the forecast price).
    fn bid_key(&self, edge: EdgeId, trial_price_kwh: f64, forecast_price_kwh: f64) -> f64 {
        let e = &self.edge_list[edge];
        e.head_pathcost(&self.nodes)
            + e.elec_used_kwh * trial_price_kwh // Cost of elec used at trial price
            + (e.cost - e.elec_used_kwh * forecast_price_kwh) // Cost of penalties
    }

    pub fn generate_bid(
        &mut self,
        forecast_price_mwh: f64,
        updated_params: Option<T::P>,
    ) -> Result<Vec<PriceQuantityPair>, String> {
        if let Some(updated_params) = updated_params {
            self.asset.params().validate_bid_params_update(&updated_params)?;
            self.asset.update_params(updated_params);
        }

        let initial_node = self.find_initial_node()?;
        let bid_edges = self.bid_edges_of(initial_node)?.clone();

        let bid_min = self.asset.params().bid_min_price_mwh() as i64;
        let bid_max = self.asset.params().bid_max_price_mwh() as i64;
        // Walk the price domain from the market ceiling down. The first pair is always at
        // bid_max, so the pairs partition [bid_min, bid_max] into segments: pair i holds for
        // prices in (price_{i+1}, price_i].
        let mut price_range_mwh: Vec<f64> = (bid_min..=bid_max).map(|p| p as f64).collect();
        if !price_range_mwh.contains(&forecast_price_mwh) {
            price_range_mwh.push(forecast_price_mwh);
        }
        price_range_mwh.sort_by(|a, b| b.partial_cmp(a).unwrap());
        let forecast_price_kwh = forecast_price_mwh / 1000.0;

        let mut pq_pairs: Vec<PriceQuantityPair> = Vec::new();
        for trial_price in price_range_mwh {
            let trial_price_kwh = trial_price / 1000.0;
            let best_edge = *py::min_by_key(bid_edges.iter(), |e| {
                self.bid_key(**e, trial_price_kwh, forecast_price_kwh)
            })
            .unwrap();
            let best_quantity = py::max(0.0, self.edge_list[best_edge].elec_used_kwh);
            if pq_pairs
                .last()
                .is_none_or(|last| (best_quantity - last.quantity_kwh).abs() > 0.01)
            {
                pq_pairs.push(PriceQuantityPair {
                    price_mwh: trial_price,
                    quantity_kwh: best_quantity,
                });
            }
        }

        let best_at_forecast = *py::min_by_key(bid_edges.iter(), |e| self.edge_list[**e].value(&self.nodes)).unwrap();
        let value = self.edge_list[best_at_forecast].value(&self.nodes);
        let node = &mut self.nodes[initial_node.time_step][initial_node.i];
        node.pathcost = value;
        node.best_edge = Some(best_at_forecast);
        self.initial_node = Some(initial_node);

        self.logger.info(&format!("Done ({} PQ pairs found).", pq_pairs.len()));
        Ok(pq_pairs)
    }

    /// The best hour-0 edge at clearing price, also set as the initial node's `best_edge`.
    pub fn best_edge_at_price(&mut self, price_mwh: f64) -> Result<EdgeId, String> {
        let initial_node = match self.initial_node {
            Some(node) => node,
            None => {
                let node = self.find_initial_node()?;
                self.initial_node = Some(node);
                node
            }
        };
        let bid_edges = self.bid_edges_of(initial_node)?;

        let forecast_price_mwh = self.asset.params().elec_price_mwh()[0];
        let forecast_price_kwh = forecast_price_mwh / 1000.0;
        let trial_price_kwh = price_mwh / 1000.0;

        let best_edge = *py::min_by_key(bid_edges.iter(), |e| {
            self.bid_key(**e, trial_price_kwh, forecast_price_kwh)
        })
        .unwrap();
        self.nodes[initial_node.time_step][initial_node.i].best_edge = Some(best_edge);
        Ok(best_edge)
    }
}
