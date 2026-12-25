//! Where one charge or discharge takes the stratified tank: heat enters at the bottom one lift
//! above it and mixes into the band it matches; a draw leaves from the top and returns at RWT.

use super::action::HeatPumpWaterTankAction;
use super::params::{HeatPumpWaterTankParams, NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH};
use super::state::HeatPumpWaterTankState;
use crate::graph_optimizer::assets::base::Model;
use crate::graph_optimizer::settings::{get_logger, Level, Logger};
use crate::py::min_by_key;

type St = HeatPumpWaterTankState;

pub struct HeatPumpWaterTankModel {
    pub params: HeatPumpWaterTankParams,
    logger: Logger,
}

fn closest(candidate_states: Vec<St>, next_state_energy: f64) -> St {
    min_by_key(candidate_states, |x| (x.energy - next_state_energy).abs()).unwrap()
}

impl HeatPumpWaterTankModel {
    pub fn new(params: HeatPumpWaterTankParams) -> Self {
        Self {
            params,
            logger: get_logger("model"),
        }
    }

    fn build(&self, t: f64, m: f64, b: f64, th1: i64, th2: i64) -> St {
        St::build(t, m, b, th1, th2, &self.params, -1)
    }

    fn n(&self) -> i64 {
        self.params.num_layers
    }

    fn debug(&self, message: impl FnOnce() -> String) {
        if self.logger.enabled(Level::Debug) {
            self.logger.debug(&message());
        }
    }

    fn debug_candidate(&self, state: &St) {
        self.debug(|| format!("Adding {state} to candidates {}", crate::py::float_repr(state.energy)));
    }

    pub fn charge(&self, n: &St, store_heat_in: f64) -> St {
        let next_state_energy = n.energy + store_heat_in;
        let (t, m, b, th1, th2) = (n.top_temp, n.middle_temp, n.bottom_temp, n.thermocline1, n.thermocline2);
        if th2 != self.n() {
            self.charge_tmb(t, m, b, th1, th2, next_state_energy)
        } else if th1 != self.n() {
            self.charge_tm(t, m, th1, next_state_energy)
        } else {
            self.charge_t(t, next_state_energy)
        }
    }

