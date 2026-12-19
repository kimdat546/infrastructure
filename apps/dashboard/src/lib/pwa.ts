// Client side of the PWA: register the service worker, surface a waiting update and
// re-authenticate with a full-page navigation when the worker sees an Access redirect.
const REAUTH_KEY = 'infra-reauth-at';
const REAUTH_INTERVAL_MS = 60_000;

export type PwaHooks = {
  /** A new version is installed and waiting; call `apply` after the user accepts. */
  onUpdate(apply: () => void): void;
};

// A full-page navigation lets Cloudflare Access show its login inside the installed app
// (iOS standalone apps keep their own cookie jar). Rate-limited so a persistent denial
// cannot become a reload loop; the page keeps showing its Access-denied state instead.
export function reauthenticate(now = Date.now(), storage: Pick<Storage, 'getItem' | 'setItem'> = sessionStorage,
  navigate: () => void = () => location.reload()): boolean {
  try {
    const last = Number(storage.getItem(REAUTH_KEY));
    if (Number.isFinite(last) && last > 0 && now - last < REAUTH_INTERVAL_MS) return false;
    storage.setItem(REAUTH_KEY, String(now));
  } catch { /* storage unavailable: still navigate once */ }
  navigate();
  return true;
}

export function registerPwa({ onUpdate }: PwaHooks): () => void {
  if (!('serviceWorker' in navigator) || !window.isSecureContext) return () => {};
  const container = navigator.serviceWorker;
  let accepted = false;
  let registration: ServiceWorkerRegistration | undefined;
  const offer = (worker: ServiceWorker) =>
    onUpdate(() => { accepted = true; worker.postMessage({ type: 'SKIP_WAITING' }); });
  const watch = (reg: ServiceWorkerRegistration) => {
    // Only an update over an existing controller is "new"; a first install stays silent.
    if (reg.waiting && container.controller) offer(reg.waiting);
    reg.addEventListener('updatefound', () => {
      const worker = reg.installing;
      worker?.addEventListener('statechange', () => {
        if (worker.state === 'installed' && container.controller) offer(worker);
      });
    });
  };
  const onController = () => { if (accepted) location.reload(); };
  const onMessage = (event: MessageEvent) => {
    if (event.data && typeof event.data === 'object' && event.data.type === 'access-session-expired') reauthenticate();
  };
  // Installed apps are resumed rather than reloaded; check for a new version on resume.
  const onVisible = () => { if (document.visibilityState === 'visible') registration?.update().catch(() => {}); };
  container.addEventListener('controllerchange', onController);
  container.addEventListener('message', onMessage);
  document.addEventListener('visibilitychange', onVisible);
  container.register('/service-worker.js', { scope: '/', updateViaCache: 'none' })
    .then(reg => { registration = reg; watch(reg); })
    // Registration can fail behind an expired Access session; the site still works online.
    .catch(() => {});
  return () => {
    container.removeEventListener('controllerchange', onController);
    container.removeEventListener('message', onMessage);
    document.removeEventListener('visibilitychange', onVisible);
  };
}
