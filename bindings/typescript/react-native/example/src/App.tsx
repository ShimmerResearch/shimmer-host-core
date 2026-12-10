/**
 * Shimmer Capture on React Native (bindings/CAPTURE.md); or, opened as hostcore://test, the test
 * mode that replays the conformance files and runs the checks on the native core; or, opened as
 * hostcore://hil?unit=..., the HIL mode on a real unit over BLE (src/hil). The link may also arrive
 * once the app is open, as it does on a Mac.
 */

import { useEffect, useMemo, useState } from 'react';
import { Linking } from 'react-native';

import { loadNative } from '@shimmerresearch/host-core-react-native';

import CaptureScreen from './capture/ui/Capture';
import HilMode from './hil/HilMode';
import { isHilLink } from './hil/options.ts';
import TestMode from './TestMode';

export default function App() {
  const [mode, setMode] = useState<'capture' | 'test' | 'hil' | null>(null);
  const [url, setUrl] = useState('');
  const lib = useMemo(() => loadNative(), []);
  useEffect(() => {
    const modeOf = (u: string | null | undefined) => (u?.startsWith('hostcore://test') ? 'test' : isHilLink(u) ? 'hil' : 'capture');
    void Linking.getInitialURL()
      .then((u) => {
        setUrl(u ?? '');
        setMode(modeOf(u));
      })
      .catch(() => setMode('capture'));
    // A link that arrives once the app is open: on a Mac ("Designed for iPad") the link the app
    // was opened with comes this way, after launch, and not as the initial URL. Only a test or
    // HIL link changes the mode; any other leaves the app as it is.
    const later = Linking.addEventListener('url', ({ url: u }) => {
      const m = modeOf(u);
      if (m === 'capture') return;
      setUrl(u);
      setMode(m);
    });
    return () => later.remove();
  }, []);
  if (mode === null) return null;
  if (mode === 'hil') return <HilMode url={url} lib={lib} />;
  return mode === 'test' ? <TestMode /> : <CaptureScreen lib={lib} />;
}
