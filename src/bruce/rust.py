"""The Rust port of bruce (``rust/``), run as a process of its own.

It returns the same recommendation as the Python for the same request (tests/test_rust_parity.py),
in a fraction of the time and memory. It must be built on this machine: ``cargo build --release``
in ``rust/``, and again after a pull that changes ``rust/``, or it refuses to run.
"""

import subprocess
import sys
from pathlib import Path

RUST_BINARY = Path(__file__).resolve().parents[2] / "rust" / "target" / "release" / "bruce"
# The binary's own failure, after its log lines on stderr.
ERROR_MARK = "bruce error: "


def recommend_bytes(request_bytes: bytes) -> bytes:
    """``flo.params`` JSON in, ``flo.recommendation`` JSON out. Raises RuntimeError with the
    binary's reason, the one for a missing transition matrix worded as the Python's is."""
    if not RUST_BINARY.is_file():
        raise RuntimeError(f"the Rust bruce is not built: no {RUST_BINARY}; run `cargo build --release` in rust/")
    done = subprocess.run([RUST_BINARY, "recommend", "-", "-"], input=request_bytes, capture_output=True)
    stderr = done.stderr.decode(errors="replace")
    if done.returncode < 0:
        raise RuntimeError(f"the Rust bruce was killed by signal {-done.returncode}")
    logs, mark, reason = stderr.rpartition(ERROR_MARK)
    if done.returncode != 0:
        # Only the reason: gridworks-flo reads "transition matrix" in it as a missing matrix, and
        # the log lines say it too.
        sys.stderr.write(logs if mark else stderr)
        raise RuntimeError(reason.strip() if mark else f"the Rust bruce exited with {done.returncode}")
    sys.stderr.write(stderr)
    return done.stdout
