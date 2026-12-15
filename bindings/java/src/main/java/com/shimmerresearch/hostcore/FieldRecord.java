package com.shimmerresearch.hostcore;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Named fields, in the order the library gives them: each a number or text. The library's readers
 * give their results as these: a Verisense's payloads, data blocks and files, a factory test report
 * and its tests, and the records of a file the firmware wrote beside an SD data file. A field is
 * named as the library names it in every binding ("battery_level_millivolts", "verisense_id"); a
 * field the record does not hold is not there. Immutable.
 */
public final class FieldRecord {
	private final Map<String, Object> mFields;

	/**
	 * The fields given, in their order: each value a {@link Double} or a {@link String}. The map is
	 * copied.
	 */
	public FieldRecord(Map<String, Object> fields) {
		mFields = Collections.unmodifiableMap(new LinkedHashMap<String, Object>(fields));
	}

	/** The fields' names, in order. */
	public List<String> keys() {
		return Collections.unmodifiableList(new ArrayList<String>(mFields.keySet()));
	}

	/** Whether the record holds this field. */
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
	 * @throws IllegalArgumentException for a field the record does not hold, or a text one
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
	 * @throws IllegalArgumentException for a field the record does not hold, or a number one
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
