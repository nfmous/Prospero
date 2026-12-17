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
      // Some Trade2 rows have only a number and an unlabeled currency icon.
      // Keep just the price by listing ID, reusing responses already fetched by the site.
      const prices = new Map();
      window.prosperoListingPrice = id => prices.get(id);
      function readPrices(response) {
        if (!response.ok || !response.url.startsWith('https://www.pathofexile.com/api/trade2/fetch/')) return;
        response.clone().json().then(data => {
          if (!Array.isArray(data?.result)) return;
          let changed = false;
          for (const row of data.result) {
            const price = row?.listing?.price;
            if (!row?.id || typeof price?.currency !== 'string' || !Number.isFinite(price.amount) || price.amount <= 0) continue;
            prices.delete(row.id);
            prices.set(row.id, {amount:price.amount, currency:price.currency});
            if (prices.size > 512) prices.delete(prices.keys().next().value);
            changed = true;
          }
          if (changed) window.dispatchEvent(new Event('prospero-prices'));
        }).catch(() => {});
      }
      window.prosperoFetchPermit = request => {
        const item = waiting.get(request);
        if (item) { waiting.delete(request); item.resolve(); }
      };
      const isTradeFetch = input => {
        try { return /^\/api\/trade2?\/fetch\//.test(new URL(input?.url || input, location.href).pathname); }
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
        let response;
        try {
          response = await nativeFetch.apply(this, args);
          try { readPrices(response); } catch (_) { /* Keep the site's response usable. */ }
          if (response.status === 429) {
            const seconds = Number(response.headers.get('Retry-After'));
            window.ipc.postMessage('fetch-retry:__ID__:' + (Number.isFinite(seconds) && seconds > 0 ? Math.ceil(seconds) : 300));
          }
          return response;
        } finally {
          const rules = (response?.headers.get('X-Rate-Limit-Rules') || 'ip').split(',');
          const policies = rules.map(rule => {
            const name = rule.trim();
            return [response?.headers.get('X-Rate-Limit-' + name), response?.headers.get('X-Rate-Limit-' + name + '-State')];
          }).filter(pair => pair[0] && pair[1]);
          window.ipc.postMessage('fetch-finished:__ID__:' + JSON.stringify({request, policies}));
        }
      };
    })();
    "#;
    SCRIPT.replace("__ID__", &id.to_string())
}
