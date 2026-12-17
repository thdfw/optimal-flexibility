import hashlib
import json
import subprocess
from abc import ABC, abstractmethod
from pathlib import Path
from typing import Any, Generic, Protocol, Self, TypeVar

from pydantic import BaseModel, ConfigDict, Field, model_validator


def _resolve_bruce_git_commit(default: str = "Unknown") -> str:
    path = Path(__file__).resolve().parent
    for _ in range(8):
        if (path / ".git").is_dir():
            result = subprocess.run(
                ["git", "rev-parse", "HEAD"],
                cwd=path,
                capture_output=True,
                text=True,
            )
            if result.returncode == 0 and result.stdout.strip():
                return result.stdout.strip()
            return default
        if path.parent == path:
            break
        path = path.parent
    return default


class State(BaseModel):
    model_config = ConfigDict(frozen=True)

    index: int = -1
    """Position in the asset's ``state_space``; matches transition matrix column. -1 if not in the space."""


class Action(BaseModel):
    model_config = ConfigDict(frozen=True)

    index: int
    """Position in the asset's ``action_space``; matches transition matrix row."""


class Params(BaseModel):
    """
    horizon: number of optimization steps.
    start_unix_s: start time of the first step in Unix seconds.
    site_id: site's unique identifier.
    timestep_duration_hours: duration of each step in hours (one entry per step).
    bruce_git_commit: git commit of the bruce package.
    elec_price_mwh: electricity price forecast per step, in currency units per MWh.
    bid_min_price_mwh: minimum price for bids, in currency units per MWh.
    bid_max_price_mwh: maximum price for bids, in currency units per MWh.
    """
    horizon: int
    start_unix_s: int
    site_id: str
    elec_price_mwh: list[float]
    bid_min_price_mwh: float = -100.0
    bid_max_price_mwh: float = 2000.0
    timestep_duration_hours: list[float] = Field(default_factory=list)
    bruce_git_commit: str = Field(default_factory=_resolve_bruce_git_commit)

    @model_validator(mode="after")
    def _normalize_timestep_duration_hours(self) -> Self:
        if not self.timestep_duration_hours:
            self.timestep_duration_hours = [1.0] * self.horizon
        elif len(self.timestep_duration_hours) != self.horizon:
            raise ValueError(
                f"timestep_duration_hours length ({len(self.timestep_duration_hours)}) "
                f"must equal horizon ({self.horizon})"
            )
        if any(dt <= 0 for dt in self.timestep_duration_hours):
            raise ValueError("each timestep_duration_hours entry must be positive")
        if len(self.elec_price_mwh) != self.horizon:
            raise ValueError(
                f"elec_price_mwh length ({len(self.elec_price_mwh)}) "
                f"must equal horizon ({self.horizon})"
            )
        if self.bid_min_price_mwh >= self.bid_max_price_mwh:
            raise ValueError(
                f"bid_min_price_mwh ({self.bid_min_price_mwh}) "
                f"must be less than bid_max_price_mwh ({self.bid_max_price_mwh})"
            )
        return self

    def validate_bid_params_update(self, updated: Self) -> None:
        """Reject bid-time changes that would require rebuilding the graph."""


S = TypeVar("S", bound=State)
A = TypeVar("A", bound=Action)
P = TypeVar("P", bound=Params)


class EdgeTerms(Protocol):
    """What the graph reads from an asset's ``edge_terms``."""

    @property
    def elec_used_kwh(self) -> float: ...


class TransitionMatrixParams(BaseModel, ABC):
    model_config = ConfigDict(frozen=True)

    @classmethod
    @abstractmethod
    def from_asset_params(cls, params: Params) -> Self:
        raise NotImplementedError

    @property
    def hash(self) -> str:
        payload = json.dumps(self.model_dump(), sort_keys=True, separators=(",", ":")).encode()
        return hashlib.sha256(payload).hexdigest()[:8]

    def cache_filename(self, asset_name: str) -> str:
        return f"{asset_name}_{self.hash}.successors.matrix.npz"


class Model(ABC, Generic[S, A, P]):
    def __init__(self, params: P):
        self.params = params

    @abstractmethod
    def next_state(self, state: S, action: A, transition_variant: int = 0) -> S:
        raise NotImplementedError