    pub fn charge_tmb(&self, t: f64, m: f64, b: f64, mut th1: i64, mut th2: i64, next_state_energy: f64) -> St {
        if th2 == self.n() {
            return self.charge_tm(t, m, th1, next_state_energy);
        }
        if th1 == th2 {
            return self.charge_tm(t, b, th2, next_state_energy);
        }

        let b_heated = b + self.params.delta_t(b);

        if b_heated == t {
            // Heated water from the bottom matches the top: move the thermoclines down until the
            // storage holds more than the target, or the bottom runs out (a (t,m) case).
            let mut candidate_states = Vec::new();
            let mut found_candidates = false;
            while th2 < self.n() {
                th1 += 1;
                th2 += 1;
                let state = self.build(t, m, b, th1, th2);
                self.debug_candidate(&state);
                let above = next_state_energy < state.energy;
                candidate_states.push(state);
                if above {
                    found_candidates = true;
                    break;
                }
            }
            if found_candidates {
                closest(candidate_states, next_state_energy)
            } else {
                self.charge_tm(t, m, th1, next_state_energy)
            }
        } else if b_heated < t {
            // Heated bottom water is colder than the top. If the middle is colder than it, only
            // the top and the heated bottom mix; otherwise the middle mixes too.
            let heated_bottom_energy = self.build(t, m, b_heated, th1, th2).energy;
            let b_layers = self.n() - th2;

            if heated_bottom_energy < next_state_energy {
                if m < b_heated {
                    let mixed_layers = th1 + b_layers;
                    let mixed_temp = (t * th1 as f64 + b_heated * b_layers as f64) / mixed_layers as f64;
                    self.charge_tm(mixed_temp, m, mixed_layers, next_state_energy)
                } else {
                    let mixed_temp =
                        (t * th1 as f64 + m * (th2 - th1) as f64 + b_heated * b_layers as f64) / self.n() as f64;
                    self.charge_t(mixed_temp, next_state_energy)
                }
            } else {
                let current_energy = self.build(t, m, b, th1, th2).energy;
                let energy_heating_one_layer = (heated_bottom_energy - current_energy) / b_layers as f64;
                let layers_to_heat = (next_state_energy - current_energy) / energy_heating_one_layer;
                let layers_to_heat = crate::py::min(layers_to_heat, (b_layers - 1) as f64);

                let mut candidate_states = Vec::new();
                for b_layers_to_heat in [layers_to_heat as i64, layers_to_heat as i64 + 1] {
                    let state = if m < b_heated {
                        let mixed_layers = th1 + b_layers_to_heat;
                        let mixed_temp = (t * th1 as f64 + b_heated * b_layers_to_heat as f64) / mixed_layers as f64;
                        self.build(mixed_temp, m, b, mixed_layers, th2 + b_layers_to_heat)
                    } else {
                        let mixed_layers = th2 + b_layers_to_heat;
                        let mixed_temp = (t * th1 as f64 + m * (th2 - th1) as f64 + b_heated * b_layers_to_heat as f64)
                            / mixed_layers as f64;
                        self.build(mixed_temp, mixed_temp, b, mixed_layers, mixed_layers)
                    };
                    candidate_states.push(state);
                }
                closest(candidate_states, next_state_energy)
            }
        } else {
            // Heated bottom water is hotter than the top: a new (t,m,b) case once the whole
            // bottom is heated, else two adjacent bands combine.
            let heated_bottom_energy = self.build(t, m, b_heated, th1, th2).energy;
            let b_layers = self.n() - th2;

            if heated_bottom_energy < next_state_energy {
                self.charge_tmb(b_heated, t, m, b_layers, th1 + b_layers, next_state_energy)
            } else {
                let current_energy = self.build(t, m, b, th1, th2).energy;
                let energy_heating_one_layer = (heated_bottom_energy - current_energy) / b_layers as f64;
                let layers_to_heat = (next_state_energy - current_energy) / energy_heating_one_layer;
                let layers_to_heat = crate::py::min(layers_to_heat, (b_layers - 1) as f64);

                let mut candidate_states = Vec::new();
                for b_layers_to_heat in [layers_to_heat as i64, layers_to_heat as i64 + 1] {
                    // Combine b_heated and t
                    candidate_states.push(self.build(
                        (b_heated * b_layers_to_heat as f64 + t * th1 as f64) / (b_layers_to_heat + th1) as f64,
                        m,
                        b,
                        b_layers_to_heat + th1,
                        b_layers_to_heat + th2,
                    ));
                    // Combine t and m
                    candidate_states.push(self.build(
                        b_heated,
                        (t * th1 as f64 + m * (th2 - th1) as f64) / th2 as f64,
                        b,
                        b_layers_to_heat,
                        b_layers_to_heat + th2,
                    ));
                    // Combine m and b
                    candidate_states.push(self.build(
                        b_heated,
                        t,
                        (m * (th2 - th1) as f64 + b * (b_layers - b_layers_to_heat) as f64)
                            / (th2 - th1 + b_layers - b_layers_to_heat) as f64,
                        b_layers_to_heat,
                        b_layers_to_heat + th1,
                    ));
                }
                closest(candidate_states, next_state_energy)
            }
        }
    }

