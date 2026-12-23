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
  // Troca o Ruffle do site pelo corrigido que vem no app (menos memória). Se algo falhar antes de ele
  // assumir, o do site é carregado normalmente.
  let motor = "site";
  const inserir = Node.prototype.appendChild;
  Node.prototype.appendChild = function (no) {
    if (no instanceof HTMLScriptElement && /\/ruffle\.js$/.test(no.src) && window.eclipseMotor) {
      const iniciar = window.eclipseMotor;
      window.eclipseMotor = null; // libera o texto do motor depois de usado
      try {
        iniciar();
        motor = "corrigido";
        queueMicrotask(() => no.onload && no.onload());
        return no;
      } catch (falha) {
        console.error("[Eclipse] Motor do app falhou; usando o do site.", falha);
      }
    }
    return inserir.call(this, no);
  };
  function decodificar(texto) {
    if (Uint8Array.fromBase64) return Uint8Array.fromBase64(texto);
    const bruto = atob(texto);
    const bytes = new Uint8Array(bruto.length);
    for (let i = 0; i < bytes.length; i++) bytes[i] = bruto.charCodeAt(i);
    return bytes;
  }
  const buscar = window.fetch.bind(window);
  window.fetch = async (entrada, init) => {
    const endereco = String((entrada && entrada.url) || entrada);
    if (motor === "corrigido" && /\/ruffle_web_bg\.[^/]*\.wasm$/.test(endereco)) {
      const bytes = decodificar(await window.webkit.messageHandlers.motor.postMessage("wasm"));
      return new Response(bytes, { headers: { "Content-Type": "application/wasm", "Content-Length": bytes.length } });
    }
    return buscar(entrada, init);
  };

  let atual;
  Object.defineProperty(window, "RufflePlayer", {
    configurable: true,
    get: () => atual,
    set(valor) {
      atual = valor;
      if (valor && typeof valor.newest === "function") aliviar(valor);
    },
  });

  // Memória do Ruffle (WebAssembly), enviada ao app a cada 2 s. Só os números saem da página.
  // `mb` é a reservada (o WebAssembly nunca devolve); `uso` e `texturas` são o que o jogo ocupa agora.
  let memoria = null;
  let funcoes = {};
  const guardar = (resultado) => {
    const instancia = resultado.instance || resultado;
    if (instancia.exports && instancia.exports.memory) {
      memoria = instancia.exports.memory;
      funcoes = instancia.exports;
    }
    return resultado;
  };
  for (const nome of ["instantiate", "instantiateStreaming"]) {
    const original = WebAssembly[nome];
    if (original) WebAssembly[nome] = (...args) => original.apply(WebAssembly, args).then(guardar);
  }
  window.eclipseMemoria = () => (memoria ? Math.round(memoria.buffer.byteLength / 1048576) : 0);
  const emMB = (nome) => (funcoes[nome] ? Math.round((funcoes[nome]() >>> 0) / 1048576) : 0);
  setInterval(() => {
    const uso = emMB("ruffle_live_bytes");
    const texturas = emMB("ruffle_texture_bytes");
    const canal = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.memoria;
    if (canal) canal.postMessage({ mb: window.eclipseMemoria(), uso, texturas, motor });
    const onde = document.getElementById("onde");
    if (!onde) return;
    let campo = document.getElementById("eclipse-memoria");
    if (!campo) {
      campo = document.createElement("span");
      campo.id = "eclipse-memoria";
      onde.after(campo);
    }
    campo.textContent = `Memória: ${uso} MB em uso, ${window.eclipseMemoria()} MB reservados, ${texturas} MB de imagens (motor ${motor})`;
  }, 2000);
})();
