(() => {
  const api = globalThis.browser ?? globalThis.chrome;
  const host = "dev.animemoria.host";
  const retryAfter = 5000;
  let port;
  let failedAt = -Infinity;

  const connect = () => {
    const opened = api.runtime.connectNative(host);
    opened.onMessage.addListener(() => {});
    opened.onDisconnect.addListener(() => {
      void api.runtime.lastError;
      if (port === opened) port = undefined;
      failedAt = Date.now();
    });
    return opened;
  };

  api.runtime.onMessage.addListener((message) => {
    if (message?.type !== "playback") return;
    if (!port && Date.now() - failedAt < retryAfter) return;
    port ??= connect();
    port.postMessage(message);
  });
})();