    pub fn charge_tm(&self, t: f64, m: f64, mut th1: i64, next_state_energy: f64) -> St {
        if th1 == self.n() {
            return self.charge_t(t, next_state_energy);
        }

        let m_heated = m + self.params.delta_t(m);

        if m_heated == t {
            // Heated middle water matches the top: move the first thermocline down until the
            // storage holds more than the target, or the middle runs out (a (t) case).
            let mut candidate_states = Vec::new();
            while th1 < self.n() {
                th1 += 1;
                let state = self.build(t, m, m, th1, self.n());
                self.debug_candidate(&state);
                let above = next_state_energy < state.energy;
                candidate_states.push(state);
                if above {
                    return closest(candidate_states, next_state_energy);
                }
            }
            self.charge_t(t, next_state_energy)
        } else if m_heated < t {
            let heated_middle_energy = self.build(t, m_heated, m_heated, th1, self.n()).energy;
            let m_layers = self.n() - th1;

            if heated_middle_energy < next_state_energy {
                let mixed_layers = self.n();
                let mixed_temp = (t * th1 as f64 + m_heated * m_layers as f64) / mixed_layers as f64;
                self.charge_t(mixed_temp, next_state_energy)
            } else {
                let current_energy = self.build(t, m, m, th1, self.n()).energy;
                let energy_heating_one_layer = (heated_middle_energy - current_energy) / m_layers as f64;
                let layers_to_heat = (next_state_energy - current_energy) / energy_heating_one_layer;
                let layers_to_heat = crate::py::min(layers_to_heat, (m_layers - 1) as f64);

                let mut candidate_states = Vec::new();
                for m_layers_to_heat in [layers_to_heat as i64, layers_to_heat as i64 + 1] {
                    let mixed_layers = th1 + m_layers_to_heat;
                    let mixed_temp = (t * th1 as f64 + m_heated * m_layers_to_heat as f64) / mixed_layers as f64;
                    candidate_states.push(self.build(mixed_temp, m, m, mixed_layers, self.n()));
                }
                closest(candidate_states, next_state_energy)
            }
        } else {
            let heated_middle_energy = self.build(t, m_heated, m_heated, th1, self.n()).energy;
            let m_layers = self.n() - th1;

            if heated_middle_energy < next_state_energy {
                self.charge_tm(m_heated, t, m_layers, next_state_energy)
            } else {
                let current_energy = self.build(t, m, m, th1, self.n()).energy;
                let energy_heating_one_layer = (heated_middle_energy - current_energy) / m_layers as f64;
                let layers_to_heat = (next_state_energy - current_energy) / energy_heating_one_layer;
                let layers_to_heat = crate::py::min(layers_to_heat, (m_layers - 1) as f64);

                let mut candidate_states = Vec::new();
                for m_layers_to_heat in [layers_to_heat as i64, layers_to_heat as i64 + 1] {
                    // Node is (m_heated, t, m) => new (t,m,b) case
                    let state = if m_layers_to_heat == 0 {
                        self.build(t, m, m, th1, th1)
                    } else {
                        self.charge_tmb(
                            m_heated,
                            t,
                            m,
                            m_layers_to_heat,
                            m_layers_to_heat + th1,
                            next_state_energy,
                        )
                    };
                    candidate_states.push(state);
                }
                closest(candidate_states, next_state_energy)
            }
        }
    }

    pub fn charge_t(&self, t: f64, next_state_energy: f64) -> St {
        let t_heated = t + self.params.delta_t(t);
        let n = self.n();

        let heated_top_energy = self.build(t_heated, t_heated, t_heated, n, n).energy;
        let t_layers = n;

        if heated_top_energy < next_state_energy {
            self.charge_t(t_heated, next_state_energy)
        } else {
            let current_energy = self.build(t, t, t, n, n).energy;
            let energy_heating_one_layer = (heated_top_energy - current_energy) / t_layers as f64;
            let layers_to_heat = (next_state_energy - current_energy) / energy_heating_one_layer;
            let layers_to_heat = crate::py::min(layers_to_heat, (t_layers - 1) as f64);

            let mut candidate_states = Vec::new();
            for t_layers_to_heat in [layers_to_heat as i64, layers_to_heat as i64 + 1] {
                // Node is (t_heated, t) => new (t,m) case
                let state = if t_layers_to_heat == 0 {
                    self.build(t, t, t, n, n)
                } else {
                    self.charge_tm(t_heated, t, t_layers_to_heat, next_state_energy)
                };
                candidate_states.push(state);
            }
            closest(candidate_states, next_state_energy)
        }
    }

