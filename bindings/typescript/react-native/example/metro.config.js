const path = require('path');
const { getDefaultConfig } = require('@react-native/metro-config');
const { withMetroConfig } = require('react-native-monorepo-config');

// The package (..), and the TypeScript binding it sits under (../..): what every platform shares, from
// its source, and the conformance replays its tests run (test/conformance).
const root = path.resolve(__dirname, '..');
const binding = path.resolve(root, '..');

/**
 * Metro configuration
 * https://facebook.github.io/metro/docs/configuration
 *
 * @type {import('metro-config').MetroConfig}
 */
const config = withMetroConfig(getDefaultConfig(__dirname), {
  root,
  dirname: __dirname,
  // Two npm projects, not workspaces: the package root is the one other package, which it adds itself.
  workspaces: [],
  conditions: ['shimmerresearch-host-core-react-native-source'],
});

config.watchFolders = [...config.watchFolders, path.join(binding, 'src'), path.join(binding, 'test')];
// What those files import that they cannot find above them (Babel's helpers) comes from here.
config.resolver.nodeModulesPaths = [path.join(__dirname, 'node_modules'), ...(config.resolver.nodeModulesPaths ?? [])];
const resolveRequest = config.resolver.resolveRequest;
config.resolver.resolveRequest = (context, name, platform) => {
  const entries = {
    '@shimmerresearch/host-core': 'index.ts',
    '@shimmerresearch/host-core/logandstream': 'logandstream.ts',
    '@shimmerresearch/host-core/smartdock': 'smartdock.ts',
    '@shimmerresearch/host-core/neurolynq': 'neurolynq.ts',
    '@shimmerresearch/host-core/verisense': 'verisense.ts',
    '@shimmerresearch/host-core/if820': 'if820.ts',
    '@shimmerresearch/host-core/gatt': 'gatt.ts',
    '@shimmerresearch/host-core/capture': 'capture.ts',
  };
  if (entries[name]) return { type: 'sourceFile', filePath: path.join(binding, 'src', entries[name]) };
  return (resolveRequest ?? context.resolveRequest)(context, name, platform);
};

module.exports = config;
