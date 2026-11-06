/**
 * Shimmer Capture on React Native (bindings/CAPTURE.md); or, opened as logandstream://test, the test
 * mode that replays the conformance files and runs the checks on the native core; or, opened as
 * logandstream://hil?unit=..., the HIL mode on a real unit over BLE (src/hil).
 */

import { useEffect, useMemo, useState } from 'react';
import { Linking } from 'react-native';

import { loadNative } from '@shimmerresearch/logandstream-react-native';

import CaptureScreen from './capture/ui/Capture';
import HilMode from './hil/HilMode';
import { isHilLink } from './hil/options.ts';
import TestMode from './TestMode';

export default function App() {
  const [mode, setMode] = useState<'capture' | 'test' | 'hil' | null>(null);
  const [url, setUrl] = useState('');
  const lib = useMemo(() => loadNative(), []);
  useEffect(() => {
    void Linking.getInitialURL()
      .then((u) => {
        setUrl(u ?? '');
        setMode(u?.startsWith('logandstream://test') ? 'test' : isHilLink(u) ? 'hil' : 'capture');
      })
      .catch(() => setMode('capture'));
  }, []);
  if (mode === null) return null;
  if (mode === 'hil') return <HilMode url={url} lib={lib} />;
  return mode === 'test' ? <TestMode /> : <CaptureScreen lib={lib} />;
}
