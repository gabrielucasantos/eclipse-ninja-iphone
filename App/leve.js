// Roda dentro da página, antes dos scripts do site: qualidade leve no Ruffle e medição da memória do jogo.
(function () {
  "use strict";
  Object.defineProperty(window, "devicePixelRatio", { configurable: true, get: () => 1 });

  // Todo jogo criado pelo Ruffle abre com qualidade "low" (sem suavização de bordas).
  function aliviar(publico) {
    const newest = publico.newest.bind(publico);
    publico.newest = () => {
      const fonte = newest();
      if (!fonte || fonte.eclipseLeve) return fonte;
      const createPlayer = fonte.createPlayer.bind(fonte);
      fonte.createPlayer = () => {
        const player = createPlayer();
        const ruffle = player.ruffle.bind(player);
        player.ruffle = (...args) => {
          const api = ruffle(...args);
          if (!api.eclipseLeve) {
            const load = api.load.bind(api);
            api.load = (opcoes) => {
              window.eclipseQualidade = "low";
              return load({ ...opcoes, quality: "low" });
            };
            api.eclipseLeve = true;
          }
          return api;
        };
        return player;
      };
      fonte.eclipseLeve = true;
      return fonte;
    };
  }
  let atual;
  Object.defineProperty(window, "RufflePlayer", {
    configurable: true,
    get: () => atual,
    set(valor) {
      atual = valor;
      if (valor && typeof valor.newest === "function") aliviar(valor);
    },
  });

  // Memória do Ruffle (WebAssembly), enviada ao app a cada 2 s. Só o número sai da página.
  let memoria = null;
  const guardar = (resultado) => {
    const instancia = resultado.instance || resultado;
    if (instancia.exports && instancia.exports.memory) memoria = instancia.exports.memory;
    return resultado;
  };
  for (const nome of ["instantiate", "instantiateStreaming"]) {
    const original = WebAssembly[nome];
    if (original) WebAssembly[nome] = (...args) => original.apply(WebAssembly, args).then(guardar);
  }
  window.eclipseMemoria = () => (memoria ? Math.round(memoria.buffer.byteLength / 1048576) : 0);
  setInterval(() => {
    const canal = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.memoria;
    if (canal) canal.postMessage(window.eclipseMemoria());
  }, 2000);
})();
