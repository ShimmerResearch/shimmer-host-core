package com.shimmerresearch.logandstream.capture;

import java.awt.BorderLayout;
import java.awt.FlowLayout;
import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import javax.swing.AbstractButton;
import javax.swing.BoxLayout;
import javax.swing.JButton;
import javax.swing.JComboBox;
import javax.swing.JEditorPane;
import javax.swing.JLabel;
import javax.swing.JPanel;
import javax.swing.JScrollPane;
import javax.swing.JSplitPane;
import javax.swing.JTextArea;

import com.shimmerresearch.logandstream.Event;

/**
 * The chosen device's commands (bindings/CAPTURE.md, "Commands") beside the stream's: the battery and
 * the status, the sampling rate, the data-rate test, the factory self-test, the clock and its drift,
 * the red LED, the Bluetooth module, SD logging; and what the chosen device shows besides its row,
 * with its last factory test's report, PASS, FAIL and WARNING picked out.
 */
final class DeviceTab extends JPanel {

	private static final long serialVersionUID = 1L;
	static final double[] RATES = { 51.2, 102.4, 128, 204.8, 256, 512, 1024 };
	private static final int[] TEST_SECONDS = { 5, 10, 30 };
	private static final int[] DRIFT_SECONDS = { 1, 10, 30, 60 };
	private static final Pattern REPORT_WORDS = Pattern.compile("\\b(PASS|FAIL|WARNING)\\b");

	private final ShimmerCapture window;
	/** Each command's button, with what it needs: READY, READY or STREAMING, or nothing. */
	private final List<Command> commands = new ArrayList<Command>();
	private final JTextArea details = new JTextArea(9, 60);
	private final JEditorPane report = new JEditorPane("text/html", "");
	private final JButton saveReport = new JButton("Save report");
	private final JButton stopDrift = new JButton("Stop");
	private final JButton saveDrift = new JButton("Save");
	private Event reportShown;

	/** When a command may run. */
	enum Needs {
		READY, READY_OR_STREAMING
	}

	private static final class Command {
		final AbstractButton button;
		final Needs needs;
		/** Its NOT_OVER_USB key, or null where USB can do it. */
		final String overUsb;

		Command(AbstractButton button, Needs needs, String overUsb) {
			this.button = button;
			this.needs = needs;
			this.overUsb = overUsb;
		}
	}

	DeviceTab(ShimmerCapture window) {
		super(new BorderLayout());
		this.window = window;
		JPanel rows = new JPanel();
		rows.setLayout(new BoxLayout(rows, BoxLayout.Y_AXIS));

		rows.add(row("Read",
				button("Read battery", Needs.READY_OR_STREAMING, null, Device::readBattery),
				button("Read status", Needs.READY_OR_STREAMING, "read status", Device::readStatus),
				button("Read Bluetooth module", Needs.READY, null, Device::readBluetoothModule),
				button("Toggle red LED", Needs.READY_OR_STREAMING, "toggle the red LED", Device::toggleLed)));

		JComboBox<String> rate = new JComboBox<String>();
		for (double r : RATES) {
			rate.addItem(Recording.number(r) + " Hz");
		}
		rows.add(row("Sampling rate", rate,
				button("Write", Needs.READY, "sampling rate", d -> d.setSamplingRate(RATES[rate.getSelectedIndex()]))));

		JComboBox<String> seconds = new JComboBox<String>(new String[] { "5 s", "10 s", "30 s" });
		rows.add(row("Data-rate test (throughput)", seconds,
				button("Run", Needs.READY, "data-rate test", d -> d.dataRateTest(TEST_SECONDS[seconds.getSelectedIndex()]))));

		JComboBox<String> suite = new JComboBox<String>(Text.FACTORY_TEST_SUITES);
		suite.setSelectedIndex(2);
		saveReport.addActionListener(e -> save(d -> d.saveFactoryReport(window.folder())));
		rows.add(row("Factory self-test", suite,
				button("Run", Needs.READY, null, d -> d.factoryTest(suite.getSelectedIndex())), saveReport));

		JComboBox<String> every = new JComboBox<String>(new String[] { "every 1 s", "every 10 s", "every 30 s", "every 60 s" });
		stopDrift.addActionListener(e -> window.run(Device::stopDrift));
		saveDrift.addActionListener(e -> save(d -> d.saveDrift(window.folder())));
		rows.add(row("Clock", button("Read", Needs.READY, null, Device::readClock),
				button("Set from this computer", Needs.READY, null, Device::setClock), new JLabel("  Drift"), every,
				button("Start", Needs.READY, null, d -> d.startDrift(DRIFT_SECONDS[every.getSelectedIndex()])), stopDrift,
				saveDrift));

		rows.add(row("SD logging", button("Start logging", Needs.READY, "start logging", Device::startLogging),
				button("Stop logging", Needs.READY, "stop logging", Device::stopLogging),
				button("Update the SD configuration file", Needs.READY, "update the SD configuration file",
						Device::updateSdLogConfig)));

		details.setEditable(false);
		details.setLineWrap(true);
		details.setWrapStyleWord(true);
		report.setEditable(false);
		JPanel top = new JPanel(new BorderLayout());
		top.add(rows, BorderLayout.NORTH);
		top.add(new JScrollPane(details), BorderLayout.CENTER);
		JSplitPane split = new JSplitPane(JSplitPane.VERTICAL_SPLIT, top, new JScrollPane(report));
		split.setResizeWeight(0.6);
		add(split, BorderLayout.CENTER);
	}

