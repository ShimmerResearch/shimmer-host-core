//! What more than one family uses, and nothing else: the `$` frame and its CRC-16, records of
//! named fields, a link's state and the clocks, a battery's reading, inertial calibration's
//! maths, a configuration's setting, a factory test's verdict, the reconnect policy, the clock-drift
//! monitor, and the rule for a name read off a card. `common` imports no family (`tests/library/family_dependencies.rs`).

pub mod battery;
pub mod clock_drift;
pub mod crc;
pub mod factory_test;
pub mod file_name;
pub mod frame;
pub mod kinematic;
pub mod lsl;
pub mod maths;
pub mod reconnect;
pub mod record;
pub mod setting;
pub mod state;
pub mod time;
