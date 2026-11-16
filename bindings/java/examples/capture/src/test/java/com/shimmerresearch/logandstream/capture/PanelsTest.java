package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

/** The plot's panels, row by row as bindings/CAPTURE.md's panel table has them. */
public class PanelsTest {

	@Test
	public void eachRowOfTheSpecsPanelTableTakesItsChannels() {
		assertEquals("Low-noise accel", Panels.of("Accel_LN_X"));
		assertEquals("Wide-range accel", Panels.of("Accel_WR_Z"));
		assertEquals("Gyro", Panels.of("Gyro_Y"));
		assertEquals("Mag", Panels.of("Mag_X"));
		assertEquals("Battery", Panels.of("Battery"));
		assertEquals("Pressure", Panels.of("Pressure_BMP390"));
		assertEquals("Temperature", Panels.of("Temperature_BMP390"));
		assertEquals("Temperature", Panels.of("Skin_Temperature"));
		assertEquals("ADC", Panels.of("Int_Exp_A12"));
		assertEquals("ADC", Panels.of("Ext_Exp_A7"));
		assertEquals("ExG", Panels.of("ExG1_CH1_24BIT"));
		assertEquals("ExG", Panels.of("ExG2_CH2_16BIT"));
		assertEquals("ExG", Panels.of("Test_CHIP1_CH1_24BIT"));
		assertEquals("ExG", Panels.of("ECG_LL-RA_24BIT"));
		assertEquals("ExG", Panels.of("EMG_CH1_24BIT"));
		assertEquals("GSR", Panels.of("GSR_Skin_Conductance"));
		assertEquals("PPG", Panels.of("PPG_A13"));
		assertEquals("PPG", Panels.of("PPG1_A13"));
	}

	@Test
	public void theExgStatusBytesAndAnythingElseGoToOther() {
		assertEquals("Other", Panels.of("ECG_EMG_Status1"));
		assertEquals("Other", Panels.of("ExG1_Status2"));
		assertEquals("Other", Panels.of("Batt_Percentage"));
		assertEquals("Other", Panels.of("Accel_HighG_X"));
		assertEquals("Other", Panels.of("Int_Exp_A12_Extra"));
		assertEquals("Other", Panels.of("Event_Marker"));
	}

	@Test
	public void theSoundLevelHasAPanelOfItsOwn() {
		// A Shimmer3R's, alone: a few dB of change would be lost on an axis shared with the battery's percentage
		assertEquals("Sound level", Panels.of("Sound_Level"));
		assertEquals("Sound level", Panels.ALL.get(Panels.ALL.size() - 2));
	}

	@Test
	public void theTimestampsAndTheReceptionFiguresAreNotPlotted() {
		assertNull(Panels.of("Timestamp"));
		assertNull(Panels.of("System_Timestamp"));
		assertNull(Panels.of("System_Timestamp_Plot"));
		assertNull(Panels.of("Packet_Reception_Rate_Trial"));
		assertNull(Panels.of("Packet_Reception_Rate_Current"));
	}
}
