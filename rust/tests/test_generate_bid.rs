//! generate_bid: the bid curve descends from the market ceiling.
//!
//! A half-charged store on a cold day, so buying is worth it below some price and not above
//! it: the curve has at least two segments. Needs the cached transition matrix for the
//! default geometry (CAN_COMPUTE_TRANSITION_MATRICES=true builds it once).

use std::sync::LazyLock;

use bruce::graph_optimizer::assets::heat_pump_water_tank::{HeatPumpWaterTankAsset, HeatPumpWaterTankParams};
use bruce::graph_optimizer::graph::PriceQuantityPair;
use bruce::graph_optimizer::Graph;

const HORIZON: usize = 12;
const LMP: [f64; HORIZON] = [
    28.14, 28.53, 46.38, 44.84, 44.8, 32.94, 39.68, 32.07, 30.07, 27.95, 29.87, 35.63,
];
const DIST: [f64; HORIZON] = [
    50.13, 50.13, 487.63, 487.63, 487.63, 487.63, 487.63, 54.98, 54.98, 54.98, 54.98, 487.63,
];

/// The `graph` fixture and the `pq_pairs` fixture, which bids on it.
static GRAPH_AND_PQ_PAIRS: LazyLock<(Graph<HeatPumpWaterTankAsset>, Vec<PriceQuantityPair>)> = LazyLock::new(|| {
    let mut params = HeatPumpWaterTankParams::new(
        1762009200,
        "d1.isone.ver.keene.test".into(),
        LMP.iter().zip(DIST).map(|(lmp, dist)| lmp + dist).collect(),
        vec![120.0; HORIZON],
        vec![6.0; HORIZON],
        vec![20.0; HORIZON],
    );
    params.horizon = HORIZON;
    params.initial_top_temp = 130.0;
    params.initial_middle_temp = 120.0;
    params.initial_bottom_temp = 110.0;
    params.initial_thermocline1 = 3;
    params.initial_thermocline2 = 6;
    let mut g = Graph::new(HeatPumpWaterTankAsset::new(params.validated().unwrap())).unwrap();
    g.find_shortest_path();
    g.trim_graph_for_waiting();
    let forecast_price_mwh = g.asset.params.elec_price_mwh[0];
    let pq_pairs = g.generate_bid(forecast_price_mwh, None).unwrap();
    (g, pq_pairs)
});

fn graph() -> &'static Graph<HeatPumpWaterTankAsset> {
    &GRAPH_AND_PQ_PAIRS.0
}

fn pq_pairs() -> &'static [PriceQuantityPair] {
    &GRAPH_AND_PQ_PAIRS.1
}

#[test]
fn test_first_pair_is_at_the_price_ceiling() {
    assert_eq!(pq_pairs()[0].price_mwh, graph().asset.params.bid_max_price_mwh);
}

#[test]
fn test_curve_has_more_than_one_segment() {
    assert!(pq_pairs().len() > 1);
}

#[test]
fn test_prices_strictly_descend_and_quantities_do_not_decrease() {
    let prices: Vec<f64> = pq_pairs().iter().map(|p| p.price_mwh).collect();
    let quantities: Vec<f64> = pq_pairs().iter().map(|p| p.quantity_kwh).collect();
    let mut descending = prices.clone();
    descending.sort_by(|a, b| b.partial_cmp(a).unwrap());
    assert_eq!(prices, descending);
    let mut unique = prices.clone();
    unique.dedup();
    assert_eq!(unique.len(), prices.len());
    let mut ascending = quantities.clone();
    ascending.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(quantities, ascending);
}

#[test]
fn test_adjacent_quantities_differ() {
    for pair in pq_pairs().windows(2) {
        assert!((pair[1].quantity_kwh - pair[0].quantity_kwh).abs() > 0.01);
    }
}
