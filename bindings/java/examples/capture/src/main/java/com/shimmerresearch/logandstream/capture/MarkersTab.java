package com.shimmerresearch.logandstream.capture;

import java.awt.BorderLayout;
import java.awt.FlowLayout;
import java.awt.GridLayout;
import java.util.ArrayList;
import java.util.List;

import javax.swing.JButton;
import javax.swing.JLabel;
import javax.swing.JPanel;
import javax.swing.JScrollPane;
import javax.swing.JTable;
import javax.swing.table.AbstractTableModel;

/**
 * The event markers and audio view of bindings/CAPTURE.md: whether the firmware has the event markers
 * and audio recording, as the two probes asked at READY found; Event markers on and off, each record
 * then listed as it arrives, the newest first, with its sequence number, its time on the device's
 * clock in seconds and what it is in the library's words, and how many records the link lost; Read
 * event status and Read audio status, each shown in the library's words. Each command from READY,
 * and only where its probe said yes. The settings themselves
 * (Button Mode, Record TTL Input, Audio Recording, Sound Level) are in the configuration editor,
 * where the device has them. Over Bluetooth only.
 */
final class MarkersTab extends JPanel {

	private static final long serialVersionUID = 1L;

	private final JLabel has = new JLabel(" ");
	private final JLabel stream = new JLabel(" ");
	private final JLabel eventStatus = new JLabel(" ");
	private final JLabel audioStatus = new JLabel(" ");
	private final JLabel lost = new JLabel(" ");
	private final JButton on = new JButton("Event markers on");
	private final JButton off = new JButton("Event markers off");
	private final JButton readEvents = new JButton("Read event status");
	private final JButton readAudio = new JButton("Read audio status");
	private final JButton clear = new JButton("Clear");
	private final Records records = new Records();
	/** The device whose records are listed, and how many times its list had changed when they were. */
	private Device shown;
	private long listed = -1;

	/** The records listed, as a table: sequence number, time, what it is. */
	private static final class Records extends AbstractTableModel {
		private static final long serialVersionUID = 1L;
		private List<Markers.Row> rows = new ArrayList<Markers.Row>();

		void show(List<Markers.Row> list) {
			rows = list;
			fireTableDataChanged();
		}

		@Override
		public int getRowCount() {
			return rows.size();
		}

		@Override
		public int getColumnCount() {
			return 3;
		}

		@Override
		public String getColumnName(int column) {
			return new String[] { "Sequence", "Time on the device's clock (s)", "Record" }[column];
		}

		@Override
		public Object getValueAt(int row, int column) {
			Markers.Row r = rows.get(row);
			switch (column) {
			case 0:
				return Integer.toString(r.seq);
			case 1:
				return Text.number(r.seconds, 3);
			default:
				return r.text;
			}
		}
	}

	MarkersTab(ShimmerCapture window) {
		super(new BorderLayout());
		on.addActionListener(e -> window.run(d -> d.setEventMarkers(true)));
		off.addActionListener(e -> window.run(d -> d.setEventMarkers(false)));
		readEvents.addActionListener(e -> window.run(Device::readEventStatus));
		readAudio.addActionListener(e -> window.run(Device::readAudioStatus));
		clear.addActionListener(e -> {
			Device d = window.device();
			if (d != null) {
				d.markers.clear();
				list(d);
			}
		});
		JPanel buttons = new JPanel(new FlowLayout(FlowLayout.LEFT));
		buttons.add(on);
		buttons.add(off);
		buttons.add(readEvents);
		buttons.add(readAudio);
		buttons.add(clear);
		JPanel top = new JPanel(new GridLayout(6, 1));
		top.add(has);
		top.add(buttons);
		top.add(stream);
		top.add(eventStatus);
		top.add(audioStatus);
		top.add(lost);
		add(top, BorderLayout.NORTH);
		JTable table = new JTable(records);
		table.getColumnModel().getColumn(0).setMaxWidth(90);
		table.getColumnModel().getColumn(1).setMaxWidth(220);
		add(new JScrollPane(table), BorderLayout.CENTER);
	}

	/** Once a second, and after each command: what the probes found, the results, and which commands may run. */
	void refresh(Device d, Figures f, boolean commandRunning) {
		String why = d != null && d.usb() ? Device.NOT_OVER_USB.get("event markers and audio") : null;
		boolean ready = f != null && f.ready() && !commandRunning && why == null;
		// Each only where its probe said yes.
		boolean markers = f != null && Boolean.TRUE.equals(f.eventMarkers);
		boolean audio = f != null && Boolean.TRUE.equals(f.audio);
		String noMarkers = why != null ? why : f == null || markers ? null : "The firmware has the event markers: " + Text.asked(f.eventMarkers);
		String noAudio = why != null ? why : f == null || audio ? null : "The firmware records audio: " + Text.asked(f.audio);
		for (JButton b : new JButton[] { on, off, readEvents }) {
			b.setEnabled(ready && markers);
			b.setToolTipText(noMarkers);
		}
		readAudio.setEnabled(ready && audio);
		readAudio.setToolTipText(noAudio);
		clear.setEnabled(d != null);
		if (f == null) {
			has.setText("Connect a device over Bluetooth for its event markers and audio recording.");
		} else if (why != null) {
			has.setText("Over USB: " + why);
		} else {
			has.setText("The firmware has the event markers: " + Text.asked(f.eventMarkers) + ". Audio recording: "
					+ Text.asked(f.audio) + ". Their settings are in Configure.");
		}
		stream.setText(f == null || f.eventStream == null ? " "
				: "Event markers: " + (f.eventStream ? "on" : "off") + (f.eventStreamResult == null ? "" : "; " + f.eventStreamResult));
		eventStatus.setText(f == null || f.eventStatus == null ? " " : "Event status: " + f.eventStatus);
		audioStatus.setText(f == null || f.audioStatus == null ? " " : "Audio status: " + f.audioStatus);
		list(d);
	}

	/** The records as they stand, the newest first: ten times a second, so that each is listed as it arrives. */
	void list(Device d) {
		List<Markers.Row> rows = d == null ? new ArrayList<Markers.Row>() : d.markers.rows();
		long changes = d == null ? 0 : d.markers.changes();
		if (d != shown || changes != listed) {
			shown = d;
			listed = changes;
			records.show(rows);
		}
		lost.setText(d == null ? " " : rows.size() + " record(s) listed, the newest first (the last " + Markers.KEEP
				+ " are kept); " + d.markers.lost() + " lost on the link, by the gaps in their sequence numbers");
	}
}