class Asset(ABC, Generic[S, A, P]):
    def __init__(self, params: P):
        self.params = params
        self.state_space: list[S] = self.get_state_space()
        self.action_space: list[A] = self.get_action_space()
        self.model: Model[S, A, P] = self.get_model()

    @property
    @abstractmethod
    def name(self) -> str:
        raise NotImplementedError

    @abstractmethod
    def get_state_space(self) -> list[S]:
        raise NotImplementedError

    @abstractmethod
    def get_action_space(self) -> list[A]:
        raise NotImplementedError

    @abstractmethod
    def get_model(self) -> Model[S, A, P]:
        raise NotImplementedError

    def get_modes(self) -> list[int]:
        return [0]

    def initial_mode(self) -> int:
        return self.get_modes()[0]

    def get_deficit_levels_kwh(self) -> list[float]:
        """House deficit levels: a node dimension like modes, kept out of the state and the transition matrix."""
        return [0.0]

    def initial_deficit_index(self) -> int:
        return 0

    def deficit_successors(self, state: S, deficit_index: int, action: A, time_step: int) -> list[tuple[int, float]]:
        """Deficit level indices the transition leads to and their weights, which sum to 1."""
        return [(deficit_index, 1.0)]

    def deficit_cost(self, state: S, deficit_index: int, action: A, time_step: int) -> float:
        """The edge cost that depends on the deficit, added to the edge's cost."""
        return 0.0

    @abstractmethod
    def get_available_actions(self, state: S, time_step: int, mode: int = 0, deficit: int = 0) -> list[tuple[A, int]]:
        raise NotImplementedError

    @abstractmethod
    def next_state(self, state: S, action: A, transition_variant: int = 0) -> S:
        raise NotImplementedError

    def transition_matrix_variant_count(self) -> int:
        return 1

    def action_uses_transition_variants(self, action: A) -> bool:
        return False

    def transition_variant(self, state: S, action: A, time_step: int) -> int:
        return 0

    def closest_state(self, state: S, from_state: S | None = None, action: A | None = None) -> S:
        return min(self.state_space, key=lambda candidate: self.state_distance(state, candidate))

    def successors(self, state: S, action: A, transition_variant: int = 0) -> list[tuple[S, float]]:
        """Grid states the transition leads to and their weights, which sum to 1."""
        predicted = self.next_state(state, action, transition_variant=transition_variant)
        return [(self.closest_state(predicted, from_state=state, action=action), 1.0)]

    def rollout_quantity(self, state: S) -> float | None:
        """The quantity the successor weights preserve, or None to follow the heaviest successor."""
        return None

    @abstractmethod
    def state_distance(self, state1: S, state2: S) -> float:
        raise NotImplementedError

    @abstractmethod
    def cost(self, state: S, next_state: S, action: A, time_step: int, mode: int = 0, deficit: int = 0) -> float:
        raise NotImplementedError

    @abstractmethod
    def edge_terms(self, state: S, action: A, time_step: int, mode: int = 0, deficit: int = 0) -> EdgeTerms:
        """The asset's cost terms for an edge that do not depend on the successor state."""
        raise NotImplementedError

    @abstractmethod
    def cost_to_successor(self, terms: Any, state: S, next_state: S, action: A, time_step: int) -> float:
        """The edge cost to ``next_state``, given the ``edge_terms`` of the same state and action."""
        raise NotImplementedError

    @abstractmethod
    def elec_used_kwh(self, state: S, action: A, time_step: int) -> float:
        raise NotImplementedError

    @abstractmethod
    def initial_state(self) -> S:
        raise NotImplementedError

    @abstractmethod
    def transition_matrix_params(self) -> TransitionMatrixParams:
        raise NotImplementedError

    def update_params(self, params: P) -> None:
        self.params = params
        self.model.params = params
        self.on_params_updated()

    def on_params_updated(self) -> None:
        pass

    def allow_transition(self, state: S, next_state: S, action: A, time_step: int) -> bool:
        return True

    def terminal_node_cost(self, state: S) -> float:
        return 0.0

    def terminal_deficit_cost(self, deficit_index: int) -> float:
        """Cost of the deficit left at the end of the horizon, added to the terminal node cost."""
        return 0.0