    pub fn discharge(&self, n: &St, store_heat_in: f64, load_bucket: usize) -> St {
        let next_state_energy = n.energy + store_heat_in;
        let (t, m, b, th1, th2) = (n.top_temp, n.middle_temp, n.bottom_temp, n.thermocline1, n.thermocline2);
        if th2 != self.n() {
            self.discharge_tmb(t, m, b, th1, th2, next_state_energy, load_bucket)
        } else if th1 != self.n() {
            self.discharge_tm(t, m, th1, next_state_energy, load_bucket)
        } else {
            self.discharge_t(t, next_state_energy, load_bucket)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn discharge_tmb(
        &self,
        t: f64,
        m: f64,
        b: f64,
        mut th1: i64,
        mut th2: i64,
        next_state_energy: f64,
        load_bucket: usize,
    ) -> St {
        let n = self.n();
        if th2 == n {
            return self.discharge_tm(t, m, th1, next_state_energy, load_bucket);
        }
        if th1 == th2 {
            return self.discharge_tm(t, b, th2, next_state_energy, load_bucket);
        }

        let t_cooled = self.params.rwt(t, load_bucket);

        if t_cooled == b {
            // Cooled top water matches the bottom: move the thermoclines up until the storage
            // holds less than the target, or the top runs out (a (t,m) case).
            let mut candidate_states = Vec::new();
            let mut found_candidates = false;
            while th1 > 1 {
                th1 -= 1;
                th2 -= 1;
                let state = self.build(t, m, b, th1, th2);
                self.debug_candidate(&state);
                let below = next_state_energy > state.energy;
                candidate_states.push(state);
                if below {
                    found_candidates = true;
                    break;
                }
            }
            if found_candidates {
                closest(candidate_states, next_state_energy)
            } else {
                self.discharge_tm(m, b, th2, next_state_energy, load_bucket)
            }
        } else if t_cooled < b {
            // Cooled top water is colder than the bottom: a new (t,m,b) case once the whole top
            // is cooled, else two adjacent bands combine.
            let cooled_top_energy = self.build(t_cooled, m, b, th1, th2).energy;
            let t_layers = th1;
            let current_state = self.build(t, m, b, th1, th2);
            let current_energy = current_state.energy;

            if current_energy <= next_state_energy {
                return current_state;
            }

            if cooled_top_energy > next_state_energy {
                self.discharge_tmb(m, b, t_cooled, th2 - th1, n - th1, next_state_energy, load_bucket)
            } else {
                let energy_cooling_one_layer = (cooled_top_energy - current_energy) / t_layers as f64;
                let layers_to_cool = (next_state_energy - current_energy) / energy_cooling_one_layer;
                let layers_to_cool = crate::py::min(layers_to_cool, (t_layers - 1) as f64);

                let mut candidate_states = Vec::new();
                for t_layers_to_cool in [layers_to_cool as i64, layers_to_cool as i64 + 1] {
                    // Combine t and m
                    candidate_states.push(self.build(
                        (t * (th1 - t_layers_to_cool) as f64 + m * (th2 - th1) as f64)
                            / (th2 - t_layers_to_cool) as f64,
                        b,
                        t_cooled,
                        th2 - t_layers_to_cool,
                        n - t_layers_to_cool,
                    ));
                    // Combine m and b
                    candidate_states.push(self.build(
                        t,
                        (m * (th2 - th1) as f64 + b * (n - th2) as f64) / (n - th1) as f64,
                        t_cooled,
                        th1 - t_layers_to_cool,
                        n - t_layers_to_cool,
                    ));
                    // Combine b and t_cooled
                    candidate_states.push(self.build(
                        t,
                        m,
                        (b * (n - th2) as f64 + t_cooled * t_layers_to_cool as f64)
                            / (n - th2 + t_layers_to_cool) as f64,
                        th1 - t_layers_to_cool,
                        th2 - t_layers_to_cool,
                    ));
                }
                closest(candidate_states, next_state_energy)
            }
        } else {
            // Cooled top water is warmer than the bottom. If the middle is warmer than it, only
            // the cooled top and the bottom mix; otherwise the middle mixes too.
            let cooled_top_energy = self.build(t_cooled, m, b, th1, th2).energy;
            let t_layers = th1;
            let current_state = self.build(t, m, b, th1, th2);
            let current_energy = current_state.energy;

            if current_energy <= next_state_energy {
                return current_state;
            }

            if cooled_top_energy > next_state_energy {
                if m > t_cooled {
                    let mixed_layers = n - th2 + t_layers;
                    let mixed_temp = (b * (n - th2) as f64 + t_cooled * t_layers as f64) / mixed_layers as f64;
                    self.discharge_tm(m, mixed_temp, n - mixed_layers, next_state_energy, load_bucket)
                } else {
                    let mixed_temp = (t_cooled * th1 as f64 + m * (th2 - th1) as f64 + b * (n - th2) as f64) / n as f64;
                    self.discharge_t(mixed_temp, next_state_energy, load_bucket)
                }
            } else {
                let energy_cooling_one_layer = (cooled_top_energy - current_energy) / t_layers as f64;
                let layers_to_cool = (next_state_energy - current_energy) / energy_cooling_one_layer;
                let layers_to_cool = crate::py::min(layers_to_cool, (t_layers - 1) as f64);

                let mut candidate_states = Vec::new();
                for t_layers_to_cool in [layers_to_cool as i64, layers_to_cool as i64 + 1] {
                    let state = if m > t_cooled {
                        let mixed_layers = n - th2 + t_layers_to_cool;
                        let mixed_temp =
                            (b * (n - th2) as f64 + t_cooled * t_layers_to_cool as f64) / mixed_layers as f64;
                        self.build(t, m, mixed_temp, th1 - t_layers_to_cool, th2 - t_layers_to_cool)
                    } else {
                        let mixed_layers = n - (th1 - t_layers_to_cool);
                        let mixed_temp =
                            (t_cooled * t_layers_to_cool as f64 + m * (th2 - th1) as f64 + b * (n - th2) as f64)
                                / mixed_layers as f64;
                        self.build(
                            t,
                            mixed_temp,
                            mixed_temp,
                            th1 - t_layers_to_cool,
                            th1 - t_layers_to_cool,
                        )
                    };
                    candidate_states.push(state);
                }
                closest(candidate_states, next_state_energy)
            }
        }
    }

    pub fn discharge_tm(&self, t: f64, m: f64, mut th1: i64, next_state_energy: f64, load_bucket: usize) -> St {
        let n = self.n();
        if th1 == n {
            return self.discharge_t(t, next_state_energy, load_bucket);
        }

        let t_cooled = self.params.rwt(t, load_bucket);

        if t_cooled == m {
            // Cooled top water matches the middle: move the thermocline up until the storage
            // holds less than the target, or the top runs out (a (t) case).
            let mut candidate_states = Vec::new();
            let mut found_candidates = false;
            while th1 > 1 {
                th1 -= 1;
                let state = self.build(t, m, m, th1, n);
                self.debug_candidate(&state);
                let below = next_state_energy > state.energy;
                candidate_states.push(state);
                if below {
                    found_candidates = true;
                    break;
                }
            }
            if found_candidates {
                closest(candidate_states, next_state_energy)
            } else {
                self.discharge_t(m, next_state_energy, load_bucket)
            }
        } else if t_cooled < m {
            let cooled_top_energy = self.build(t_cooled, m, m, th1, th1).energy;
            let t_layers = th1;
            let current_state = self.build(t, m, m, th1, th1);
            let current_energy = current_state.energy;

            if current_energy <= next_state_energy {
                return current_state;
            }

            if cooled_top_energy > next_state_energy {
                self.discharge_tm(m, t_cooled, n - th1, next_state_energy, load_bucket)
            } else {
                let energy_cooling_one_layer = (cooled_top_energy - current_energy) / t_layers as f64;
                let layers_to_cool = (next_state_energy - current_energy) / energy_cooling_one_layer;
                let layers_to_cool = crate::py::min(layers_to_cool, (t_layers - 1) as f64);

                let mut candidate_states = Vec::new();
                for t_layers_to_cool in [layers_to_cool as i64, layers_to_cool as i64 + 1] {
                    // Node is (t, m, t_cooled) => new (t,m,b) case
                    let state = if t_layers_to_cool == 0 {
                        self.build(t, m, m, th1, th1)
                    } else {
                        self.discharge_tmb(
                            t,
                            m,
                            t_cooled,
                            th1 - t_layers_to_cool,
                            n - t_layers_to_cool,
                            next_state_energy,
                            load_bucket,
                        )
                    };
                    candidate_states.push(state);
                }
                closest(candidate_states, next_state_energy)
            }
        } else {
            let cooled_top_energy = self.build(t_cooled, m, m, th1, th1).energy;
            let t_layers = th1;
            let current_state = self.build(t, m, m, th1, th1);
            let current_energy = current_state.energy;

            if current_energy <= next_state_energy {
                return current_state;
            }

            if cooled_top_energy > next_state_energy {
                let mixed_layers = n;
                let mixed_temp = (t_cooled * t_layers as f64 + m * (n - t_layers) as f64) / mixed_layers as f64;
                self.discharge_t(mixed_temp, next_state_energy, load_bucket)
            } else {
                let energy_cooling_one_layer = (cooled_top_energy - current_energy) / t_layers as f64;
                let layers_to_cool = (next_state_energy - current_energy) / energy_cooling_one_layer;
                let layers_to_cool = crate::py::min(layers_to_cool, (t_layers - 1) as f64);

                let mut candidate_states = Vec::new();
                for t_layers_to_cool in [layers_to_cool as i64, layers_to_cool as i64 + 1] {
                    let mixed_layers = n - th1 + t_layers_to_cool;
                    let mixed_temp = (m * (n - th1) as f64 + t_cooled * t_layers_to_cool as f64) / mixed_layers as f64;
                    candidate_states.push(self.build(
                        t,
                        mixed_temp,
                        mixed_temp,
                        th1 - t_layers_to_cool,
                        th1 - t_layers_to_cool,
                    ));
                }
                closest(candidate_states, next_state_energy)
            }
        }
    }

    pub fn discharge_t(&self, t: f64, next_state_energy: f64, load_bucket: usize) -> St {
        let n = self.n();
        let t_cooled = self.params.rwt(t, load_bucket);
        if t_cooled == t {
            return self.build(t, t, t, n, n);
        }

        let cooled_top_energy = self.build(t_cooled, t_cooled, t_cooled, n, n).energy;
        let t_layers = n;
        let current_state = self.build(t, t, t, n, n);
        let current_energy = current_state.energy;

        if current_energy <= next_state_energy {
            return current_state;
        }

        if cooled_top_energy > next_state_energy {
            self.discharge_t(t_cooled, next_state_energy, load_bucket)
        } else {
            let energy_cooling_one_layer = (cooled_top_energy - current_energy) / t_layers as f64;
            let layers_to_cool = (next_state_energy - current_energy) / energy_cooling_one_layer;
            let layers_to_cool = crate::py::min(layers_to_cool, (t_layers - 1) as f64);

            let mut candidate_states = Vec::new();
            for t_layers_to_cool in [layers_to_cool as i64, layers_to_cool as i64 + 1] {
                // Node is (t,t_cooled) => new (t,m) case
                let state = if t_layers_to_cool == 0 {
                    self.build(t, t, t, n, n)
                } else {
                    self.discharge_tm(t, t_cooled, n - t_layers_to_cool, next_state_energy, load_bucket)
                };
                candidate_states.push(state);
            }
            closest(candidate_states, next_state_energy)
        }
    }
}

impl Model for HeatPumpWaterTankModel {
    type S = St;
    type A = HeatPumpWaterTankAction;

    /// The tank after `action`. `transition_variant` is the load bucket whose RWT a discharge
    /// returns at.
    fn next_state(&self, state: &St, action: &HeatPumpWaterTankAction, transition_variant: usize) -> St {
        let store_heat_in = action.heat_to_store_kwh;
        if store_heat_in > 0.0 {
            self.debug(|| format!("Charge {state} by {action} kWh"));
            self.charge(state, store_heat_in)
        } else if store_heat_in < -NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH {
            self.debug(|| format!("Discharge {state} by {} kWh", crate::py::float_repr(-store_heat_in)));
            self.discharge(state, store_heat_in, transition_variant)
        } else {
            self.debug(|| format!("Stay at {state}"));
            state.clone()
        }
    }
}
