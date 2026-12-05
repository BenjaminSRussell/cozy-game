import React from 'react';
import { registerRootComponent } from 'expo';

import App from './App';
import { initGameStore } from './src/store/gameStore';
import { WasmGate } from './src/wasm/WasmGate';

// The game rules live in the Rust/WASM core: render nothing until it has loaded, then restore the
// persisted store state into it (WasmGate -> onReady).
function Root() {
  return React.createElement(WasmGate, { onReady: initGameStore, children: React.createElement(App) });
}

// registerRootComponent calls AppRegistry.registerComponent('main', () => Root);
// It also ensures that whether you load the app in Expo Go or in a native build,
// the environment is set up appropriately
registerRootComponent(Root);
