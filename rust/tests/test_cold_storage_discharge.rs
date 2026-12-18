//! A tank colder than the return-water line cannot invent a discharge.
//!
//! Water at or below its return temperature gives no heat. Asking the storage for the house
//! load anyway must not be matched to a colder grid state that keeps the top layer and grows
//! the cold bottom, and the heat the water cannot give is unmet load.

mod common;

use std::sync::LazyLock;

use bruce::graph_optimizer::assets::base::Asset;
use bruce::graph_optimizer::assets::heat_pump_water_tank::{
    HeatPumpWaterTankAction, HeatPumpWaterTankAsset, HeatPumpWaterTankParams, HeatPumpWaterTankState,
};
use bruce::numerics::python_sum;
use common::approx;

const HORIZON: usize = 2;

static ASSET: LazyLock<HeatPumpWaterTankAsset> = LazyLock::new(|| {
    let mut params = HeatPumpWaterTankParams::new(
        1795665600,
        "hw1.isone.me.versant.keene.oak".into(),
        vec![100.0; HORIZON],
        vec![96.0; HORIZON],
        vec![4.7; HORIZON],
        vec![23.0; HORIZON],
    );
    params.horizon = HORIZON;
    params.num_layers = 9;
    params.storage_volume_gallons = 120.0;
    params.initial_top_temp = 90.0;
    params.initial_middle_temp = 80.0;
    params.initial_bottom_temp = 70.0;
    params.initial_thermocline1 = 1;
    params.initial_thermocline2 = 6;
    HeatPumpWaterTankAsset::new(params.validated().unwrap())
});

fn state(
    asset: &HeatPumpWaterTankAsset,
    top: f64,
    middle: f64,
    bottom: f64,
    th1: i64,
    th2: i64,
) -> HeatPumpWaterTankState {
    asset
        .state_space
        .iter()
        .find(|state| {
            state.top_temp == top
                && state.middle_temp == middle
                && state.bottom_temp == bottom
                && state.thermocline1 == th1
                && state.thermocline2 == th2
        })
        .unwrap()
        .clone()
}

#[test]
fn test_a_cold_discharge_stays_near_the_heat_the_water_can_give() {
    let asset = &*ASSET;
    let start = state(asset, 90.0, 80.0, 70.0, 1, 6);
    let action = HeatPumpWaterTankAction {
        heat_to_store_kwh: -4.7,
        index: 0,
        house_heat_kwh: None,
    };
    let predicted = asset.next_state(&start, &action, 0);
    let deliverable = asset.deliverable_discharge_kwh(&start, 4.7, 0);

    assert!(deliverable < 0.5);
    assert!(approx(start.energy - predicted.energy, deliverable, None, Some(0.05)));

    let heads = asset.successors(&start, &action, 0);
    let weighted = python_sum(heads.iter().map(|(head, weight)| weight * head.energy));
    assert!(approx(weighted, predicted.energy, None, Some(0.05)));
    assert!(heads.iter().all(|(head, _)| head.energy > start.energy - 1.0));
    // Growing the 70°F bottom while the 90°F cap stays put is how the grid used to shed the load.
    assert!(heads
        .iter()
        .all(|(head, _)| !(head.top_temp == 90.0 && head.thermocline1 == 1 && head.thermocline2 < 4)));
}

/// Both heads carry the full undeliverable charge, so the weighted edge cost does too.
#[test]
fn test_the_heat_cold_water_cannot_give_is_unmet_load_on_the_whole_edge() {
    let asset = &*ASSET;
    let start = state(asset, 90.0, 80.0, 70.0, 1, 6);
    let action = HeatPumpWaterTankAction {
        heat_to_store_kwh: -4.7,
        index: 0,
        house_heat_kwh: None,
    };
    let heads = asset.successors(&start, &action, 0);
    assert_eq!(heads.len(), 2);
    let losses = asset.losses_kwh(&start, 0);
    let deliverable = asset.deliverable_discharge_kwh(&start, 4.7, 0);
    let expected = asset.params.unmet_load_penalty_weight * asset.max_heat_price_kwh * (4.7 - losses - deliverable);

    let penalties: Vec<f64> = heads
        .iter()
        .map(|(head, _)| asset.unmet_load_penalty(&start, head, &action, 0))
        .collect();
    assert!(penalties
        .iter()
        .all(|&penalty| approx(penalty, expected, Some(1e-6), None)));
    let edge_penalty = python_sum(
        heads
            .iter()
            .zip(&penalties)
            .map(|((_, weight), penalty)| weight * penalty),
    );
    assert!(approx(edge_penalty, expected, Some(1e-6), None));
    assert!(expected > asset.max_heat_price_kwh * 4.0);
}

#[test]
fn test_a_hot_discharge_still_tracks_the_requested_energy() {
    let asset = &*ASSET;
    let start = state(asset, 140.0, 130.0, 120.0, 4, 7);
    let action = HeatPumpWaterTankAction {
        heat_to_store_kwh: -2.0,
        index: 0,
        house_heat_kwh: None,
    };
    assert!(approx(asset.deliverable_discharge_kwh(&start, 2.0, 0), 2.0, None, None));
    assert_eq!(asset.unmet_load_penalty(&start, &start, &action, 0), 0.0);

    let heads = asset.successors(&start, &action, 0);
    let weighted = python_sum(heads.iter().map(|(head, weight)| weight * head.energy));
    assert!(approx(weighted, start.energy - 2.0, None, Some(0.05)));
}
