from ..base import Action


class HeatPumpWaterTankAction(Action):
    heat_to_store_kwh: float
    # Heat the house takes in this step, in heat pump thermal kWh. None: the load forecast.
    # Set per edge when the house deficit is on (see docs/house_thermal_mass.md).
    house_heat_kwh: float | None = None

    def __repr__(self) -> str:
        return str(self.heat_to_store_kwh)
