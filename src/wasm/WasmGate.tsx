import React, { useEffect, useState } from 'react';
import { ActivityIndicator, Text, View } from 'react-native';
import { bootWasm, wasmSupported } from './index';

/**
 * Wrap the app root: children render only after the WASM core has initialised, so wrapper code in
 * the store/engine can call into Rust synchronously. Shows a spinner while loading and a message on
 * platforms without WebAssembly (native Hermes) or when the .wasm failed to load.
 */
export function WasmGate({ children, seed, onReady }: { children: React.ReactNode; seed?: number; onReady?: () => void }) {
  const [state, setState] = useState<'loading' | 'ready' | { error: string }>('loading');
  useEffect(() => {
    let alive = true;
    bootWasm(seed).then(
      () => {
        if (!alive) return;
        try {
          onReady?.();
          setState('ready');
        } catch (e) {
          setState({ error: e instanceof Error ? e.message : String(e) });
        }
      },
      (e: unknown) => alive && setState({ error: e instanceof Error ? e.message : String(e) }),
    );
    return () => {
      alive = false;
    };
  }, [seed]);
  if (state === 'ready') return <>{children}</>;
  if (typeof state === 'object') {
    return (
      <View style={{ flex: 1, alignItems: 'center', justifyContent: 'center', padding: 24 }}>
        <Text accessibilityRole="alert">{wasmSupported() ? `Failed to load game core: ${state.error}` : 'This build needs WebAssembly (web only).'}</Text>
      </View>
    );
  }
  return (
    <View style={{ flex: 1, alignItems: 'center', justifyContent: 'center' }}>
      <ActivityIndicator />
    </View>
  );
}
