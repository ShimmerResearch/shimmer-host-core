/**
 * Shimmer Capture on React Native (bindings/CAPTURE.md), or, opened as logandstream://test, the test
 * mode that replays the conformance files and runs the checks on the native core.
 */

import { useEffect, useMemo, useState } from 'react';
import { Linking } from 'react-native';

import { loadNative } from '@shimmerresearch/logandstream-react-native';

import CaptureScreen from './capture/CaptureScreen';
import TestMode from './TestMode';

export default function App() {
  const [mode, setMode] = useState<'capture' | 'test' | null>(null);
  const lib = useMemo(() => loadNative(), []);
  useEffect(() => {
    void Linking.getInitialURL()
      .then((url) => setMode(url?.startsWith('logandstream://test') ? 'test' : 'capture'))
      .catch(() => setMode('capture'));
  }, []);
  if (mode === null) return null;
  return mode === 'test' ? <TestMode /> : <CaptureScreen lib={lib} />;
}
