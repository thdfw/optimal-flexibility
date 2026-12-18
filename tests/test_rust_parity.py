"""The Rust port (rust/) answers what the Python does, whatever CreatedMs is. Needs the release
binary (``cargo build --release`` in rust/) and the matrix test_recommend needs."""

import json
from typing import Any

import pytest
from test_recommend import DEFICIT_KNOBS, oak_request

from bruce import rust
from bruce.sema.types import FloParams, FloTuningBruce
from bruce.service import recommend_bytes

needs_rust = pytest.mark.skipif(not rust.RUST_BINARY.is_file(), reason="the Rust port is not built")


def request_with(experimental: dict[str, object], **fields: object) -> FloParams:
    request = oak_request()
    assert isinstance(request.tuning, FloTuningBruce)
    request.tuning.experimental.update(experimental)
    return request.model_copy(update=fields)


def solve(request: FloParams, *, rust_enabled: bool) -> Any:
    assert isinstance(request.tuning, FloTuningBruce)
    request.tuning.experimental["RustEnabled"] = rust_enabled
    answer = json.loads(recommend_bytes(request.to_bytes()))
    del answer["CreatedMs"]
    return answer


UNEVEN: dict[str, object] = {
    "load_kwh_list": [3.0, 4.5, 6.0, 7.5, 8.0, 6.5, 5.0, 4.0, 3.5, 5.5, 7.0, 6.0],
    "oat_f_list": [35.0, 30.0, 22.0, 15.0, 10.0, 18.0, 25.0, 32.0, 36.0, 28.0, 20.0, 17.0],
    "rswt_f_list": [108.0, 114.0, 120.0, 126.0, 128.0, 122.0, 116.0, 112.0, 110.0, 118.0, 124.0, 120.0],
}
COLD_TANK: dict[str, object] = {
    "initial_top_temp_f": 100.0,
    "initial_middle_temp_f": 95.0,
    "initial_bottom_temp_f": 90.0,
    "hp_currently_on": False,
}


@needs_rust
@pytest.mark.parametrize(
    ("experimental", "fields"),
    [
        ({}, {}),
        ({}, {**UNEVEN, **COLD_TANK}),
        ({"HeatPumpModeTrackingEnabled": False}, UNEVEN),
        (DEFICIT_KNOBS, {}),
        ({**DEFICIT_KNOBS, "DeficitStepKwh": 1.0, "Rho": 1.6}, UNEVEN),
        ({**DEFICIT_KNOBS, "InitialDeficitKwh": 3.1, "ChcMassFlowKgH": 400}, {**UNEVEN, **COLD_TANK}),
        ({**DEFICIT_KNOBS, "HeatPumpModeTrackingEnabled": False}, UNEVEN),
    ],
)
def test_rust_answers_what_python_does(experimental: dict[str, object], fields: dict[str, object]) -> None:
    request = request_with(experimental, **fields)
    # Compared as text, so that the order of the keys counts too.
    assert json.dumps(solve(request, rust_enabled=True)) == json.dumps(solve(request, rust_enabled=False))


def test_rust_runs_only_when_the_tuning_enables_it(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(rust, "recommend_bytes", lambda request_bytes: b"rust")
    assert recommend_bytes(request_with({"RustEnabled": True}).to_bytes()) == b"rust"
    assert recommend_bytes(request_with({"RustEnabled": False}).to_bytes()) != b"rust"
    assert recommend_bytes(request_with({}).to_bytes()) != b"rust"


def test_rust_not_built_is_refused_by_name(monkeypatch: pytest.MonkeyPatch, tmp_path) -> None:
    monkeypatch.setattr(rust, "RUST_BINARY", tmp_path / "bruce")
    with pytest.raises(RuntimeError, match="not built"):
        recommend_bytes(request_with({"RustEnabled": True}).to_bytes())


@needs_rust
def test_a_missing_matrix_is_refused_as_the_python_refuses_it(monkeypatch: pytest.MonkeyPatch, tmp_path) -> None:
    """gridworks-flo reads the reason to answer NoMatrix."""
    monkeypatch.setenv("BRUCE_BASE_PATH", str(tmp_path))
    monkeypatch.setenv("CAN_COMPUTE_TRANSITION_MATRICES", "false")
    reasons = []
    for rust_enabled in (True, False):
        with pytest.raises(RuntimeError, match="No cached transition matrix") as raised:
            solve(request_with({}), rust_enabled=rust_enabled)
        reasons.append(str(raised.value))
    assert reasons[0] == reasons[1]


@needs_rust
def test_a_rust_failure_that_is_not_a_missing_matrix_does_not_read_as_one() -> None:
    with pytest.raises(RuntimeError, match="Rho") as raised:
        solve(request_with({**DEFICIT_KNOBS, "Rho": 0.0}), rust_enabled=True)
    assert "transition matrix" not in str(raised.value)
