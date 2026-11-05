/** The screen's colours, for the system's light and dark appearance: React Native's text is black on
 * any background otherwise. */

import { createContext, useContext } from 'react';
import { Platform } from 'react-native';

export const THEMES = {
  light: {
    background: '#ffffff',
    surface: '#f4f6f8',
    border: '#d0d7de',
    text: '#1f2328',
    muted: '#59636e',
    accent: '#0969da',
    onAccent: '#ffffff',
    ok: '#1a7f37',
    warn: '#9a6700',
    err: '#cf222e',
    grid: '#e3e7eb',
  },
  dark: {
    background: '#0d1117',
    surface: '#161b22',
    border: '#30363d',
    text: '#e6edf3',
    muted: '#9198a1',
    accent: '#2f81f7',
    onAccent: '#ffffff',
    ok: '#3fb950',
    warn: '#d29922',
    err: '#f85149',
    grid: '#21262d',
  },
};
export type Theme = (typeof THEMES)['light'];

export const ThemeContext = createContext<Theme>(THEMES.light);
export const useTheme = (): Theme => useContext(ThemeContext);

export const MONO = Platform.OS === 'ios' ? 'Menlo' : 'monospace';

export type Tone = 'on' | 'warn' | 'err' | '';
export const toneColour = (t: Theme, tone: Tone): string =>
  tone === 'on' ? t.ok : tone === 'warn' ? t.warn : tone === 'err' ? t.err : t.muted;
