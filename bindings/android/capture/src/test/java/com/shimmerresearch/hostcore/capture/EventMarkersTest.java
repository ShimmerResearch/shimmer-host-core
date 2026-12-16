package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.hostcore.logandstream.EventRecord;

/**
 * The event markers' list (bindings/CAPTURE.md, Event markers and audio recording), with no library:
 * the records listed and those the link lost counted; their places on the plot, held to "Checked
 * with no hardware"'s table of cases; the list saved as CSV, held to its table of times; and an
 * event file's records in place of the list until a live record arrives.
 */
public class EventMarkersTest {

	@Rule
	public TemporaryFolder mFolder = new TemporaryFolder();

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

	// --- On the plot --------------------------------------------------------------------------------

	/** The placement table of "Checked with no hardware": a record's ticks, the latest sample's raw Timestamp, where it is drawn. */
	@Test
	public void eachRecordIsPlacedByItsSigned24BitDistanceFromTheLatestSample() {
		double[][] cases = { { 1000000L, 967232L, 13.5 }, { 83616L, 100000L, 12.0 },
				// The timestamp wrapped since; and before the wrap.
				{ 16777472L, 16776960L, 12.515625 }, { 16776960L, 256L, 12.484375 },
				// 0x0123456789AB: only its low 24 bits count.
				{ 1250999896491L, 6782174L, 12.600006103515625 },
				// Half the 24 bits away is the most it can be behind.
				{ 8388608L, 0L, -243.5 } };
		for (double[] c : cases) {
			assertEquals((long) c[0] + " from " + (long) c[1], c[2], EventMarkers.placed((long) c[0], (long) c[1], 12.5), 0);
		}
		assertEquals(-8388608, EventMarkers.ticksFrom(0, 8388608));
		assertEquals(8388607, EventMarkers.ticksFrom(0, 8388607));
	}

	@Test
	public void onlyTheEdgesAndTheLossesOfEdgesAreDrawn() {
		List<Integer> drawn = new ArrayList<Integer>();
		for (int kind = 1; kind <= 4; kind++) {
			if (new EventMarkers.Marker(0, kind, 0, 0, 0, 0, 0, "").drawn()) {
				drawn.add(kind);
			}
		}
		assertEquals(Arrays.asList(EventRecord.EDGE, EventRecord.OVERFLOW), drawn);
	}

	@Test
	public void theLast500MarkersAreKeptInTimeOrderAndPlacedAmongTheSamples() {
		PlotMarkers markers = new PlotMarkers();
		markers.add(13500, "Button pressed", EventRecord.CHANNEL_BUTTON);
		// A record that arrives after packets sampled later than its edge is kept in time order.
		markers.add(12000, "TTL high", EventRecord.CHANNEL_TTL);
		assertEquals("TTL high", markers.all().get(0).label);
		assertEquals(EventRecord.CHANNEL_TTL, markers.all().get(0).channel);
		for (int i = 0; i < PlotMarkers.KEEP; i++) {
			markers.add(20000 + i, "TTL low", EventRecord.CHANNEL_TTL);
		}
		assertEquals(PlotMarkers.KEEP, markers.all().size());
		assertEquals("the oldest went first", 20000, markers.all().get(0).timeMs, 0);
		markers.clear();
		assertTrue(markers.all().isEmpty());

		// Among samples at 10, 20 and 40 ms: in proportion between the two either side, nothing outside.
		double[] times = { 10, 20, 40, 0 };
		assertEquals(0, PlotMarkers.position(times, 3, 10), 0);
		assertEquals(1.5, PlotMarkers.position(times, 3, 30), 0);
		assertEquals(2, PlotMarkers.position(times, 3, 40), 0);
		assertTrue(Double.isNaN(PlotMarkers.position(times, 3, 9.9)));
		assertTrue(Double.isNaN(PlotMarkers.position(times, 3, 40.1)));
		assertTrue(Double.isNaN(PlotMarkers.position(times, 0, 10)));
		assertTrue("a sample with no time places nothing", Double.isNaN(PlotMarkers.position(new double[] { Double.NaN }, 1, 10)));
	}

	@Test
	public void aLabelCloserThan40ToTheOneBeforeIsLeftOut() {
		assertEquals("[true, false, true, false, true, true]",
				Arrays.toString(PlotMarkers.labelled(new float[] { 0, 39, 40, 79.5f, 80, 200 }, 40)));
		assertEquals(0, PlotMarkers.labelled(new float[0], 40).length);
	}

	// --- Save as CSV --------------------------------------------------------------------------------

