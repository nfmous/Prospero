// Runs at document start in every trade view. The native application owns the
// budget, so separate WebViews cannot each spend the same allowance.
pub fn script(id: usize) -> String {
    const SCRIPT: &str = r#"
    (() => {
      if (location.origin !== 'https://www.pathofexile.com') return;
      const nativeFetch = window.fetch;
      if (!nativeFetch) return;
      let sequence = Date.now() * 1000;
      const waiting = new Map();
      window.prosperoFetchPermit = request => {
        const item = waiting.get(request);
        if (item) { waiting.delete(request); item.resolve(); }
      };
      const isTradeFetch = input => {
        try { return new URL(input?.url || input, location.href).pathname.startsWith('/api/trade/fetch/'); }
        catch (_) { return false; }
      };
      window.fetch = async function (...args) {
        if (!isTradeFetch(args[0])) return nativeFetch.apply(this, args);
        const request = ++sequence;
        const signal = args[1]?.signal || args[0]?.signal;
        await new Promise((resolve, reject) => {
          if (signal?.aborted) { reject(signal.reason || new DOMException('Aborted', 'AbortError')); return; }
          const abort = () => { waiting.delete(request); reject(signal.reason || new DOMException('Aborted', 'AbortError')); };
          waiting.set(request, {resolve: () => { signal?.removeEventListener('abort', abort); resolve(); }});
          signal?.addEventListener('abort', abort, {once: true});
          window.ipc.postMessage('fetch-queue:__ID__:' + request);
        });
        const response = await nativeFetch.apply(this, args);
        if (response.status === 429) {
          const seconds = Number(response.headers.get('Retry-After'));
          window.ipc.postMessage('fetch-retry:__ID__:' + (Number.isFinite(seconds) && seconds > 0 ? Math.ceil(seconds) : 300));
        }
        return response;
      };
    })();
    "#;
    SCRIPT.replace("__ID__", &id.to_string())
}
