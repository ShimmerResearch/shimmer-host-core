/** Handing a file or text to the user: the share sheet (a file on iOS; its text on Android, where a
 * file needs a provider), and the clipboard. */

import Clipboard from '@react-native-clipboard/clipboard';
import { Platform, Share } from 'react-native';

import { baseName, readText } from '../files';

export async function shareFile(path: string): Promise<void> {
  if (Platform.OS === 'ios') await Share.share({ url: `file://${path}`, title: baseName(path) });
  else await Share.share({ title: baseName(path), message: await readText(path) });
}

export function copyText(text: string): void {
  Clipboard.setString(text);
}
