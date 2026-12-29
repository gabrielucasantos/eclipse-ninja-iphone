# Versão 2.0

O Ruffle roda dentro do app, sem navegador.

- `nativo/src/arquivos.rs`: publicação do site e arquivos guardados no app (Application Support).
  "Reparar cliente" confere o sha256 do que está no aparelho e baixa de novo só o que estiver danificado; o jogo
  só confere ao baixar, porque conferir a cada leitura o deixaria mais lento.
- `nativo/src/conta.rs`: login e túnel, como o launcher do computador. A senha fica só na memória.
- `nativo/src/jogo.rs`: o jogo no Ruffle. `nativo/src/lib.rs`: funções que o Swift chama.
- `nativo/src/nitidez.rs`: com quantos pontos desenhar, conforme a memória livre e a fluidez.
- `nativo/src/carregadores.rs`: anota no registro quem prende os `Loader` esquecidos, no máximo a cada 10 minutos.
- `nativo/src/ocupacao.rs`: na mesma hora, anota do que é feita a memória do motor, em tamanhos aproximados.
- `nativo/src/travadas.rs`: a cada travada de mais de meio segundo, anota as partes, a função, as animações na tela e a
  memória. Aparece nos erros do relatório, em linhas que começam com "Travada".
- `AppNativo/`: telas, toque, teclado, som e medição.

O motor é o Ruffle `nightly-2026-12-17` com `motor/memoria.patch`, em `nativo/ruffle`, e o wgpu-core com
`motor/wgpu-core.patch`, em `nativo/wgpu-core` (os dois fora do git; `motor/preparar.sh` aplica as correções).

Prova no computador (EN_USUARIO, EN_SENHA e EN_SERVIDOR no ambiente entram na conta): `cargo run --release --bin prova -- <arquivos> <imagens> <segundos>`.
