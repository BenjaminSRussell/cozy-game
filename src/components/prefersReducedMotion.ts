type MatchMedia = (query: string) => { matches?: boolean };

/** DOM media query (host preference, not game logic). */
export function prefersReducedMotion(): boolean {
  const host = globalThis as { matchMedia?: MatchMedia };
  if (typeof host.matchMedia !== 'function') return false;
  return host.matchMedia('(prefers-reduced-motion: reduce)').matches === true;
}
