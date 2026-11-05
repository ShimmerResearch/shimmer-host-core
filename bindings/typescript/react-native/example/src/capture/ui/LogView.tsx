/** The event log (bindings/CAPTURE.md): what each device reported and what the app did, newest
 * first, filtered to errors or to warnings and errors, saved, and Copy summary for a bug report. */

import { useState } from 'react';
import { StyleSheet, Text, View } from 'react-native';

import { LogLevel, logLine } from '../log';
import type { CaptureModel } from '../model';
import { Button, Buttons, Choice, Muted, Section } from './controls';
import { copyText, shareFile } from './share';
import { MONO, useTheme } from './theme';

const SHOWN = 300;

export function LogView(props: { model: CaptureModel }) {
  const t = useTheme();
  const m = props.model;
  const [minimum, setMinimum] = useState<LogLevel>(LogLevel.INFO);
  const entries = m.log.filter((e) => e.level >= minimum);
  const shown = entries.slice(-SHOWN).reverse();
  return (
    <Section title={`Event log (${entries.length})`}>
      <Buttons>
        <Choice
          label="Show"
          value={minimum}
          options={[
            { value: LogLevel.INFO, label: 'everything' },
            { value: LogLevel.WARNING, label: 'warnings and errors' },
            { value: LogLevel.ERROR, label: 'errors' },
          ]}
          onChange={setMinimum}
        />
        <Button title="Save" kind="plain" onPress={() => void m.saveLog(minimum).then(shareFile)} />
        <Button title="Copy" kind="plain" onPress={() => copyText(m.logText(minimum))} />
        <Button title="Copy summary" kind="plain" onPress={() => copyText(m.summary())} />
      </Buttons>
      {entries.length > SHOWN ? <Muted>The last {SHOWN} shown, newest first; Save keeps them all.</Muted> : null}
      <View>
        {shown.map((e, i) => (
          <Text
            key={`${e.time}-${i}`}
            selectable
            style={[styles.line, { color: e.level === LogLevel.ERROR ? t.err : e.level === LogLevel.WARNING ? t.warn : t.text }]}>
            {logLine(e)}
          </Text>
        ))}
      </View>
    </Section>
  );
}

const styles = StyleSheet.create({
  line: { fontFamily: MONO, fontSize: 11, paddingVertical: 1 },
});