	/** The time table of "Checked with no hardware": a record's unix_ms and time_utc. */
	@Test
	public void eachRecordsTimeIsItsTicksPlusTheFilesOffsetOver32768() {
		assertEquals("1794821400125.000", EventMarkers.unixMsText(EventMarkers.unixMs(58812707639296L, 0)));
		assertEquals("2026-11-16T09:30:00.125Z", EventMarkers.timeUtc(EventMarkers.unixMs(58812707639296L, 0)));
		assertEquals("1794821400125.031", EventMarkers.unixMsText(EventMarkers.unixMs(58812707639297L, 0)));
		assertEquals("2026-11-16T09:30:00.125Z", EventMarkers.timeUtc(EventMarkers.unixMs(58812707639297L, 0)));
		assertEquals("1794817800125.000", EventMarkers.unixMsText(EventMarkers.unixMs(58812707639296L, -117964800L)));
		assertEquals("2026-11-16T08:30:00.125Z", EventMarkers.timeUtc(EventMarkers.unixMs(58812707639296L, -117964800L)));
	}

	@Test
	public void theCsvIsNamedForItsSourceAndTimeWithARowARecordAndCrlfLineEnds() throws Exception {
		assertEquals("events_live_2026-11-16T09-30-00-125Z.csv", EventMarkers.csvName(EventMarkers.LIVE, 1794821400125L));
		assertEquals("events_file_2026-11-16T09-30-00-125Z.csv", EventMarkers.csvName(EventMarkers.FILE, 1794821400125L));
		assertEquals(Arrays.asList("source", "seq", "type", "event", "channel", "button", "ttl", "flags", "ticks", "unix_ms",
				"time_utc", "dropped"), EventMarkers.CSV_NAMES);

		EventMarkers live = new EventMarkers();
		live.turnedOn();
		live.add(new EventMarkers.Marker(0, EventRecord.INITIAL_STATE, 0, 58812707639000L, EventRecord.CHANNEL_NONE,
				EventRecord.INPUT_TTL, 0, "Initial state"));
		live.add(new EventMarkers.Marker(1, EventRecord.EDGE, EventRecord.FLAG_SYNTHESIZED, 58812707639297L,
				EventRecord.CHANNEL_BUTTON, EventRecord.INPUT_BUTTON | EventRecord.INPUT_TTL, 3, "Button pressed"));
		assertEquals(Arrays.asList("live", "1", "1", "Button pressed", "0", "1", "1", "0x02", "58812707639297",
				"1794821400125.031", "2026-11-16T09:30:00.125Z", "3"), EventMarkers.csvRow(EventMarkers.LIVE, live.listed().get(0), 0));
		File saved = live.saveCsv(mFolder.getRoot(), 1794821400125L);
		assertEquals("events_live_2026-11-16T09-30-00-125Z.csv", saved.getName());
		assertEquals("source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped\r\n"
				+ "live,0,2,Initial state,,0,1,0x00,58812707639000,1794821400115.967,2026-11-16T09:30:00.115Z,0\r\n"
				+ "live,1,1,Button pressed,0,1,1,0x02,58812707639297,1794821400125.031,2026-11-16T09:30:00.125Z,3\r\n",
				new String(CsvFiles.readAll(saved), StandardCharsets.UTF_8));

		// A file's record: its time from the file's offset, the TTL input's channel, a cell with a comma quoted.
		EventMarkers.Marker fromFile = new EventMarkers.Marker(7, EventRecord.EDGE, EventRecord.FLAG_HW_CAPTURE, 58812707639296L,
				EventRecord.CHANNEL_TTL, 0, 0, "TTL low, late");
		assertEquals(Arrays.asList("file", "7", "1", "\"TTL low, late\"", "1", "0", "0", "0x01", "58812707639296",
				"1794817800125.000", "2026-11-16T08:30:00.125Z", "0"), EventMarkers.csvRow(EventMarkers.FILE, fromFile, -117964800L));
	}

	@Test
	public void anEventFilesRecordsReplaceTheListAndALiveRecordClearsThem() throws Exception {
		EventMarkers markers = new EventMarkers();
		markers.turnedOn();
		markers.add(0, 1000, "Initial state");
		List<EventMarkers.Marker> file = Arrays.asList(new EventMarkers.Marker(0, 32768, "Button pressed"),
				new EventMarkers.Marker(1, 65536, "Button released"));
		markers.showFile("000", -117964800L, file);
		assertEquals("000", markers.file());
		assertEquals(Arrays.asList(1, 0), numbers(markers));
		assertTrue(markers.describe(), markers.describe().startsWith("The event file 000: 2 records"));
		File saved = markers.saveCsv(mFolder.getRoot(), 1794821400125L);
		assertEquals("events_file_2026-11-16T09-30-00-125Z.csv", saved.getName());
		String csv = new String(CsvFiles.readAll(saved), StandardCharsets.UTF_8);
		assertTrue(csv, csv.contains("\r\nfile,0,0,Button pressed,,0,0,0x00,32768,"));

		// A live record clears the file's and starts the list afresh.
		markers.add(1, 2000, "Button released");
		assertNull(markers.file());
		assertEquals(Collections.singletonList(1), numbers(markers));
		assertEquals(0, markers.lost());
		assertFalse(markers.describe().startsWith("The event file"));
	}
}