	/** Once a second, and after each command: the details, the report, and which commands may run. */
	void refresh(Device d, Figures f, boolean commandRunning) {
		for (Command c : commands) {
			String why = d != null && d.usb() && c.overUsb != null ? Device.NOT_OVER_USB.get(c.overUsb) : null;
			boolean allowed = f != null && !commandRunning && why == null
					&& (c.needs == Needs.READY ? f.ready() : f.ready() || f.streaming());
			c.button.setEnabled(allowed);
			c.button.setToolTipText(why);
		}
		saveReport.setEnabled(f != null && f.factoryTest != null);
		stopDrift.setEnabled(f != null && f.measuringDrift);
		saveDrift.setEnabled(f != null && f.drift != null && f.drift.samples() > 0);
		String text = f == null ? "Connect a device." : f.name + "\n" + String.join("\n", f.details());
		if (!text.equals(details.getText())) {
			details.setText(text);
		}
		Event r = f == null ? null : f.factoryTest;
		if (r != reportShown) {
			reportShown = r;
			report.setText(r == null ? "" : reportHtml(r.message == null ? "" : r.message));
			report.setCaretPosition(0);
		}
	}

	/** The report as HTML: PASS green, FAIL red, WARNING orange; the rest as the device printed it. */
	static String reportHtml(String report) {
		String text = report.replace("\r\n", "\n").replace('\r', '\n');
		StringBuilder html = new StringBuilder("<html><body><pre>");
		Matcher m = REPORT_WORDS.matcher(text);
		int at = 0;
		while (m.find()) {
			html.append(escape(text.substring(at, m.start())));
			String colour = m.group(1).equals("PASS") ? "#1a7f37" : m.group(1).equals("FAIL") ? "#cf222e" : "#bc4c00";
			html.append("<b><font color=\"").append(colour).append("\">").append(m.group(1)).append("</font></b>");
			at = m.end();
		}
		return html.append(escape(text.substring(at))).append("</pre></body></html>").toString();
	}

	private static String escape(String s) {
		return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;");
	}

	private interface Action {
		void run(Device d);
	}

	private interface Save {
		File run(Device d) throws IOException;
	}

	private JButton button(String label, Needs needs, String overUsb, Action action) {
		JButton b = new JButton(label);
		b.addActionListener(e -> window.run(action::run));
		commands.add(new Command(b, needs, overUsb));
		return b;
	}

	private void save(Save what) {
		window.run(d -> {
			try {
				what.run(d);
			} catch (IOException e) {
				d.note("ERROR " + e.getMessage());
			}
		});
	}

	private static JPanel row(String label, java.awt.Component... parts) {
		JPanel row = new JPanel(new FlowLayout(FlowLayout.LEFT, 6, 2));
		JLabel name = new JLabel(label);
		name.setPreferredSize(new java.awt.Dimension(170, name.getPreferredSize().height));
		row.add(name);
		for (java.awt.Component c : parts) {
			row.add(c);
		}
		return row;
	}
}
