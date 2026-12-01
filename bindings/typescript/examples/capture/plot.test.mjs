// Which panel each channel is drawn in (common/plot.js): the library's channel names, one panel per
// sensor, a Shimmer3R's high-g accelerometer and second magnetometer with panels of their own.
//
//   node --test examples/capture/plot.test.mjs        (from bindings/typescript)

import assert from "node:assert/strict";
import { test } from "node:test";

import { PLOT_GROUPS, groupForField, isPlottedField } from "./common/plot.js";

test("each of a Shimmer3R's inertial sensors has its own panel, the high-g accelerometer and the second magnetometer included", () => {
  const panels = {
    Accel_LN_X: "LN_ACCEL",
    Accel_WR_Z: "WR_ACCEL",
    Accel_HighG_X: "HIGHG_ACCEL",
    Accel_HighG_Y: "HIGHG_ACCEL",
    Accel_HighG_Z: "HIGHG_ACCEL",
    Gyro_Y: "GYRO",
    Mag_X: "MAG",
    Mag_Alt_X: "ALT_MAG",
    Mag_Alt_Z: "ALT_MAG",
    Pressure_BMP280: "PRESSURE",
    Sound_Level: "SOUND_LEVEL",
    Something_New: "OTHER",
  };
  for (const [name, group] of Object.entries(panels)) assert.equal(groupForField(name), group, name);
});

test("meta columns including RealTime are excluded from plot traces", () => {
  for (const name of ["Timestamp", "RealTime", "System_Timestamp", "Batt_Percentage", "Event_Marker", "GSR_Range"]) {
    assert.equal(isPlottedField(name), false, name);
  }
  assert.equal(isPlottedField("Accel_LN_X"), true);
});

test("every panel a channel can land in is listed, once, with a title, and the high-g and second magnetometer follow their families", () => {
  const ids = PLOT_GROUPS.map((g) => g.id);
  assert.equal(new Set(ids).size, ids.length);
  for (const id of ["HIGHG_ACCEL", "ALT_MAG", "OTHER"]) assert.ok(ids.includes(id), id);
  assert.ok(PLOT_GROUPS.every((g) => g.label.length > 0));
  assert.ok(ids.indexOf("HIGHG_ACCEL") === ids.indexOf("WR_ACCEL") + 1);
  assert.ok(ids.indexOf("ALT_MAG") === ids.indexOf("MAG") + 1);
});
