# The core and the Python binding on Linux at `python-v0.1.0`: an Ubuntu 26.04 VM

- **When:** 2026-12-14
- **Commit:** `86953532` (the `python-v0.1.0` tag), copied into the VM as a git bundle of the tag
- **Where:** a VirtualBox 7.0 VM on a Windows 11 laptop (Windows' Hyper-V on, so VirtualBox runs
  on it): Ubuntu Server 26.04.1 LTS, kernel 7.0.0-48-generic, x86_64; 4 virtual CPUs, then 2 (below), 4 GB
- **Toolchains:** Rust 1.99.0 from `rust-toolchain.toml`, with clippy; gcc 15.2.0; Python 3.14.4
  in a venv with pytest 9.2.0 and, from the second run on, pyserial 3.5
- **Hardware:** none. The laptop's Bluetooth cannot be given to the VM, so the HIL waits for a
  USB Bluetooth adapter

## Tests

| Run | Result |
|---|---|
| `cargo test --release` (4 CPUs) | 1,989 passed, 0 failed |
| `cargo clippy --release --all-targets -- -D warnings` (4 CPUs) | clean |
| `cargo build --release` (4 CPUs) | built |
| Python, `python -m pytest -q` in `bindings/python`, 4 CPUs, pytest only | **failed** 2: 677 passed, 7 skipped |
| The same, 4 CPUs, pyserial added | **failed** 2: 677 passed, 7 skipped |
| The two failing tests alone, 5 times, 4 CPUs | **failed** in 3 of 5 runs |
| The two failing tests alone, 5 times, 2 CPUs | passed, 5 of 5 |
| Python, `python -m pytest -q`, 2 CPUs, pyserial | passed: 679, 7 skipped |

The 7 skipped are the Capture window's tests: PySide6 is not installed.

## Findings

- **`test_a_serial_port_that_opens_after_its_link_was_closed_is_closed`** (`test_capture_reconnect.py`)
  failed only for want of pyserial (`ModuleNotFoundError: No module named 'serial'`). It is the
  `capture` extra's, and passed once pyserial was installed.
- **Two tests that time the wall clock failed on 4 CPUs, intermittently, and passed on 2.**
  `test_session.py::test_streaming_for_a_second_returns_its_samples_and_stops` returned 147
  samples from a 1 s stream (35 to 70 expected), and
  `test_capture_reconnect.py::test_a_try_whose_link_never_opens_is_ended_and_does_not_hold_up_the_next`
  connected on a later try than the second. With 4 CPUs the VM's CPUs stalled: the kernel logged
  soft lockups of 23 to 37 s during the build, and a 5 ms sleep took a median 9.4 ms, 99th
  percentile 80.6 ms and at most 176 ms at idle. With 2 CPUs: 6.0 ms, 9.8 ms and 63.3 ms. The
  failures follow the VM's clock, not Linux: nothing in either test is platform-specific.

## Not run

- The HIL: no Bluetooth in the VM yet, and the Python HIL has no USB item.
- The Capture window's tests (PySide6), and a Linux wheel (manylinux).
