package com.shimmerresearch.hostcore.capture;

import java.awt.BorderLayout;
import java.awt.FlowLayout;
import java.awt.GridLayout;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;

import javax.swing.BorderFactory;
import javax.swing.BoxLayout;
import javax.swing.JButton;
import javax.swing.JComboBox;
import javax.swing.JLabel;
import javax.swing.JPanel;
import javax.swing.JTextField;

import com.shimmerresearch.hostcore.logandstream.Calibration;

/**
 * The calibration view of bindings/CAPTURE.md: each inertial sensor's calibration at each range, as
 * the library reads them, listed afresh after every configuration or calibration write. Chosen by
 * sensor and range (the range in use marked so, and chosen first); the offset, sensitivity and
 * alignment of the calibration in force, and whether it is the device's own or the defaults; the
 * library's warning, where it gives one (a Shimmer3's low-noise accelerometer still on the pre-2025
 * default), which leaves the values as stored. Write
 * writes the values as edited; Put the defaults in fills in the defaults, to write; Revert the
 * calibration in force again.
 */
final class CalibrationTab extends JPanel {

	private static final long serialVersionUID = 1L;
	private static final String AFTER_CONFIGURATION = "The device rebuilds its calibrations from its configuration when a "
			+ "configuration is written: write a calibration after a configuration, not before.";

	/** A sensor or a range in a list, by its label. */
	private static final class Item {
		final int value;
		final String label;

		Item(int value, String label) {
			this.value = value;
			this.label = label;
		}

		@Override
		public String toString() {
			return label;
		}
	}

	private final ShimmerCapture window;
	private final JComboBox<Item> sensor = new JComboBox<Item>();
	private final JComboBox<Item> range = new JComboBox<Item>();
	private final JLabel state = new JLabel(" ");
	private final JLabel result = new JLabel("not written");
	/** The library's calibration warnings (calibrationWarnings), shown while there are any. */
	private final JLabel warning = new JLabel(" ");
	private final JTextField[] inputs = new JTextField[15];
	private final JButton write = new JButton("Write");
	private final JButton defaults = new JButton("Put the defaults in");
	private final JButton revert = new JButton("Revert");
	private List<Calibration> calibrations = Collections.emptyList();
	private Map<String, Long> inUse = Collections.emptyMap();
	private Device device;
	private int writesTaken = -1;
	private boolean filling;
	private Integer writingFrom;

	CalibrationTab(ShimmerCapture window) {
		super(new BorderLayout());
		this.window = window;
		JPanel choose = new JPanel(new FlowLayout(FlowLayout.LEFT));
		choose.add(new JLabel("Sensor"));
		choose.add(sensor);
		choose.add(new JLabel("Range"));
		choose.add(range);
		sensor.addActionListener(e -> {
			if (!filling) {
				fillRanges(false);
			}
		});
		range.addActionListener(e -> {
			if (!filling) {
				showChosen();
			}
		});

		JPanel values = new JPanel();
		values.setLayout(new BoxLayout(values, BoxLayout.Y_AXIS));
		values.add(part("Offset (raw counts)", 0, 3));
		values.add(part("Sensitivity (counts per unit)", 3, 3));
		values.add(part("Alignment, row 1", 6, 3));
		values.add(part("Alignment, row 2", 9, 3));
		values.add(part("Alignment, row 3", 12, 3));

		write.addActionListener(e -> write());
		defaults.addActionListener(e -> fill(true));
		revert.addActionListener(e -> fill(false));
		JPanel buttons = new JPanel(new FlowLayout(FlowLayout.LEFT));
		buttons.add(write);
		buttons.add(defaults);
		buttons.add(revert);
		buttons.add(result);

		JPanel top = new JPanel();
		top.setLayout(new BoxLayout(top, BoxLayout.Y_AXIS));
		warning.setForeground(new java.awt.Color(0xB0, 0x5A, 0x00));
		warning.setVisible(false);
		top.add(left(warning));
		top.add(choose);
		top.add(left(state));
		top.add(values);
		top.add(buttons);
		top.add(left(new JLabel(AFTER_CONFIGURATION)));
		add(top, BorderLayout.NORTH);
	}

	/** Once a second: the calibrations afresh for another device, and after each configuration or calibration write. */
	void refresh(Device d, Figures f, boolean commandRunning) {
		Device ready = f != null && f.connected() && !d.usb() ? d : null;
		List<String> warnings = f != null && f.connected() ? f.calibrationWarnings : Collections.<String>emptyList();
		warning.setVisible(!warnings.isEmpty());
		StringBuilder text = new StringBuilder("<html>");
		for (String w : warnings) {
			text.append(text.length() > 6 ? "<br>" : "").append(w.replace("&", "&amp;").replace("<", "&lt;"));
		}
		warning.setText(warnings.isEmpty() ? " " : text.append("</html>").toString());
		int writes = f == null ? -1 : f.configurationWrites;
		if (writingFrom != null && f != null && writes > writingFrom) {
			writingFrom = null;
			result.setText((Boolean.TRUE.equals(f.configurationComplete) ? "written: " : "not written: ") + f.configurationResult);
		}
		boolean stale = ready != null && !commandRunning && (writes != writesTaken || (calibrations.isEmpty() && f.ready()));
		if (ready != device || stale) {
			take(ready);
		}
		String why = d != null && d.usb() ? Device.NOT_OVER_USB.get("write the calibration") : null;
		write.setEnabled(chosen() != null && f != null && f.ready() && !commandRunning && why == null);
		write.setToolTipText(why);
		if (why != null) {
			state.setText("Over USB: " + why);
		}
	}

