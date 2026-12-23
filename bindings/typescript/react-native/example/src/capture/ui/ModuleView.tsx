/**
 * The Bluetooth module's update (bindings/CAPTURE.md): a Shimmer3R's IF820 updated over BLE with an
 * image the user picks (nothing is bundled). It asks first, naming the device and the file; shows
 * the bytes taken and what the update is doing; Cancel stops it before the image is verified.
 */

import { errorCodes, isErrorWithCode, keepLocalCopy, pick } from '@react-native-documents/picker';
import { useState } from 'react';
import { Alert, View } from 'react-native';

import { fmtBytes } from '@shimmerresearch/host-core/capture';

import { errorText, type Device } from '../device';
import { readBytes } from '../files';
import { LogLevel } from '../log';
import { Button, Buttons, Muted, Pill, Progress, Row, Section } from './controls';

export function ModuleView(props: { device: Device | null }) {
  const d = props.device;
  const [image, setImage] = useState<{ name: string; bytes: Uint8Array } | null>(null);

  const choose = async (): Promise<void> => {
    try {
      const [file] = await pick({ mode: 'import' });
      const [copy] = await keepLocalCopy({ files: [{ uri: file.uri, fileName: file.name ?? 'image.bin' }], destination: 'cachesDirectory' });
      if (copy.status !== 'success') throw new Error(copy.copyError);
      const bytes = await readBytes(decodeURIComponent(copy.localUri.replace(/^file:\/\//, '')));
      setImage({ name: file.name ?? 'image.bin', bytes });
      d?.say(LogLevel.INFO, `the module's image: ${d.moduleImageLine(file.name ?? 'image.bin', bytes)}`);
    } catch (e) {
      if (isErrorWithCode(e) && e.code === errorCodes.OPERATION_CANCELED) return;
      d?.say(LogLevel.ERROR, `the image was not read: ${errorText(e)}`);
    }
  };

  if (!d) {
    return (
      <Section title="Bluetooth module">
        <Muted>Connect a Shimmer3R over BLE to update its Bluetooth module.</Muted>
      </Section>
    );
  }
  const f = d.f;
  const why = d.moduleUpdateBlocked ?? (image ? null : 'choose the module’s image first');
  const r = f.moduleResult;
  const update = (): void => {
    if (!image) return;
    Alert.alert('Update the Bluetooth module?', `${d.target.name} with ${image.name} (${fmtBytes(image.bytes.length)}). Every other command waits while it runs; the module restarts once it has taken the image, which ends the session.`, [
      { text: 'Cancel', style: 'cancel' },
      { text: 'Update', style: 'destructive', onPress: () => void d.updateModule(image.bytes) },
    ]);
  };
  return (
    <View>
      <Section
        title={`Bluetooth module: ${d.target.name}`}
        right={<Pill text={f.updatingModule ? 'updating' : r ? (r.complete ? 'taken: the module restarts' : r.cancelled ? 'cancelled' : 'not updated') : image ? d.moduleImageLine(image.name, image.bytes) : 'no image'} tone={r ? (r.complete ? 'on' : r.cancelled ? '' : 'err') : ''} />}>
        <Row label="Version" value={f.bluetoothModule ?? 'not read'} />
        <Buttons why={[why]}>
          <Button title="Read version" kind="plain" onPress={() => void d.readBluetoothModule()} blocked={d.ready ? null : `the device is ${f.state}`} />
          <Button title="Choose the image" kind="plain" onPress={() => void choose()} disabled={f.updatingModule} blocked={d.usbBlocks('module')} />
          <Button title="Update" kind="danger" onPress={update} blocked={why} />
          <Button title="Cancel" onPress={() => d.cancelModuleUpdate()} disabled={!f.updatingModule} />
        </Buttons>
        {f.updatingModule || f.moduleTotal ? (
          <>
            <Progress value={f.moduleSent} max={f.moduleTotal} />
            <Muted>
              {fmtBytes(f.moduleSent)} of {fmtBytes(f.moduleTotal)} taken{f.moduleStatus ? `: ${f.moduleStatus}` : ''}
            </Muted>
          </>
        ) : null}
        {r ? (
          <>
            <Row label="Result" value={r.message} tone={r.complete ? 'on' : r.cancelled ? '' : 'err'} />
            <Row label="Sent" value={`${fmtBytes(r.bytes)}, CRC-32 ${r.crc32.toString(16).padStart(8, '0')}, ${r.chunk}-byte writes, ${(r.durationMs / 1000).toFixed(1)} s`} />
            {r.complete ? <Muted>Connect again to read its new version.</Muted> : null}
          </>
        ) : null}
        <Muted>A Shimmer3R on LogAndStream v1.01.022 or later, over BLE. Cancel stops it before the image is verified, and the module keeps its firmware; after that it runs to its end.</Muted>
      </Section>
    </View>
  );
}
