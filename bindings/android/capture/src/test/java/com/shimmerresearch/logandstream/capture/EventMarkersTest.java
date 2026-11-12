package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

import org.junit.Test;

/** The event markers' list (bindings/CAPTURE.md, Event markers and audio recording), with no library. */
public class EventMarkersTest {

	private static List<Integer> numbers(EventMarkers markers) {
		List<Integer> numbers = new ArrayList<Integer>();
		for (EventMarkers.Marker m : markers.listed()) {
			numbers.add(m.seq);
		}
		return numbers;
	}

	@Test
	public void theRecordsAreListedTheNewestFirstWithNoneLostWhileTheirNumbersFollow() {
		EventMarkers markers = new EventMarkers();
		markers.turnedOn();
		markers.add(0, 1000, "Initial state");
		markers.add(1, 2000, "Button pressed");
		markers.add(2, 3000, "Button released");
		assertEquals(Arrays.asList(2, 1, 0), numbers(markers));
		assertEquals("Button released", markers.listed().get(0).text);
		assertEquals(0, markers.lost());
	}

	@Test
	public void aGapInTheSequenceNumbersCountsTheRecordsTheLinkLost() {
		EventMarkers markers = new EventMarkers();
		markers.turnedOn();
		markers.add(0, 1000, "Initial state");
		markers.add(1, 2000, "Button pressed");
		markers.add(4, 5000, "TTL high");
		assertEquals(2, markers.lost());
		markers.add(5, 6000, "TTL low");
		markers.add(7, 8000, "Button pressed");
		assertEquals(3, markers.lost());
		assertEquals(Arrays.asList(7, 5, 4, 1, 0), numbers(markers));
		assertTrue(markers.describe(), markers.describe().startsWith("5 records, 3 lost by the link\n#7  "));
	}

	@Test
	public void theNumbersStartFromNoughtWhenTheMarkersAreTurnedOnSoAFirstRecordPastItCountsToo() {
		EventMarkers markers = new EventMarkers();
		markers.turnedOn();
		markers.add(2, 3000, "Button released");
		assertEquals(2, markers.lost());
		// Turned on again, the device numbers from 0 again: that is no gap.
		markers.turnedOn();
		markers.add(0, 9000, "Initial state");
		assertEquals(2, markers.lost());
		assertEquals(Arrays.asList(0, 2), numbers(markers));
	}

	@Test
	public void theNumbersWrapFrom65535ToNoughtWithNothingLost() {
		EventMarkers markers = new EventMarkers();
		markers.turnedOn();
		markers.add(0, 1000, "Initial state");
		markers.clear();
		// Clear keeps the number expected next: 65534 after 0 is 65533 lost, cleared here to count from the wrap.
		markers.add(65534, 2000, "TTL high");
		markers.clear();
		markers.add(65535, 3000, "TTL low");
		markers.add(0, 4000, "TTL high");
		markers.add(1, 5000, "TTL low");
		assertEquals(0, markers.lost());
		assertEquals(Arrays.asList(1, 0, 65535), numbers(markers));
	}

	@Test
	public void aGapAcrossTheWrapCountsTheRecordsLost() {
		EventMarkers markers = new EventMarkers();
		markers.turnedOn();
		markers.add(65533, 1000, "TTL high");
		markers.clear();
		// 65534, 65535, 0 and 1 never came.
		markers.add(2, 2000, "TTL low");
		assertEquals(4, markers.lost());
		// 65535 expected after 65534, and 0 came: one lost.
		markers.clear();
		markers.add(65534, 3000, "TTL high");
		markers.clear();
		markers.add(0, 4000, "TTL low");
		assertEquals(1, markers.lost());
	}

	@Test
	public void atMostTheLast200AreListed() {
		EventMarkers markers = new EventMarkers();
		markers.turnedOn();
		for (int i = 0; i < 250; i++) {
			markers.add(i, i * 100L, "TTL high");
		}
		List<Integer> numbers = numbers(markers);
		assertEquals(EventMarkers.KEEP, numbers.size());
		assertEquals(Integer.valueOf(249), numbers.get(0));
		assertEquals(Integer.valueOf(50), numbers.get(199));
		assertEquals(0, markers.lost());
	}

	@Test
	public void clearEmptiesTheListAndItsCountOfLostRecords() {
		EventMarkers markers = new EventMarkers();
		markers.turnedOn();
		markers.add(3, 1000, "Button pressed");
		int before = markers.changes();
		markers.clear();
		assertEquals(0, markers.listed().size());
		assertEquals(0, markers.lost());
		assertTrue(markers.changes() != before);
		assertEquals("0 records, 0 lost by the link", markers.describe());
		// The numbers carry on: the next record follows the one cleared.
		markers.add(4, 2000, "Button released");
		assertEquals(0, markers.lost());
	}

	@Test
	public void aRecordsTimeIsItsTicksAt32768ASecondInSeconds() {
		EventMarkers.Marker m = new EventMarkers.Marker(2, 32768L * 10 + 16384, "Button pressed");
		assertEquals(10.5, m.seconds(), 0);
		assertEquals("#2  10.500 s  Button pressed", m.line());
	}
}
