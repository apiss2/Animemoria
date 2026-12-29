(() => {
  const animemoria = globalThis.animemoria;

  const area = (element) => {
    const box = element.getBoundingClientRect();
    return box.width * box.height;
  };

  animemoria.mainVideo = (document) =>
    [...document.querySelectorAll("video")]
      .filter((video) => area(video) > 0)
      .sort((a, b) => area(b) - area(a))[0];

  const read = (adapter, document) => {
    try {
      return adapter.read(document);
    } catch {
      return {};
    }
  };

  animemoria.report = (window) => {
    const { document, location } = window;
    const adapter = animemoria.adapters.find((candidate) => candidate.hosts.includes(location.hostname));
    const video = adapter && animemoria.mainVideo(document);
    if (!video) return undefined;
    const { workTitle, episode } = read(adapter, document);
    const box = video.getBoundingClientRect();
    return {
      type: "playback",
      service: adapter.service,
      tabTitle: document.title,
      url: location.href,
      playing: !video.paused && !video.ended,
      position: Number.isFinite(video.currentTime) ? video.currentTime : undefined,
      workTitle,
      episode,
      confidence: workTitle ? (episode ? 0.95 : 0.8) : 0,
      video: {
        left: box.left,
        top: box.top,
        width: box.width,
        height: box.height,
        innerWidth: window.innerWidth,
        innerHeight: window.innerHeight,
        devicePixelRatio: window.devicePixelRatio,
        videoWidth: video.videoWidth,
        videoHeight: video.videoHeight,
      },
    };
  };

  animemoria.watch = (window, send) => {
    const heartbeat = 1000;
    const settle = 250;
    let sent = -Infinity;
    let pending;

    const emit = () => {
      const message = animemoria.report(window);
      if (!message) return;
      sent = window.performance.now();
      send(message);
    };
    const later = () => {
      window.clearTimeout(pending);
      pending = window.setTimeout(emit, settle);
    };

    for (const name of ["play", "playing", "pause", "ended", "seeked", "loadedmetadata"]) {
      window.document.addEventListener(name, emit, true);
    }
    window.document.addEventListener(
      "timeupdate",
      () => {
        if (window.performance.now() - sent >= heartbeat) emit();
      },
      true,
    );
    for (const name of ["resize", "scroll", "fullscreenchange"]) {
      window.addEventListener(name, later, true);
    }
    window.addEventListener("pagehide", () => {
      const message = animemoria.report(window);
      if (message) send({ ...message, playing: false });
    });
    emit();
  };
})();
