(() => {
  const animemoria = (globalThis.animemoria ??= { adapters: [] });
  animemoria.text = (document, selector) => document.querySelector(selector)?.textContent?.trim() || undefined;
})();
