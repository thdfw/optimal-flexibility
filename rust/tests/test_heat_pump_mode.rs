//! Heat pump mode tracking: off collapses the graph to mode 1.
//!
//! Hour 0 still uses hp_currently_on for turn-on time. Later hours pay half of
//! hp_turn_on_minutes, and every edge stays in mode 1.

use std::collections::HashSet;

use bruce::graph_optimizer::assets::base::Asset;
use bruce::graph_optimizer::assets::heat_pump_water_tank::{HeatPumpWaterTankAsset, HeatPumpWaterTankParams};

fn params(overrides: impl FnOnce(&mut HeatPumpWaterTankParams)) -> HeatPumpWaterTankParams {
    let horizon = 2;
    let mut values = HeatPumpWaterTankParams::new(
        1762009200,
        "test".into(),
        vec![40.0, 40.0],
        vec![120.0, 120.0],
        vec![1.0, 1.0],
        vec![20.0, 20.0],
    );
    values.horizon = horizon;
    values.num_layers = 1;
    values.initial_thermocline1 = 1;
    values.initial_thermocline2 = 1;
    values.hp_turn_on_minutes = 12;
    values.hp_currently_on = false;
    overrides(&mut values);
    values.validated().unwrap()
}

fn action_indexes(asset: &HeatPumpWaterTankAsset, state_index: usize, time_step: usize, mode: i32) -> Vec<usize> {
    let state = &asset.state_space[state_index];
    asset
        .get_available_actions(state, time_step, mode, 0)
        .iter()
        .map(|(action, _)| action.index)
        .collect()
}

#[test]
fn test_tracking_off_is_mode_1_and_hour_0_follows_hp_currently_on() {
    let tracked = HeatPumpWaterTankAsset::new(params(|_| {}));
    let cold = HeatPumpWaterTankAsset::new(params(|p| p.heat_pump_mode_tracking_enabled = false));
    let running = HeatPumpWaterTankAsset::new(params(|p| {
        p.heat_pump_mode_tracking_enabled = false;
        p.hp_currently_on = true;
    }));

    assert_eq!(tracked.get_modes(), vec![0, 1]);
    assert_eq!(tracked.initial_mode(), 0);
    assert_eq!(cold.get_modes(), vec![1]);
    assert_eq!(cold.initial_mode(), 1);
    assert_eq!(running.get_modes(), vec![1]);
    assert_eq!(running.initial_mode(), 1);

    let state_index = (0..tracked.state_space.len())
        .find(|&i| action_indexes(&tracked, i, 0, 0) != action_indexes(&tracked, i, 0, 1))
        .unwrap();

    assert_eq!(cold.turn_on_minutes(0, 1), 12.0);
    assert_eq!(cold.turn_on_minutes(1, 1), 6.0);
    assert_eq!(running.turn_on_minutes(0, 1), 0.0);
    assert_eq!(running.turn_on_minutes(1, 1), 6.0);
    assert_eq!(tracked.turn_on_minutes(1, 0), 12.0);
    assert_eq!(tracked.turn_on_minutes(1, 1), 0.0);

    assert_eq!(
        action_indexes(&cold, state_index, 0, 1),
        action_indexes(&tracked, state_index, 0, 0)
    );
    assert_eq!(
        action_indexes(&running, state_index, 0, 1),
        action_indexes(&tracked, state_index, 0, 1)
    );
    let later = action_indexes(&cold, state_index, 1, 1);
    assert_ne!(later, action_indexes(&tracked, state_index, 1, 0));
    assert_ne!(later, action_indexes(&tracked, state_index, 1, 1));

    let cold_state = &cold.state_space[state_index];
    for time_step in [0, 1] {
        let actions = cold.get_available_actions(cold_state, time_step, 1, 0);
        assert!(!actions.is_empty());
        assert_eq!(
            actions.iter().map(|(_, next_mode)| *next_mode).collect::<HashSet<_>>(),
            HashSet::from([1])
        );
    }
}
