package com.shimmerresearch.logandstream.capture;

import java.awt.BorderLayout;
import java.awt.FlowLayout;
import java.awt.GridBagConstraints;
import java.awt.GridBagLayout;
import java.awt.GridLayout;
import java.awt.Insets;
import java.util.List;

import javax.swing.BorderFactory;
import javax.swing.JButton;
import javax.swing.JCheckBox;
import javax.swing.JComboBox;
import javax.swing.JComponent;
import javax.swing.JLabel;
import javax.swing.JOptionPane;
import javax.swing.JPanel;
import javax.swing.JScrollPane;
import javax.swing.JTextArea;
import javax.swing.JTextField;
import javax.swing.SwingUtilities;

import com.shimmerresearch.logandstream.Configuration;

/**
 * The configuration editor of bindings/CAPTURE.md: the device's configuration, taken from what the
 * handshake read and afresh after every configuration write and on Revert, edited through the
 * library's {@link Configuration} as the Java driver edits it. Nothing reaches the device until Write.
 * <p>
 * The sensors, each on or off with the library's rules (what else a change changed is shown); every
 * setting, in the library's order, under its label made plain: a choice of its options (a value not
 * among them shown as itself), a number, or text; a read-only one shown, not changed, saying why. A
 * change refused says why and changes nothing. Then what the configuration breaks as it stands, and
 * how many bytes the edit changes.
 * <p>
 * Write makes the firmware's own checks on the edit first and shows how many bytes they changed;
 * where the edit's Audio Recording keeps raw audio and the device's own does not, it asks first
 * ("Raw audio records speech"), and writes nothing if the answer is no. The settings of the event
 * markers and of audio recording are listed with the rest, where the device has them.
 */
final class ConfigureTab extends JPanel {

	private static final long serialVersionUID = 1L;

	private final ShimmerCapture window;
	private final JLabel heading = new JLabel(" ");
	private final JTextArea said = new JTextArea(3, 60);
	private final JPanel body = new JPanel(new BorderLayout());
	private final JButton write = new JButton("Write");
	private final JButton revert = new JButton("Revert");
	private Device device;
	private Configuration edit;
	private byte[] held = new byte[0];
	private int writesTaken = -1;
	private String note = "";
	private int changed;

	/** One option of a choice, shown by its label. */
	private static final class Option {
		final long value;
		final String label;

		Option(long value, String label) {
			this.value = value;
			this.label = label;
		}

		@Override
		public String toString() {
			return label;
		}
	}

	private interface Change {
		List<String> run();
	}

	ConfigureTab(ShimmerCapture window) {
		super(new BorderLayout());
		this.window = window;
		said.setEditable(false);
		said.setLineWrap(true);
		said.setWrapStyleWord(true);
		said.setOpaque(false);
		write.addActionListener(e -> write());
		revert.addActionListener(e -> {
			if (device != null) {
				device.note("the configuration taken afresh from the device");
			}
			take(device);
		});
		JPanel top = new JPanel(new BorderLayout());
		JPanel buttons = new JPanel(new FlowLayout(FlowLayout.LEFT));
		buttons.add(heading);
		buttons.add(write);
		buttons.add(revert);
		top.add(buttons, BorderLayout.NORTH);
		top.add(said, BorderLayout.CENTER);
		add(top, BorderLayout.NORTH);
		add(new JScrollPane(body), BorderLayout.CENTER);
		render();
	}

	/** Once a second: takes the configuration afresh for another device, and after each configuration write it ends. */
	void refresh(Device d, Figures f, boolean commandRunning) {
		Device connected = f != null && f.connected() ? d : null;
		int writes = f == null ? -1 : f.configurationWrites;
		// Taken once the handshake has read it, and afresh after each write.
		boolean stale = connected != null && !commandRunning && (writes != writesTaken || (edit == null && f.ready()));
		if (connected != device || stale) {
			take(connected);
		}
		write.setEnabled(edit != null && f != null && f.ready() && !commandRunning);
		revert.setEnabled(edit != null && !commandRunning);
	}

	/** The configuration afresh from the device: the one the handshake or the last write read. */
	private void take(Device d) {
		if (edit != null) {
			edit.close();
			edit = null;
		}
		device = d;
		note = "";
		if (d != null) {
			edit = d.editConfiguration();
			held = d.deviceConfiguration();
			Figures f = d.figures();
			writesTaken = f.configurationWrites;
			if (f.firmwareChecks != null) {
				note = checksNote(f.firmwareChecks);
			}
		}
		render();
	}

	private static String checksNote(int corrected) {
		return "The firmware's checks changed " + corrected + " byte(s) of the last edit checked for a write";
	}

	/** The firmware's checks made on the edit and shown, the question asked where it keeps raw audio, then the write. */
	private void write() {
		Device d = device;
		Configuration c = edit;
		if (d == null || c == null) {
			return;
		}
		Device.Checked checked = d.checkEdit(c);
		note = checked.corrected < 0 ? "" : checksNote(checked.corrected);
		render();
		if (checked.question != null && JOptionPane.showConfirmDialog(this, checked.question, "Raw audio records speech",
				JOptionPane.YES_NO_OPTION, JOptionPane.WARNING_MESSAGE) != JOptionPane.YES_OPTION) {
			d.declined();
			return;
		}
		d.note("configuration: writing " + changed + " changed byte(s)");
		window.run(x -> x.writeConfiguration(checked.bytes));
	}

