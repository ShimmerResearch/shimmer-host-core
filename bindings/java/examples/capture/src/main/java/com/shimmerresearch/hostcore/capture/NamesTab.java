package com.shimmerresearch.hostcore.capture;

import java.awt.BorderLayout;
import java.awt.FlowLayout;
import java.awt.GridBagConstraints;
import java.awt.GridBagLayout;
import java.awt.Insets;

import javax.swing.JButton;
import javax.swing.JLabel;
import javax.swing.JPanel;
import javax.swing.JTextField;
import javax.swing.SwingUtilities;
import javax.swing.event.DocumentEvent;
import javax.swing.event.DocumentListener;

import com.shimmerresearch.hostcore.logandstream.Names;

/**
 * The names view of bindings/CAPTURE.md: the names the device advertises over Bluetooth Classic and
 * BLE and presents over USB, from the name record in its expansion board's memory. Read fills the
 * four fields and says which platform wrote the record; each field shows the most characters this
 * device carries and, as typed, the name it makes on this device or why the device would not take
 * it. Write once read and every name is one the device takes; Restore the stock names; Reboot on
 * disconnect, so that the device takes new names.
 */
final class NamesTab extends JPanel {

	private static final long serialVersionUID = 1L;

	private final ShimmerCapture window;
	private final JTextField[] fields = new JTextField[4];
	private final JLabel[] limits = new JLabel[4];
	private final JLabel[] previews = new JLabel[4];
	private final JLabel kind = new JLabel(" ");
	private final JLabel writtenBy = new JLabel(" ");
	private final JLabel result = new JLabel(" ");
	private final JButton read = new JButton("Read");
	private final JButton write = new JButton("Write");
	private final JButton restore = new JButton("Restore the stock names");
	private final JButton reboot = new JButton("Reboot on disconnect");
	private final JPanel form = new JPanel(new GridBagLayout());
	private NamesCard card;
	private boolean filling;

	NamesTab(ShimmerCapture window) {
		super(new BorderLayout());
		this.window = window;
		GridBagConstraints at = new GridBagConstraints();
		at.insets = new Insets(2, 6, 2, 6);
		at.anchor = GridBagConstraints.WEST;
		for (int i = 0; i < 4; i++) {
			fields[i] = new JTextField(24);
			limits[i] = new JLabel(" ");
			previews[i] = new JLabel(" ");
			fields[i].getDocument().addDocumentListener(new DocumentListener() {
				@Override
				public void insertUpdate(DocumentEvent e) {
					typed();
				}

				@Override
				public void removeUpdate(DocumentEvent e) {
					typed();
				}

				@Override
				public void changedUpdate(DocumentEvent e) {
					typed();
				}
			});
			at.gridy = 2 * i;
			at.gridx = 0;
			form.add(new JLabel(NamesCard.FIELD_NAMES[i]), at);
			at.gridx = 1;
			form.add(fields[i], at);
			at.gridx = 2;
			form.add(limits[i], at);
			at.gridy = 2 * i + 1;
			at.gridx = 1;
			at.gridwidth = 2;
			form.add(previews[i], at);
			at.gridwidth = 1;
		}
		read.addActionListener(e -> call(NamesCard::read));
		write.addActionListener(e -> call(NamesCard::write));
		restore.addActionListener(e -> call(NamesCard::restoreStock));
		reboot.addActionListener(e -> call(NamesCard::armReboot));
		JPanel buttons = new JPanel(new FlowLayout(FlowLayout.LEFT));
		buttons.add(read);
		buttons.add(write);
		buttons.add(restore);
		buttons.add(reboot);
		JPanel top = new JPanel(new BorderLayout());
		top.add(buttons, BorderLayout.NORTH);
		JPanel words = new JPanel(new java.awt.GridLayout(3, 1));
		words.add(kind);
		words.add(writtenBy);
		words.add(result);
		top.add(words, BorderLayout.CENTER);
		JPanel formAtLeft = new JPanel(new BorderLayout());
		formAtLeft.add(form, BorderLayout.WEST);
		top.add(formAtLeft, BorderLayout.SOUTH);
		add(top, BorderLayout.NORTH);
	}

	void refresh(Device d, Figures f, boolean commandRunning) {
		Device connected = f != null && f.connected() ? d : null;
		if (card == null || card.device != connected) {
			card = connected == null ? null : new NamesCard(connected);
			fill();
		}
		boolean ready = card != null && f.ready() && !commandRunning;
		read.setEnabled(ready);
		write.setEnabled(ready && card.writable());
		restore.setEnabled(ready);
		String why = d != null && d.usb() ? Device.NOT_OVER_USB.get("reboot on disconnect") : null;
		reboot.setEnabled(ready && why == null);
		reboot.setToolTipText(why);
		kind.setText(card == null ? "Connect a device to read its names." : "The record: " + card.kind());
		writtenBy.setText(card == null || card.writtenBy() == null ? " " : card.writtenBy());
		result.setText(card == null || card.result() == null ? " " : (card.resultComplete() ? "" : "not done: ") + card.result());
	}

	private interface CardCall {
		String run(NamesCard c);
	}

	private void call(CardCall what) {
		NamesCard c = card;
		if (c == null) {
			return;
		}
		window.run(d -> {
			what.run(c);
			SwingUtilities.invokeLater(this::fill);
		});
	}

	/** The fields from the names as typed (the record, once read). */
	private void fill() {
		filling = true;
		Names n = card == null ? new Names("", "", "", "") : card.typed;
		for (int i = 0; i < 4; i++) {
			fields[i].setText(n.get(NamesCard.FIELDS[i]));
		}
		filling = false;
		typed();
	}

	/** Each name as typed, checked by the library: its limit, and the name it makes or why not. */
	private void typed() {
		if (filling) {
			return;
		}
		NamesCard c = card;
		if (c == null) {
			for (int i = 0; i < 4; i++) {
				limits[i].setText(" ");
				previews[i].setText(" ");
			}
			return;
		}
		c.typed = new Names(fields[0].getText(), fields[1].getText(), fields[2].getText(), fields[3].getText());
		for (int i = 0; i < 4; i++) {
			NamesCard.Check check = c.check(NamesCard.FIELDS[i]);
			limits[i].setText("at most " + check.limit);
			previews[i].setText(check.problem == null ? "makes " + check.preview : "not taken: " + check.problem);
		}
		write.setEnabled(c.writable() && read.isEnabled());
		form.revalidate();
		form.repaint();
	}
}
