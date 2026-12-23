package com.shimmerresearch.hostcore.capture;

import com.shimmerresearch.hostcore.logandstream.NamePlatform;
import com.shimmerresearch.hostcore.logandstream.Names;

/**
 * The names view's state (bindings/CAPTURE.md, "The names"): the record read and the platform that
 * wrote it, the four names edited (each previewed as the device will show it), written and read
 * back, the stock names restored, the reboot on disconnect armed. The library does the work, over
 * Bluetooth or through the dock's memory calls over USB. Its calls block; the view runs them off the
 * Swing thread.
 */
final class NamesCard {

	/** The fields, in the view's order, and their names. */
	static final int[] FIELDS = { Names.BT_CLASSIC, Names.BLE, Names.USB_PRODUCT, Names.USB_MANUFACTURER };
	static final String[] FIELD_NAMES = { "Bluetooth Classic", "BLE", "USB product", "USB manufacturer" };

	final Device device;
	/** The names as typed. */
	volatile Names typed = new Names("", "", "", "");
	/** The record last read, or read back; null before. */
	private volatile Names record;
	private volatile Boolean valid;
	/** The platform that wrote the record read, valid or not; null before one is read. */
	private volatile NamePlatform platform;
	/** The last result, and whether it was done. */
	private volatile String result;
	private volatile boolean resultComplete;

	NamesCard(Device device) {
		this.device = device;
	}

	Names record() {
		return record;
	}

	String result() {
		return result;
	}

	boolean resultComplete() {
		return resultComplete;
	}

	/** What the library says of a name as typed: its limit, why not (null if the device takes it), the name it makes. */
	static final class Check {
		final int limit;
		final String problem;
		final String preview;

		Check(int limit, String problem, String preview) {
			this.limit = limit;
			this.problem = problem;
			this.preview = preview;
		}
	}

	Check check(int field) {
		String text = typed.get(field);
		return new Check(device.nameLimit(field), device.nameProblem(field, text), device.namePreview(field, text));
	}

	/** Once read, while every name as typed is one the device takes. */
	boolean writable() {
		if (record == null) {
			return false;
		}
		for (int f : FIELDS) {
			if (check(f).problem != null) {
				return false;
			}
		}
		return true;
	}

	/** Whether the record holds this hardware's stock names, its own, or one not valid, in words. */
	String kind() {
		Names r = record;
		if (r == null) {
			return "not read";
		}
		if (Boolean.FALSE.equals(valid)) {
			return "not valid: the device uses its stock names";
		}
		return stock() ? "the stock names" : "the device's own";
	}

	/** Who wrote the record, as the view shows it once one is read ("Written by: Shimmer3R"); null before. */
	String writtenBy() {
		String name = Text.namePlatformName(platform);
		return name == null ? null : "Written by: " + name;
	}

	boolean stock() {
		Names r = record;
		if (r == null) {
			return false;
		}
		for (int f : FIELDS) {
			if (!r.get(f).equals(device.stockName(f))) {
				return false;
			}
		}
		return true;
	}

	/** Reads the record into the fields. What failed, or null. */
	String read() {
		return took(device.readNames());
	}

	/** Writes the names as typed and reads them back. What failed, or null. */
	String write() {
		return took(device.writeNames(typed));
	}

	/** Writes this hardware's stock names and reads them back. What failed, or null. */
	String restoreStock() {
		return took(device.restoreStockNames());
	}

	/** Arms the reboot on disconnect. What failed, or null. */
	String armReboot() {
		String problem = device.armRebootOnDisconnect();
		result = problem == null ? "the reboot on disconnect armed: the device takes its names when the link drops" : problem;
		resultComplete = problem == null;
		return problem;
	}

	private String took(String problem) {
		record = device.names();
		valid = device.namesValid();
		platform = device.namesPlatform();
		if (record != null) {
			typed = record;
		}
		result = problem == null ? "done" : problem;
		resultComplete = problem == null;
		return problem;
	}
}
