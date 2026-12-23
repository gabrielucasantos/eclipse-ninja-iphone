// Ajustes para jogar no celular e no tablet (tela de toque). No computador este arquivo não faz nada.
//
// 1. Memória: o Ruffle desenha em (tamanho da tela do jogo x devicePixelRatio). Num iPhone isso triplica cada
//    lado; ao diminuir o zoom, o palco ainda cresce até 1920x1080. O limite abaixo segura esse tamanho.
// 2. Enquadramento: durante o jogo, a página passa a ter a largura exata para caber o mínimo do cliente
//    (1020x600) na tela, sem o jogador mexer no zoom.
// 3. Tela cheia: aberto pela Tela de Início, o site fica sem as barras do Safari; a barra da página vira um
//    botão pequeno.
(function () {
  "use strict";

  if (!matchMedia("(pointer: coarse)").matches) return;

  // Nitidez do jogo: 1 gasta menos memória. Se ficar estável e a imagem parecer borrada, tente 1.5.
  const DENSIDADE_MAXIMA = 1;
  const LARGURA_MINIMA = 1020;
  const ALTURA_MINIMA = 600;
  const FOLGA = 12;

  // Precisa valer antes de o Ruffle ser carregado (jogo.js só o carrega ao abrir o jogo).
  const densidade = Math.min(window.devicePixelRatio || 1, DENSIDADE_MAXIMA);
  Object.defineProperty(window, "devicePixelRatio", { configurable: true, get: () => densidade });

  function meta(nome, conteudo) {
    const elemento = document.createElement("meta");
    elemento.name = nome;
    elemento.content = conteudo;
    document.head.appendChild(elemento);
  }
  meta("apple-mobile-web-app-capable", "yes");
  meta("apple-mobile-web-app-title", "Eclipse Ninja");
  meta("apple-mobile-web-app-status-bar-style", "black");

  const estilo = document.createElement("style");
  estilo.textContent = `
    .moldura { grid-template-rows: minmax(0, 1fr); touch-action: none; overscroll-behavior: none;
      -webkit-user-select: none; user-select: none; -webkit-touch-callout: none; }
    .moldura { padding-bottom: 8px; }
    .moldura .palco { overflow: hidden; }
    .moldura .barra { display: none; position: absolute; top: 0; left: 0; right: 0; z-index: 2; padding-left: 4.5rem; }
    .moldura.com-barra .barra { display: flex; }
    .abre-barra { position: absolute; top: 0; left: 0; z-index: 3; width: 3.5rem; height: 3rem; border: 0;
      background: rgb(8 4 6 / .55); color: #fff; font-size: 1.6rem; line-height: 1; opacity: .6; }
    #tela-cheia { display: none; }`;
  document.head.appendChild(estilo);

  const moldura = document.getElementById("moldura");
  const viewport = document.querySelector('meta[name="viewport"]');
  const original = viewport.content;

  const botao = document.createElement("button");
  botao.type = "button";
  botao.className = "abre-barra";
  botao.textContent = "☰";
  botao.setAttribute("aria-label", "Mostrar ou esconder a barra");
  botao.addEventListener("click", () => moldura.classList.toggle("com-barra"));
  moldura.appendChild(botao);

  function enquadrar() {
    let conteudo = original;
    if (!moldura.hidden) {
      // A proporção da janela não muda com o zoom, então serve de base mesmo com a página já ajustada.
      const proporcao = window.innerWidth / window.innerHeight;
      // FOLGA: sobra um pouco de altura para a borda da tela não cortar a barra de baixo do jogo.
      const largura = Math.ceil(Math.max(LARGURA_MINIMA, (ALTURA_MINIMA + FOLGA) * proporcao));
      conteudo = `width=${largura}, user-scalable=no`;
    }
    if (viewport.content !== conteudo) viewport.content = conteudo;
  }

  let espera = null;
  addEventListener("resize", () => {
    clearTimeout(espera);
    espera = setTimeout(enquadrar, 250);
  });

  // Um aviso do jogo (versão nova, por exemplo) fica na barra: mostra a barra quando houver texto.
  new MutationObserver(() => {
    if (document.getElementById("nota").textContent) moldura.classList.add("com-barra");
  }).observe(document.getElementById("nota"), { childList: true });

  new MutationObserver(() => {
    if (!moldura.hidden && document.activeElement) document.activeElement.blur(); // fecha o teclado do login
    enquadrar();
  }).observe(moldura, { attributes: true, attributeFilter: ["hidden"] });
})();
