package com.shimmerresearch.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * A payload a Verisense sent, read by the shimmer-logandstream library ({@link VerisenseMessages#parsePayload}):
 * every kind the same way, as named fields. {@link #fields} are the payload's own; each of
 * {@link #entries} is one of its entries (a record buffer, an event-log entry, a bank of the flash
 * lookup table, a bank index). A field is a number or text, named as the library names it in every
 * binding ("battery_level_millivolts", "verisense_id"); a field the payload does not hold (a status
 * too short for it, say) is not there. A flag is 1 or 0; an enum's value is text, its name as the
 * Java driver and the firmware write it ("CHARGING", "BATTERY_VOLTAGE").
 */
public final class VerisensePayload {

	/** The payloads the library reads, each with its C ABI code (SHIMMER_VERISENSE_PAYLOAD_). */
	public enum Kind {
		/** The STATUS and STATUS2 responses. */
		STATUS(1),
		/** With what its board decides: the charger chip and whether the battery is a fixed LiPo. */
		PRODUCTION_CONFIG(2),
		TIME(3),
		PENDING_EVENTS(4),
		RWC_SCHEDULE(5),
		/** An entry per buffer. */
		RECORD_BUFFER_DETAILS(6),
		/** An entry per event. */
		EVENT_LOG(7),
		/** The tail and head, and an entry per bank. */
		FLASH_LOOKUP_TABLE(8),
		/** An entry per bank index. */
		CRC_ERROR_BANK_INDEXES(9),
		BLE_LINK_PARAMETERS(10);

		final int code;

		Kind(int code) {
			this.code = code;
		}
	}

	/** Named fields, in the order the library gives them: each a number or text. */
	public static final class Record {
		private final Map<String, Object> mFields;

		Record(Map<String, Object> fields) {
			mFields = Collections.unmodifiableMap(fields);
		}

		/** The fields' names, in order. */
		public List<String> keys() {
			return Collections.unmodifiableList(new ArrayList<String>(mFields.keySet()));
		}

		/** Whether the payload holds this field. */
		public boolean has(String key) {
			return mFields.containsKey(key);
		}

		/** Whether this field is text rather than a number. */
		public boolean isText(String key) {
			return field(key) instanceof String;
		}

		/**
		 * A number field's value.
		 *
		 * @throws IllegalArgumentException for a field the payload does not hold, or a text one
		 */
		public double number(String key) {
			Object value = field(key);
			if (!(value instanceof Double)) {
				throw new IllegalArgumentException(key + " is text, not a number");
			}
			return (Double) value;
		}

		/**
		 * A text field's value.
		 *
		 * @throws IllegalArgumentException for a field the payload does not hold, or a number one
		 */
		public String text(String key) {
			Object value = field(key);
			if (!(value instanceof String)) {
				throw new IllegalArgumentException(key + " is a number, not text");
			}
			return (String) value;
		}

		private Object field(String key) {
			Object value = mFields.get(key);
			if (value == null) {
				throw new IllegalArgumentException("the payload holds no " + key);
			}
			return value;
		}

		@Override
		public String toString() {
			return mFields.toString();
		}
	}

	public final Kind kind;
	/** The payload's own fields. */
	public final Record fields;
	/** Its entries, each a record of fields; empty for a payload without. */
	public final List<Record> entries;

	VerisensePayload(Kind kind, Record fields, List<Record> entries) {
		this.kind = kind;
		this.fields = fields;
		this.entries = Collections.unmodifiableList(entries);
	}

	/** Builds a record from a field map, for {@link VerisenseMessages}. */
	static Record record(LinkedHashMap<String, Object> fields) {
		return new Record(fields);
	}
}
