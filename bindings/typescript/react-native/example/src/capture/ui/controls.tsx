/** The few controls every view uses, themed: buttons that say why they are greyed out, a choice of
 * options, a row of a label and a value, a pill, a field, a switch and a section. */

import { useState, type ReactNode } from 'react';
import { Modal, Pressable, ScrollView, StyleSheet, Switch, Text, TextInput, View } from 'react-native';

import { MONO, toneColour, useTheme, type Tone } from './theme';

export function Button(props: {
  title: string;
  onPress: () => void;
  /** Why it cannot be pressed now; null or undefined if it can. */
  blocked?: string | null;
  disabled?: boolean;
  kind?: 'primary' | 'plain' | 'danger';
}) {
  const t = useTheme();
  const off = props.disabled || (props.blocked !== null && props.blocked !== undefined);
  const kind = props.kind ?? 'primary';
  const bg = kind === 'primary' ? t.accent : kind === 'danger' ? t.err : t.surface;
  const fg = kind === 'plain' ? t.text : t.onAccent;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={props.title}
      accessibilityHint={props.blocked ?? undefined}
      accessibilityState={{ disabled: off }}
      onPress={props.onPress}
      disabled={off}
      style={({ pressed }) => [
        styles.button,
        { backgroundColor: bg, borderColor: kind === 'plain' ? t.border : bg },
        off && styles.disabled,
        pressed && styles.pressed,
      ]}>
      <Text style={[styles.buttonText, { color: fg }]}>{props.title}</Text>
    </Pressable>
  );
}

/** Buttons in a row that wraps; the reasons the greyed-out ones give, under them. */
export function Buttons(props: { children: ReactNode; why?: (string | null | undefined)[] }) {
  const t = useTheme();
  const why = [...new Set((props.why ?? []).filter((w): w is string => !!w))];
  return (
    <View style={styles.buttonsBlock}>
      <View style={styles.buttons}>{props.children}</View>
      {why.map((w) => (
        <Text key={w} style={[styles.small, { color: t.muted }]}>
          {w}
        </Text>
      ))}
    </View>
  );
}

/** One of several options: shows the one chosen; pressed, lists them all. */
export function Choice<T extends string | number>(props: {
  label?: string;
  value: T;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
  disabled?: boolean;
}) {
  const t = useTheme();
  const [open, setOpen] = useState(false);
  const chosen = props.options.find((o) => o.value === props.value);
  const shown = chosen?.label ?? `${props.value} (not an option)`;
  return (
    <>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={props.label ? `${props.label}: ${shown}` : shown}
        disabled={props.disabled}
        onPress={() => setOpen(true)}
        style={[styles.choice, { borderColor: t.border, backgroundColor: t.surface }, props.disabled && styles.disabled]}>
        <Text style={{ color: t.text }} numberOfLines={1}>
          {props.label ? `${props.label}: ` : ''}
          {shown} ▾
        </Text>
      </Pressable>
      <Modal visible={open} transparent animationType="fade" onRequestClose={() => setOpen(false)}>
        <Pressable style={styles.scrim} onPress={() => setOpen(false)}>
          <View style={[styles.sheet, { backgroundColor: t.background, borderColor: t.border }]}>
            {props.label ? <Text style={[styles.sheetTitle, { color: t.text }]}>{props.label}</Text> : null}
            <ScrollView>
              {props.options.map((o) => (
                <Pressable
                  key={String(o.value)}
                  accessibilityRole="button"
                  onPress={() => {
                    setOpen(false);
                    if (o.value !== props.value) props.onChange(o.value);
                  }}
                  style={({ pressed }) => [styles.option, { borderColor: t.border }, pressed && { backgroundColor: t.surface }]}>
                  <Text style={{ color: o.value === props.value ? t.accent : t.text, fontWeight: o.value === props.value ? '600' : '400' }}>
                    {o.label}
                  </Text>
                </Pressable>
              ))}
            </ScrollView>
          </View>
        </Pressable>
      </Modal>
    </>
  );
}

/** A label and its value, side by side. */
export function Row(props: { label: string; value: string | null | undefined; tone?: Tone; mono?: boolean }) {
  const t = useTheme();
  const colour = props.tone ? toneColour(t, props.tone) : t.text;
  return (
    <View style={styles.row}>
      <Text style={[styles.label, { color: t.muted }]}>{props.label}</Text>
      <Text selectable style={[styles.value, { color: colour }, props.mono && { fontFamily: MONO }, props.tone === 'err' && styles.bold]}>
        {props.value ?? '–'}
      </Text>
    </View>
  );
}

export function Pill(props: { text: string; tone?: Tone }) {
  const t = useTheme();
  const colour = toneColour(t, props.tone ?? '');
  return (
    <View style={[styles.pill, { borderColor: colour }]}>
      <Text style={[styles.small, { color: props.tone ? colour : t.text }]}>{props.text}</Text>
    </View>
  );
}

