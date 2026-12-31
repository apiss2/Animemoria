(() => {
  const api = globalThis.browser ?? globalThis.chrome;
  globalThis.animemoria.watch(window, (message) => {
    api.runtime.sendMessage(message)?.catch?.(() => {});
  });
})();
