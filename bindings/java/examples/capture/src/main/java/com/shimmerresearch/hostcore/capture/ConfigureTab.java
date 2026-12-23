package com.shimmerresearch.hostcore.capture;

import java.awt.BorderLayout;
import java.awt.FlowLayout;
import java.awt.GridBagConstraints;
import java.awt.GridBagLayout;
import java.awt.GridLayout;
import java.awt.Insets;
import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;

import javax.swing.BorderFactory;
import javax.swing.BoxLayout;
import javax.swing.ButtonGroup;
import javax.swing.JButton;
import javax.swing.JCheckBox;
import javax.swing.JComboBox;
import javax.swing.JComponent;
import javax.swing.JFileChooser;
import javax.swing.JLabel;
import javax.swing.JOptionPane;
import javax.swing.JPanel;
import javax.swing.JRadioButton;
import javax.swing.JScrollPane;
import javax.swing.JTextArea;
import javax.swing.JTextField;
import javax.swing.JToggleButton;
import javax.swing.SwingUtilities;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.SettingOption;
import com.shimmerresearch.hostcore.logandstream.Configuration;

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
 * On an ExG board the ExG card (bindings/CAPTURE.md, "The ExG card") shows the ExG sensors as modes,
 * and the ExG settings, which the sensors and the settings list leave to it ({@link ExgCard}). The
 * sensors the board does not carry are shown held with the library's reason, the settings it holds
 * back with why, and each enabled sensor's rate against the sampling rate ({@link FormRows}).
 * <p>
 * Read from device reads the configuration again and says which bytes differ from the app's copy;
 * Save .bin and Load .bin keep the edit as a file and take one in its place; and after a write the
 * read-back is compared with what was written. Their rules and words are {@link ConfigImage}'s.
 * <p>
 * A docked device (USB) gives its configuration and no calibrations: Calibration file… takes the
 * card's {@code Calibration/calib_<MAC>} file (the docked unit's card is a drive on the computer) and
 * gives it to the edit, so a range change writes the unit's own calibration for the new range, not
 * the range's default; a block of a range in use that the file's record differs from takes it, and
 * shows as an edit. The file is kept, and given again to each edit taken afresh, until another
 * device is connected. Nothing is written back to the card: the app types no calibration while the
 * device is docked, so the card's file already holds what the unit has.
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
	private final JButton read = new JButton("Read from device");
	private final JButton saveImage = new JButton("Save .bin");
	private final JButton loadImage = new JButton("Load .bin");
	private final JButton calibrationFile = new JButton("Calibration file\u2026");
	/** The docked unit's card calibration file, given to each edit taken afresh; null for none. */
	private byte[] cardFile;
	private String cardFileName;
	/** The file the edit was loaded from, which Write asks about first; null for an edit of the device's own. */
	private String loaded;
	private Device device;
	private Configuration edit;
	private byte[] held = new byte[0];
	private int writesTaken = -1;
	private String note = "";
	/** What the last read from the device, or the last write's read-back, found. */
	private String image = "";
	private int changed;
	/** Whether the ExG card's Advanced part is open: folded by default, and kept as the editor is built afresh. */
	private boolean exgAdvanced;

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
		read.setToolTipText("Reads the configuration again from the sensor and says which bytes differ from the app's copy");
		read.addActionListener(e -> read());
		buttons.add(read);
		saveImage.setToolTipText("Saves the configuration as edited, not as the sensor holds it, as a .bin file");
		saveImage.addActionListener(e -> saveImage());
		buttons.add(saveImage);
		loadImage.setToolTipText("Loads a .bin file in place of the edit; nothing is written until Write");
		loadImage.addActionListener(e -> loadImage());
		buttons.add(loadImage);
		calibrationFile.setToolTipText("Gives the edit the card's Calibration/calib_<MAC> file, so a range change writes the unit's own "
				+ "calibration for the new range; a docked device gives none");
		calibrationFile.addActionListener(e -> giveCalibrationFile());
		calibrationFile.setVisible(false);
		buttons.add(calibrationFile);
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
		read.setEnabled(edit != null && f != null && f.ready() && !commandRunning);
		saveImage.setEnabled(edit != null);
		loadImage.setEnabled(edit != null && !commandRunning);
		calibrationFile.setVisible(device != null && device.usb());
		calibrationFile.setEnabled(edit != null && !commandRunning);
	}

	/** The configuration afresh from the device: the one the handshake or the last write read. */
	private void take(Device d) {
		if (edit != null) {
			edit.close();
			edit = null;
		}
		if (d != device) {
			cardFile = null;
			cardFileName = null;
		}
		device = d;
		note = "";
		loaded = null;
		if (d != null) {
			edit = d.editConfiguration();
			held = d.deviceConfiguration();
			Figures f = d.figures();
			writesTaken = f.configurationWrites;
			if (f.firmwareChecks != null) {
				note = checksNote(f.firmwareChecks);
			}
			image = f.configurationImage == null ? "" : f.configurationImage;
			giveHeldFile(edit);
		}
		render();
	}

	/** The card's calibration file held, given again to an edit taken afresh, and said in the note. */
	private void giveHeldFile(Configuration c) {
		if (c == null || cardFile == null) {
			return;
		}
		List<String> lines = new ArrayList<String>();
		Configure.giveCalibrationFile(c, cardFileName, cardFile, null, lines);
		note = (note.isEmpty() ? "" : note + "\n") + lines.get(lines.size() - 1) + ", given again";
	}

	/**
	 * Calibration file…: the docked unit's card file, given to the edit and kept for every edit taken
	 * afresh; one that is not this device's dump is said and not kept.
	 */
	private void giveCalibrationFile() {
		Device d = device;
		Configuration c = edit;
		if (d == null || c == null) {
			return;
		}
		String own = Configure.calibrationFileName(d.figures().macAddress);
		JFileChooser chooser = new JFileChooser();
		chooser.setDialogTitle("The card's Calibration/" + (own == null ? "calib_<MAC>" : own));
		if (chooser.showOpenDialog(this) != JFileChooser.APPROVE_OPTION) {
			return;
		}
		File file = chooser.getSelectedFile();
		byte[] bytes;
		try {
			bytes = Files.readAllBytes(file.toPath());
		} catch (IOException e) {
			note = "Not read: " + file.getName() + ": " + e.getMessage();
			d.note("ERROR " + note);
			render();
			return;
		}
		List<String> lines = new ArrayList<String>();
		int taken = Configure.giveCalibrationFile(c, file.getName(), bytes, d.figures().macAddress, lines);
		for (String line : lines) {
			d.note(line);
		}
		if (taken > 0) {
			cardFile = bytes;
			cardFileName = file.getName();
		}
		note = String.join("\n", lines).replace("WARN ", "");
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
		if (loaded != null && JOptionPane.showConfirmDialog(this, ConfigImage.writeQuestion(loaded, changed), "Write a loaded image",
				JOptionPane.YES_NO_OPTION, JOptionPane.WARNING_MESSAGE) != JOptionPane.YES_OPTION) {
			d.note("configuration: the image loaded from " + loaded + " was not written, as the answer was no");
			return;
		}
		d.note("configuration: writing " + changed + " changed byte(s)");
		window.run(x -> x.writeConfiguration(checked.bytes));
	}

	/** Read from device: asked first where the edit has unsaved changes, which the read replaces. */
	private void read() {
		Device d = device;
		if (d == null) {
			return;
		}
		String question = ConfigImage.readQuestion(changed);
		if (question != null && JOptionPane.showConfirmDialog(this, question, "Read from device", JOptionPane.YES_NO_OPTION,
				JOptionPane.WARNING_MESSAGE) != JOptionPane.YES_OPTION) {
			d.note(ConfigImage.READ_CANCELLED);
			return;
		}
		window.run(Device::readConfiguration);
	}

	/** Save .bin: the edit's bytes, as they stand, to a file where recordings go. */
	private void saveImage() {
		Device d = device;
		Configuration c = edit;
		if (d == null || c == null) {
			return;
		}
		try {
			note = "Saved as " + d.saveConfigurationImage(window.folder(), c.getBytes()).getName();
		} catch (IOException e) {
			note = "Not saved: " + e.getMessage();
			d.note("ERROR the configuration image was not saved: " + e.getMessage());
		}
		render();
	}

	/** Load .bin: a file in place of the edit, refused if it is not this sensor's length; written only by Write, which asks. */
	private void loadImage() {
		Device d = device;
		if (d == null || edit == null) {
			return;
		}
		JFileChooser chooser = new JFileChooser(window.folder());
		if (chooser.showOpenDialog(this) != JFileChooser.APPROVE_OPTION) {
			return;
		}
		File file = chooser.getSelectedFile();
		try {
			Configuration next = d.loadConfigurationImage(file.getName(), Files.readAllBytes(file.toPath()));
			edit.close();
			edit = next;
			loaded = file.getName();
			image = "";
			note = "Loaded from " + loaded + ": nothing is written until Write";
			giveHeldFile(next);
		} catch (IOException e) {
			note = "Not loaded: " + file.getName() + ": " + e.getMessage();
			d.note("ERROR " + note);
		} catch (IllegalArgumentException e) {
			note = "Not loaded: " + e.getMessage();
		}
		render();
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
		said.setText((image.isEmpty() ? "" : image + "\n") + (note.isEmpty() ? "" : note + "\n")
				+ (problems.isEmpty() ? "" : "As it stands: " + String.join("; ", problems)));

		boolean card = ExgCard.shown(c);
		JPanel left = column();
		JPanel sensors = new JPanel(new GridLayout(0, 2));
		sensors.setBorder(BorderFactory.createTitledBorder("Sensors"));
		for (String key : c.getSensors()) {
			// On an ExG board the ExG card shows its sensors, as modes.
			if (card && ExgCard.isExgSensor(key)) {
				continue;
			}
			JCheckBox box = new JCheckBox(Configure.sensorName(key), c.isSensorEnabled(key));
			box.addActionListener(e -> change(Configure.sensorName(key), () -> c.setSensorEnabled(key, box.isSelected())));
			sensors.add(box);
		}
		left.add(leftAligned(sensors));
		if (card) {
			left.add(leftAligned(exgCard(c)));
		}
		// What the board does not carry, held with the library's reason.
		List<FormRows.Held> heldSensors = FormRows.heldSensors(c, card, Configure::sensorName);
		if (!heldSensors.isEmpty()) {
			JPanel held = new JPanel(new GridLayout(0, 1));
			held.setBorder(BorderFactory.createTitledBorder("Not on this board"));
			for (FormRows.Held h : heldSensors) {
				JCheckBox box = new JCheckBox(h.name, false);
				box.setEnabled(false);
				box.setToolTipText(h.why);
				held.add(box);
			}
			left.add(leftAligned(held));
		}

		JPanel settings = new JPanel(new GridBagLayout());
		settings.setBorder(BorderFactory.createTitledBorder("Settings"));
		int row = 0;
		for (Setting s : c.getSettings()) {
			// On an ExG board the ExG card shows the ExG settings.
			if (ExgCard.onCard(card, s.key)) {
				continue;
			}
			addSetting(settings, row++, c, s);
		}
		JPanel right = column();
		right.add(leftAligned(settings));
		// The settings the library holds back, and why: the event channel, audio and the TCXO.
		List<FormRows.Held> heldSettings = FormRows.heldSettings(c);
		if (!heldSettings.isEmpty()) {
			JPanel held = new JPanel(new GridLayout(0, 1));
			held.setBorder(BorderFactory.createTitledBorder("Held back"));
			for (FormRows.Held h : heldSettings) {
				held.add(new JLabel(h.toString()));
			}
			right.add(leftAligned(held));
		}
		// Each enabled sensor's own rate against the sampling rate.
		List<String> rates = FormRows.rates(c, Configure::sensorName);
		if (!rates.isEmpty()) {
			JPanel panel = new JPanel(new GridLayout(0, 1));
			panel.setBorder(BorderFactory.createTitledBorder("Sensor rates"));
			for (String r : rates) {
				panel.add(new JLabel(r));
			}
			right.add(leftAligned(panel));
		}
		JPanel both = new JPanel(new BorderLayout());
		JPanel leftAtTop = new JPanel(new BorderLayout());
		leftAtTop.add(left, BorderLayout.NORTH);
		both.add(leftAtTop, BorderLayout.WEST);
		JPanel rightAtTop = new JPanel(new BorderLayout());
		rightAtTop.add(right, BorderLayout.NORTH);
		both.add(rightAtTop, BorderLayout.CENTER);
		body.add(both, BorderLayout.NORTH);
		body.revalidate();
		body.repaint();
	}

	private static JPanel column() {
		JPanel p = new JPanel();
		p.setLayout(new BoxLayout(p, BoxLayout.Y_AXIS));
		return p;
	}

	/**
	 * The ExG card (bindings/CAPTURE.md, "The ExG card"): Off and the board's modes, what the chips
	 * hold, the gain and resolution, the rest of the library's ExG settings and the two chips' register
	 * banks under Advanced. Every value is the edit's, so the card, the sensors and the banks agree.
	 */
	private JPanel exgCard(Configuration c) {
		JPanel card = column();
		card.setBorder(BorderFactory.createTitledBorder("ECG/EMG (ExG)"));
		JPanel modes = new JPanel(new FlowLayout(FlowLayout.LEFT));
		ButtonGroup group = new ButtonGroup();
		for (ExgCard.Choice m : ExgCard.choices(c)) {
			JRadioButton radio = new JRadioButton(m.label, m.chosen);
			radio.addActionListener(e -> {
				if (c.getExgMode() != m.at) {
					change("ExG " + m.label, () -> c.setExgMode(m.at));
				}
			});
			group.add(radio);
			modes.add(radio);
		}
		card.add(leftAligned(modes));
		card.add(leftAligned(new JLabel("<html>" + escape(ExgCard.holds(c, Configure::sensorName)) + "</html>")));
		JPanel front = new JPanel(new GridBagLayout());
		int row = 0;
		for (Setting s : ExgCard.front(c)) {
			addSetting(front, row++, c, s);
		}
		card.add(leftAligned(front));
		JToggleButton fold = new JToggleButton("Advanced", exgAdvanced);
		JPanel advanced = new JPanel(new GridBagLayout());
		row = 0;
		for (Setting s : ExgCard.advanced(c)) {
			addSetting(advanced, row++, c, s);
		}
		byte[] bytes = c.getBytes();
		for (int chip = 0; chip < 2; chip++) {
			int which = chip;
			JTextField bank = new JTextField(ExgCard.bankHex(bytes, chip), 30);
			String what = "ExG chip " + (chip + 1) + "'s registers";
			Runnable typed = () -> {
				if (edit == c && !bank.getText().trim().equals(ExgCard.bankHex(c.getBytes(), which))) {
					change(what, () -> editBank(c, which, bank.getText()));
				}
			};
			bank.addActionListener(e -> typed.run());
			bank.addFocusListener(new java.awt.event.FocusAdapter() {
				@Override
				public void focusLost(java.awt.event.FocusEvent e) {
					typed.run();
				}
			});
			addRow(advanced, row++, new JLabel("Chip " + (chip + 1) + " registers (bytes " + (10 + chip * 10) + "-" + (19 + chip * 10) + ")"),
					bank);
		}
		advanced.setVisible(exgAdvanced);
		fold.addActionListener(e -> {
			exgAdvanced = fold.isSelected();
			advanced.setVisible(exgAdvanced);
			card.revalidate();
		});
		card.add(leftAligned(fold));
		card.add(leftAligned(advanced));
		return card;
	}

	/** Chip {@code chip}'s registers from hex, set in the edit itself. Refused, it changes nothing. */
	private List<String> editBank(Configuration c, int chip, String text) {
		ExgCard.setBank(c, chip, text);
		return null;
	}

	private static JComponent leftAligned(JComponent c) {
		c.setAlignmentX(LEFT_ALIGNMENT);
		return c;
	}

	private static String escape(String text) {
		return text.replace("&", "&amp;").replace("<", "&lt;");
	}

	private static void addRow(JPanel panel, int row, JComponent label, JComponent control) {
		GridBagConstraints at = new GridBagConstraints();
		at.insets = new Insets(1, 4, 1, 4);
		at.anchor = GridBagConstraints.WEST;
		at.gridx = 0;
		at.gridy = row;
		at.weightx = 0;
		panel.add(label, at);
		at.gridx = 1;
		at.weightx = 1;
		panel.add(control, at);
	}

	/** A setting as a label and its control: a choice of its options, a number, or text; a read-only one shown, not changed, with why. */
	private void addSetting(JPanel panel, int row, Configuration c, Setting s) {
		String label = Configure.plainLabel(s.label);
		JComponent control;
		if (!s.options.isEmpty()) {
			JComboBox<Option> choice = new JComboBox<Option>();
			long value = c.get(s.key);
			Option current = null;
			for (SettingOption o : s.options) {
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
		addRow(panel, row, new JLabel(shown), control);
	}

	/** A number or text typed into a setting, once it differs from the setting's value. */
	private void edited(Configuration c, Setting s, String label, String text) {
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
