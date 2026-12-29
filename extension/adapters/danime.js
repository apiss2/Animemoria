(() => {
  const animemoria = globalThis.animemoria;

  animemoria.adapters.push({
    service: "danime",
    hosts: ["animestore.docomo.ne.jp"],
    read: (document) => ({
      workTitle: animemoria.text(document, ".backInfoTxt1"),
      episode: animemoria.text(document, ".backInfoTxt2"),
    }),
  });
})();
