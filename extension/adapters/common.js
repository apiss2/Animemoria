(() => {
  const animemoria = (globalThis.animemoria ??= { adapters: [] });
  const marker = /(第\s*[0-9０-９〇一二三四五六七八九十百.]+\s*(?:話|回|夜|羽)|[#＃]\s*[0-9０-９]+|(?:episode|ep\.?)\s*[0-9]+|[0-9０-９]+\s*話|特別[編篇]|番外[編篇]|総集[編篇])/i;

  animemoria.text = (document, selector) => document.querySelector(selector)?.textContent?.trim() || undefined;

  animemoria.split = (text) => {
    const found = text?.match(marker);
    if (!found) return {};
    const title = text.slice(0, found.index).replace(/[\s\-|:：/「『（(【]+$/u, "").trim();
    return { workTitle: title || undefined, episode: found[0] };
  };
})();