	/** The calibrations read afresh, keeping the sensor and range chosen where it can. */
	private void take(Device d) {
		device = d;
		calibrations = d == null ? Collections.<Calibration>emptyList() : d.calibrations();
		inUse = d == null ? Collections.<String, Long>emptyMap() : d.rangesInUse();
		writesTaken = d == null ? -1 : d.figures().configurationWrites;
		Item before = (Item) sensor.getSelectedItem();
		filling = true;
		sensor.removeAllItems();
		List<Integer> seen = new ArrayList<Integer>();
		for (Calibration c : calibrations) {
			if (!seen.contains(c.sensorId)) {
				seen.add(c.sensorId);
				Item item = new Item(c.sensorId, Configure.sensorName(c.sensor));
				sensor.addItem(item);
				if (before != null && before.value == c.sensorId) {
					sensor.setSelectedItem(item);
				}
			}
		}
		filling = false;
		fillRanges(true);
	}

	/** The chosen sensor's ranges, by label, the one in use marked so and chosen first. */
	private void fillRanges(boolean keep) {
		Item s = (Item) sensor.getSelectedItem();
		Item before = (Item) range.getSelectedItem();
		filling = true;
		range.removeAllItems();
		Item chosen = null;
		for (Calibration c : calibrations) {
			if (s == null || c.sensorId != s.value) {
				continue;
			}
			Long used = inUse.get(c.sensor);
			boolean inUseNow = used != null && used == c.range;
			Item item = new Item(c.range, c.rangeLabel + (inUseNow ? " (in use)" : ""));
			range.addItem(item);
			if (keep && before != null && before.value == c.range) {
				chosen = item;
			} else if (chosen == null && inUseNow && !(keep && before != null)) {
				chosen = item;
			}
		}
		if (chosen != null) {
			range.setSelectedItem(chosen);
		}
		filling = false;
		showChosen();
	}

	private Calibration chosen() {
		Item s = (Item) sensor.getSelectedItem();
		Item r = (Item) range.getSelectedItem();
		if (s == null || r == null) {
			return null;
		}
		for (Calibration c : calibrations) {
			if (c.sensorId == s.value && c.range == r.value) {
				return c;
			}
		}
		return null;
	}

	/** The chosen calibration in force, and whether it is the device's own (where it was read, and when) or the defaults. */
	private void showChosen() {
		Calibration c = chosen();
		if (c == null) {
			state.setText(device == null ? "Connect a device over Bluetooth to see its calibrations." : "No calibrations listed.");
			for (JTextField t : inputs) {
				t.setText("");
			}
			return;
		}
		String name = device.name();
		if (c.own) {
			String when = c.calibratedAtMs > 0 ? ", calibrated " + Text.localTime(c.calibratedAtMs).substring(0, 19) : "";
			state.setText(name + ": the device's own, read from " + Configure.sourceText(c.source) + when);
		} else {
			state.setText(name + ": the defaults: not calibrated at this range");
		}
		fill(false);
	}

	/** The inputs filled with the chosen calibration's values in force, or its defaults. */
	private void fill(boolean withDefaults) {
		Calibration c = chosen();
		if (c == null) {
			return;
		}
		double[] v = withDefaults ? c.defaults : c.inForce;
		for (int i = 0; i < inputs.length; i++) {
			inputs[i].setText(Recording.number(v[i]));
		}
	}

	private void write() {
		Calibration c = chosen();
		Device d = device;
		if (c == null || d == null) {
			return;
		}
		double[] values = new double[15];
		for (int i = 0; i < values.length; i++) {
			try {
				values[i] = Double.parseDouble(inputs[i].getText().trim());
			} catch (NumberFormatException e) {
				result.setText("not written: not a number: " + inputs[i].getText());
				d.note("WARN calibration: not a number: " + inputs[i].getText());
				return;
			}
		}
		writingFrom = d.figures().configurationWrites;
		result.setText("writing...");
		d.note("calibration: writing " + Configure.sensorName(c.sensor) + ", " + c.rangeLabel);
		window.run(x -> x.writeCalibration(c, values));
	}

	private JPanel part(String label, int from, int count) {
		JPanel row = new JPanel(new FlowLayout(FlowLayout.LEFT));
		JLabel name = new JLabel(label);
		name.setPreferredSize(new java.awt.Dimension(200, name.getPreferredSize().height));
		row.add(name);
		JPanel boxes = new JPanel(new GridLayout(1, count, 6, 0));
		for (int i = from; i < from + count; i++) {
			inputs[i] = new JTextField(12);
			boxes.add(inputs[i]);
		}
		row.add(boxes);
		return row;
	}

	private static JPanel left(JLabel label) {
		JPanel row = new JPanel(new FlowLayout(FlowLayout.LEFT));
		row.setBorder(BorderFactory.createEmptyBorder(0, 4, 0, 0));
		row.add(label);
		return row;
	}
}