export function Section(props: { title: string; right?: ReactNode; children: ReactNode }) {
  const t = useTheme();
  return (
    <View style={[styles.section, { borderColor: t.border, backgroundColor: t.surface }]}>
      <View style={styles.sectionHead}>
        <Text style={[styles.sectionTitle, { color: t.text }]}>{props.title}</Text>
        {props.right}
      </View>
      {props.children}
    </View>
  );
}

export function Field(props: {
  label?: string;
  value: string;
  onChange: (text: string) => void;
  onDone?: (text: string) => void;
  numeric?: boolean;
  maxLength?: number;
  disabled?: boolean;
  width?: number;
}) {
  const t = useTheme();
  return (
    <View style={props.width ? { width: props.width } : styles.fieldWrap}>
      {props.label ? <Text style={[styles.small, { color: t.muted }]}>{props.label}</Text> : null}
      <TextInput
        accessibilityLabel={props.label}
        value={props.value}
        editable={!props.disabled}
        maxLength={props.maxLength}
        keyboardType={props.numeric ? 'numbers-and-punctuation' : 'default'}
        autoCapitalize="none"
        autoCorrect={false}
        onChangeText={props.onChange}
        onEndEditing={(e) => props.onDone?.(e.nativeEvent.text)}
        onSubmitEditing={(e) => props.onDone?.(e.nativeEvent.text)}
        style={[styles.field, { color: t.text, borderColor: t.border, backgroundColor: t.background }, props.disabled && styles.disabled]}
      />
    </View>
  );
}

export function Toggle(props: { label: string; value: boolean; onChange: (on: boolean) => void; disabled?: boolean }) {
  const t = useTheme();
  return (
    <View style={styles.toggle}>
      <Switch accessibilityLabel={props.label} value={props.value} onValueChange={props.onChange} disabled={props.disabled} />
      <Text style={[styles.toggleText, { color: props.disabled ? t.muted : t.text }]}>{props.label}</Text>
    </View>
  );
}

export function Muted(props: { children: ReactNode }) {
  const t = useTheme();
  return <Text style={[styles.small, { color: t.muted }]}>{props.children}</Text>;
}

/** A bar of `value` of `max`. */
export function Progress(props: { value: number; max: number }) {
  const t = useTheme();
  const share = props.max > 0 ? Math.min(1, Math.max(0, props.value / props.max)) : 0;
  return (
    <View style={[styles.progress, { backgroundColor: t.border }]}>
      <View style={{ width: `${share * 100}%`, height: '100%', backgroundColor: t.accent, borderRadius: 3 }} />
    </View>
  );
}

const styles = StyleSheet.create({
  button: { borderRadius: 6, borderWidth: 1, paddingHorizontal: 12, paddingVertical: 7 },
  buttonText: { fontWeight: '600' },
  disabled: { opacity: 0.4 },
  pressed: { opacity: 0.7 },
  buttonsBlock: { marginBottom: 6 },
  buttons: { flexDirection: 'row', flexWrap: 'wrap', gap: 6, marginBottom: 4 },
  small: { fontSize: 12 },
  bold: { fontWeight: '600' },
  choice: { borderWidth: 1, borderRadius: 6, paddingHorizontal: 10, paddingVertical: 7, alignSelf: 'flex-start' },
  scrim: { flex: 1, backgroundColor: 'rgba(0,0,0,0.4)', justifyContent: 'center', padding: 24 },
  sheet: { borderRadius: 10, borderWidth: 1, maxHeight: '75%', padding: 8, alignSelf: 'center', minWidth: 260, maxWidth: 480 },
  sheetTitle: { fontWeight: '600', padding: 8 },
  option: { paddingVertical: 10, paddingHorizontal: 8, borderBottomWidth: StyleSheet.hairlineWidth },
  row: { flexDirection: 'row', justifyContent: 'space-between', paddingVertical: 3, gap: 12 },
  label: { flexShrink: 0 },
  value: { flexShrink: 1, textAlign: 'right' },
  pill: { borderWidth: 1, borderRadius: 10, paddingHorizontal: 8, paddingVertical: 2, alignSelf: 'flex-start' },
  section: { borderWidth: 1, borderRadius: 8, padding: 12, marginBottom: 12 },
  sectionHead: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8, gap: 8 },
  sectionTitle: { fontSize: 15, fontWeight: '600' },
  fieldWrap: { marginBottom: 6 },
  field: { borderWidth: 1, borderRadius: 6, paddingHorizontal: 8, paddingVertical: 6, fontSize: 14 },
  toggle: { flexDirection: 'row', alignItems: 'center', gap: 8, paddingVertical: 3 },
  toggleText: { flexShrink: 1 },
  progress: { height: 6, borderRadius: 3, overflow: 'hidden', marginVertical: 6 },
});
