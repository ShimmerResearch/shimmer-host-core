package com.shimmerresearch.hostcore.verisense;

import java.util.Collections;
import java.util.List;

import com.shimmerresearch.hostcore.FieldRecord;

/**
 * A payload a Verisense sent, read by the shimmer-host-core library ({@link VerisenseMessages#parsePayload}):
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

	public final Kind kind;
	/** The payload's own fields. */
	public final FieldRecord fields;
	/** Its entries, each a record of fields; empty for a payload without. */
	public final List<FieldRecord> entries;

	VerisensePayload(Kind kind, FieldRecord fields, List<FieldRecord> entries) {
		this.kind = kind;
		this.fields = fields;
		this.entries = Collections.unmodifiableList(entries);
	}
}