	/** An edit: what else it changed is shown; one refused says why, and changes nothing. */
	private void change(String what, Change edit) {
		try {
			List<String> notes = edit.run();
			note = notes == null || notes.isEmpty() ? "" : what + ": also changed " + String.join("; ", notes);
		} catch (IllegalArgumentException e) {
			note = what + ": refused: " + e.getMessage();
			if (device != null) {
				device.note("WARN configuration: " + note);
			}
		}
		// Later, not inside the control's own event: the editor is built afresh, that control too.
		SwingUtilities.invokeLater(this::render);
	}

	/** The editor as the configuration now stands; the settings listed afresh, as a change can change them. */
	private void render() {
		body.removeAll();
		Configuration c = edit;
		if (c == null) {
			heading.setText("Connect a device to edit its configuration.");
			said.setText("");
			changed = 0;
			body.revalidate();
			body.repaint();
			return;
		}
		changed = Configure.changedBytes(c.getBytes(), held);
		heading.setText(device.name() + ": " + (changed > 0 ? changed + " byte(s) changed, not yet written" : "no changes")
				+ (!device.recorded() ? ""
						: device.usb() ? ". The recorded sensor on USB keeps no write: Write is answered, then this shows what was recorded again"
								: ". The recorded sensor keeps a write, but its stream stays as recorded: a sensor turned on adds no channel"));
		List<String> problems = c.getProblems();
		said.setText((note.isEmpty() ? "" : note + "\n") + (problems.isEmpty() ? "" : "As it stands: " + String.join("; ", problems)));

		JPanel sensors = new JPanel(new GridLayout(0, 2));
		sensors.setBorder(BorderFactory.createTitledBorder("Sensors"));
		for (String key : c.getSensors()) {
			JCheckBox box = new JCheckBox(Configure.sensorName(key), c.isSensorEnabled(key));
			box.addActionListener(e -> change(Configure.sensorName(key), () -> c.setSensorEnabled(key, box.isSelected())));
			sensors.add(box);
		}

		JPanel settings = new JPanel(new GridBagLayout());
		settings.setBorder(BorderFactory.createTitledBorder("Settings"));
		GridBagConstraints at = new GridBagConstraints();
		at.insets = new Insets(1, 4, 1, 4);
		at.anchor = GridBagConstraints.WEST;
		int row = 0;
		for (Configuration.Setting s : c.getSettings()) {
			String label = Configure.plainLabel(s.label);
			JComponent control;
			if (!s.options.isEmpty()) {
				JComboBox<Option> choice = new JComboBox<Option>();
				long value = c.get(s.key);
				Option current = null;
				for (Configuration.SettingOption o : s.options) {
					Option option = new Option(o.value, o.label);
					choice.addItem(option);
					if (o.value == value) {
						current = option;
					}
				}
				if (current == null) {
					current = new Option(value, value + " (not an option)");
					choice.addItem(current);
				}
				choice.setSelectedItem(current);
				choice.addActionListener(e -> {
					Option o = (Option) choice.getSelectedItem();
					if (o != null && o.value != c.get(s.key)) {
						change(label, () -> {
							c.set(s.key, o.value);
							return null;
						});
					}
				});
				control = choice;
			} else {
				JTextField field = new JTextField(s.isText ? c.getText(s.key) : Long.toString(c.get(s.key)), 16);
				field.addActionListener(e -> edited(c, s, label, field.getText()));
				field.addFocusListener(new java.awt.event.FocusAdapter() {
					@Override
					public void focusLost(java.awt.event.FocusEvent e) {
						edited(c, s, label, field.getText());
					}
				});
				control = field;
			}
			String shown = label;
			if (s.readOnly != null) {
				control.setEnabled(false);
				control.setToolTipText("Read-only: " + s.readOnly);
				shown += " (read-only)";
			}
			at.gridx = 0;
			at.gridy = row;
			at.weightx = 0;
			settings.add(new JLabel(shown), at);
			at.gridx = 1;
			at.weightx = 1;
			settings.add(control, at);
			row++;
		}
		JPanel both = new JPanel(new BorderLayout());
		JPanel sensorsAtTop = new JPanel(new BorderLayout());
		sensorsAtTop.add(sensors, BorderLayout.NORTH);
		both.add(sensorsAtTop, BorderLayout.WEST);
		both.add(settings, BorderLayout.CENTER);
		body.add(both, BorderLayout.NORTH);
		body.revalidate();
		body.repaint();
	}

	/** A number or text typed into a setting, once it differs from the setting's value. */
	private void edited(Configuration c, Configuration.Setting s, String label, String text) {
		if (edit != c || text.equals(s.isText ? c.getText(s.key) : Long.toString(c.get(s.key)))) {
			return;
		}
		change(label, () -> {
			if (s.isText) {
				c.setText(s.key, text);
			} else {
				try {
					c.set(s.key, Long.parseLong(text.trim()));
				} catch (NumberFormatException e) {
					throw new IllegalArgumentException("not a whole number: " + text);
				}
			}
			return null;
		});
	}
}
