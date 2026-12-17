package com.shimmerresearch.hostcore.logandstream;

import java.io.IOException;
import java.util.Collections;
import java.util.List;

import com.shimmerresearch.hostcore.Event;

/**
 * An SD data file this library does not read: one from unsupported hardware or firmware, one whose
 * header is cut short, or one logged with SD sync, which is not supported (Consensys PRO
 * imports those). The message is the core's. The reader takes nothing more after it.
 */
public final class SdDataFileException extends IOException {

	private static final long serialVersionUID = 1L;

	private final List<Event> mEventsBefore;

	SdDataFileException(String message, List<Event> eventsBefore) {
		super(message);
		mEventsBefore = Collections.unmodifiableList(eventsBefore);
	}

	/** What the same call produced before the error, in order; usually nothing. */
	public List<Event> getEventsBefore() {
		return mEventsBefore;
	}
}
