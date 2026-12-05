const path = require('path');
const { getDefaultConfig } = require('expo/metro-config');

const config = getDefaultConfig(__dirname);

// Zustand's "import" export condition resolves to ESM builds (esm/middleware.mjs) that read
// `import.meta.env`, which the classic-script web bundle cannot parse ("Cannot use 'import.meta'
// outside a module"). Pin zustand to its CommonJS builds.
const upstreamResolve = config.resolver.resolveRequest;
config.resolver.resolveRequest = (context, moduleName, platform) => {
  if (moduleName === 'zustand' || moduleName.startsWith('zustand/')) {
    const sub = moduleName === 'zustand' ? 'index.js' : `${moduleName.slice('zustand/'.length)}.js`;
    return { type: 'sourceFile', filePath: path.join(__dirname, 'node_modules', 'zustand', sub) };
  }
  return (upstreamResolve ?? context.resolveRequest)(context, moduleName, platform);
};

module.exports = config;
