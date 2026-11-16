package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

/** The plot's panels: each row of bindings/CAPTURE.md's table, the same cases as the Python app's. */
public class PanelsTest {

	@Test
	public void eachChannelIsDrawnInItsPanel() {
		String[][] cases = {
				{ "Accel_LN_X", "Low-noise accel" }, { "Accel_WR_Z", "Wide-range accel" }, { "Gyro_Y", "Gyro" },
				{ "Mag_X", "Mag" }, { "Battery", "Battery" }, { "Pressure_BMP390", "Pressure" },
				{ "Temperature_BMP390", "Temperature" }, { "Skin_Temperature", "Temperature" },
				{ "Int_Exp_A12", "ADC" }, { "Ext_Exp_A7", "ADC" }, { "ExG1_CH1_24BIT", "ExG" },
				{ "ExG2_CH2_16BIT", "ExG" }, { "Test_CHIP1_CH1_24BIT", "ExG" }, { "ECG_LL-RA_24BIT", "ExG" },
				{ "EMG_CH1_24BIT", "ExG" }, { "GSR_Skin_Resistance", "GSR" }, { "PPG_A13", "PPG" },
				{ "PPG1_A12", "PPG" }, { "Batt_Percentage", "Other" }, { "Ext_Exp_A", "Other" },
				{ "Sound_Level", "Sound level" } };
		for (String[] c : cases) {
			assertEquals(c[0], c[1], Panels.of(c[0]));
		}
	}

	@Test
	public void theExgStatusBytesAreNotExgSignals() {
		assertEquals("Other", Panels.of("ExG1_Status1"));
		assertEquals("Other", Panels.of("ECG_Status2"));
	}

	@Test
	public void theTimestampsAndReceptionFiguresAreNotPlotted() {
		assertNull(Panels.of("Timestamp"));
		assertNull(Panels.of("System_Timestamp"));
		assertNull(Panels.of("System_Timestamp_Plot"));
		assertNull(Panels.of("Packet_Reception_Rate_Trial"));
		assertNull(Panels.of("Packet_Reception_Rate_Current"));
	}

	@Test
	public void everyPanelIsListedOnce() {
		assertEquals(13, Panels.ALL.length);
		assertEquals("Other", Panels.ALL[Panels.ALL.length - 1]);
	}
}
