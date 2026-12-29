(() => {
  const animemoria = globalThis.animemoria;
  const site = /\s*[|｜\-–]\s*(?:DMM\s*TV|DMMプレミアム|DMM\.com).*$/i;

  const structured = (document) => {
    for (const script of document.querySelectorAll('script[type="application/ld+json"]')) {
      let data;
      try {
        data = JSON.parse(script.textContent);
      } catch {
        continue;
      }
      const found = [data].flat().find((entry) => entry?.["@type"] === "TVEpisode");
      if (!found?.partOfSeries?.name) continue;
      const number = found.episodeNumber;
      return {
        workTitle: String(found.partOfSeries.name),
        episode: number === undefined ? animemoria.split(found.name).episode : String(number),
      };
    }
    return undefined;
  };

  const titled = (document) => {
    const candidates = [
      document.querySelector('meta[property="og:title"]')?.getAttribute("content"),
      document.title,
    ];
    for (const candidate of candidates) {
      const found = animemoria.split(candidate?.replace(site, ""));
      if (found.workTitle) return found;
    }
    return {};
  };

  animemoria.adapters.push({
    service: "dmmtv",
    hosts: ["tv.dmm.com"],
    read: (document) => structured(document) ?? titled(document),
  });
})();
