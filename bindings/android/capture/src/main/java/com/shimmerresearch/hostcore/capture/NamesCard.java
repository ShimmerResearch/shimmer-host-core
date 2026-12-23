package com.shimmerresearch.hostcore.capture;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamSession;
import com.shimmerresearch.hostcore.logandstream.NamePlatform;
import com.shimmerresearch.hostcore.logandstream.Names;
import com.shimmerresearch.hostcore.logandstream.NamesResult;

/**
 * The names view's state (bindings/CAPTURE.md, The names): the record read and the platform that
 * wrote it, the four names edited (each previewed as the device will show it), written and read
 * back, the stock names restored, the reboot on disconnect armed. The library does the work. Its
 * calls block: off the main thread.
 */
final class NamesCard {

	/** The fields, as the library numbers them, and their labels. */
	static final int[] FIELDS = { Names.BT_CLASSIC, Names.BLE, Names.USB_PRODUCT, Names.USB_MANUFACTURER };
	static final String[] LABELS = { "Bluetooth Classic", "BLE", "USB product", "USB manufacturer" };

	/** What the library says of a name as typed. */
	static final class Check {
		final int limit;
		/** Why the device would not take it; null if it would. */
		final String problem;
		/** The name it makes on this device. */
		final String preview;

		Check(int limit, String problem, String preview) {
			this.limit = limit;
			this.problem = problem;
			this.preview = preview;
		}
	}

	final Device device;
	/** The names as typed. */
	volatile Names typed = new Names("", "", "", "");
	/** The record last read, or read back; null before. */
	volatile Names record;
	/** Whether that record is one the firmware takes (it uses its stock names otherwise). */
	volatile Boolean valid;
	/** The platform that wrote that record, as its flags give it, valid or not; null before one is read. */
	volatile NamePlatform platform;
	/** The last result's message. */
	volatile String result;

	NamesCard(Device device) {
		this.device = device;
	}

	/** What the library says of one name as typed: its limit, why not, the name it makes. */
	Check check(int field) {
		String text = typed.get(field);
		Check c = device.query(p -> new Check(p.nameLimit(field), p.nameProblem(field, text), p.namePreview(field, text)));
		return c == null ? new Check(0, "not connected", "") : c;
	}

	/** The record is read, and every name as typed is one the device takes. */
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

	/** Whether the record holds this hardware's stock names. */
	boolean stock() {
		Names r = record;
		if (r == null) {
			return false;
		}
		for (int f : FIELDS) {
			String stock = device.query(p -> p.stockName(f));
			if (stock == null || !stock.equals(r.get(f))) {
				return false;
			}
		}
		return true;
	}

	/** What the record is, in words: the stock names, the device's own, or not valid. */
	String describe() {
		if (record == null) {
			return "not read";
		}
		if (Boolean.FALSE.equals(valid)) {
			return "not valid: the device uses its stock names";
		}
		return stock() ? "the stock names" : "the device's own names";
	}

	/** Who wrote the record, once one is read: "Written by: Shimmer3R"; null before. */
	String writtenBy() {
		String name = Text.namePlatformName(platform);
		return name == null ? null : "Written by: " + name;
	}

	/** Reads the record into the fields. What failed, or null. */
	String read() {
		return namesCall("read the names", LogAndStreamSession::readNames);
	}

	/** Writes the names as typed and reads them back. What failed, or null. */
	String write() {
		Names names = typed;
		return namesCall("write the names", s -> s.writeNames(names));
	}

	/** Writes the stock names and reads them back. What failed, or null. */
	String restoreStock() {
		return namesCall("restore the stock names", LogAndStreamSession::restoreStockNames);
	}

	/** Arms the reboot on disconnect. What failed, or null. */
	String armReboot() {
		Event e = device.await("arm the reboot on disconnect", x -> x.type == Event.Type.COMMAND_RESULT, Device.STEP_MS,
				s -> s.setRebootOnDisconnect(true));
		if (e == null) {
			result = "no answer";
			return result;
		}
		result = e.message;
		return e.values[0] == 1 ? null : (e.message == null ? "not done" : e.message);
	}

	private String namesCall(String what, java.util.function.Consumer<LogAndStreamSession> call) {
		Event e = device.await(what, x -> x.type == Event.Type.NAMES_RESULT, Device.WRITE_MS, call);
		if (e == null) {
			result = "no answer";
			return result;
		}
		result = e.message;
		Names read = device.query(LogAndStreamProtocol::getNames);
		if (read != null) {
			record = read;
			valid = device.query(LogAndStreamProtocol::getNamesValid);
			platform = device.query(LogAndStreamProtocol::getNamesPlatform);
			typed = read;
		}
		return NamesResult.of(e).complete ? null : (e.message == null ? "not done" : e.message);
	}
}
