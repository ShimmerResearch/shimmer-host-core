//! A battery's reading: the three-byte reply a Shimmer3's or Shimmer3R's GET_VBATT and a
//! dock's BAT_VALUE give, which a NeuroLynQ node gives too, and the LiPo curve from volts to
//! percent that a Verisense's ADC channel also uses (ShimmerBattStatusDetails).

use crate::common::maths::math_pow;

/// ShimmerBattStatusDetails.BATTERY_ERROR_VOLTAGE: above it, a reading is not a battery's.
pub(crate) const BATTERY_ERROR_VOLTS: f64 = 4.5;

/// ShimmerBattStatusDetails.calculateBattPercentage: a 4th-order fit, clamped to 0..100.
pub(crate) fn battery_percentage(mut volts: f64) -> f64 {
    if volts > (4.167 + 0.2) {
        volts = 4.167;
    } else if volts < (3.2 - 0.2) {
        volts = 3.2;
    }
    let pct = (1109.739792 * math_pow(volts, 4)) - (17167.12674 * math_pow(volts, 3))
        + (99232.71686 * math_pow(volts, 2))
        - (253825.397 * volts)
        + 242266.0527;
    // As Java's ifs: NaN passes through.
    pct.clamp(0.0, 100.0)
}

/// GET_VBATT's reply, `[adc LSB][adc MSB][charger status]`, as the Java driver's
/// ShimmerBattStatusDetails reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatteryStatus {
    pub adc: u16,
    pub volts: f64,
    /// The charge in percent; -1 if the reading is not a battery's (above 4.5 V).
    pub percent: f64,
    /// The charger's status byte, as the firmware sends it.
    pub charger_status: u8,
}

impl BatteryStatus {
    /// From the reply's three bytes.
    pub fn from_reply(reply: &[u8]) -> Self {
        let adc = u16::from_le_bytes([reply[0], reply[1]]);
        let volts = battery_volts(adc);
        BatteryStatus {
            adc,
            volts,
            percent: if volts <= BATTERY_ERROR_VOLTS {
                battery_percentage(volts)
            } else {
                -1.0
            },
            charger_status: reply[2],
        }
    }

    /// ShimmerBattStatusDetails.setChargingStatus's text for the charger's status byte.
    pub fn charging_text(&self) -> &'static str {
        if self.volts > BATTERY_ERROR_VOLTS {
            return "checking";
        }
        match self.charger_status {
            0xC0 => "charging suspended",
            0x40 => "fully charged",
            0x80 => "charging",
            0x00 => "bad battery",
            0xFF => "unknown",
            _ => "error",
        }
    }

    /// As the C ABI gives them, in this order: volts, percent, and the charger's status byte.
    pub fn values(&self) -> [f64; 3] {
        [self.volts, self.percent, f64::from(self.charger_status)]
    }

    /// One line, e.g. "3.93 V, 76.7 %, charging suspended".
    pub fn summary(&self) -> String {
        let percent = if self.percent < 0.0 {
            "unknown %".to_string()
        } else {
            format!("{:.1} %", self.percent)
        };
        format!("{:.2} V, {}, {}", self.volts, percent, self.charging_text())
    }
}

/// The battery's ADC counts to volts: SensorADC.calibrateU12AdcValueToMillivolts with a 3.0 V
/// reference, then the driver's divider of 1.988.
pub(crate) fn battery_volts(adc: u16) -> f64 {
    let millivolts = (f64::from(adc) - 0.0) * ((3000.0 / 1.0) / 4095.0);
    (millivolts * 1.988) / 1000.0
}
