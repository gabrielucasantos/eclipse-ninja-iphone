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
- `nativo/src/registro.rs`: anota sozinho cada luta do PvP e do Teste do Ápice (os dois times, a patente e o resultado) e
  diz quanto cada ninja ajuda. Guarda 40 lutas por patente e 40 de cada modo do PvP, por 90 dias, em `lutas-<conta>.json`. A melhor comp
  usa isso para sugerir um time só: mantém o que vence e troca o que perde. O PvP tem dois modos: na Ranked e nas arenas todos
  têm os mesmos atributos, e na Batalha de Ranking vale a força de cada um. No relatório, as linhas começam com "Lutas:".
- `nativo/src/aplicar.rs`: põe a comp na formação do jogo, a normal ou a do Teste do Ápice, com o comando de quando se
  arrasta um ninja. Um de cada vez, conferindo; se o jogo recusar, devolve a formação de antes. Só o
  `RequestFormationCommand` diz como a formação está: o que traz os ninjas junto esconde os erros. No relatório, as
  linhas começam com "Aplicar:".
- `nativo/src/aplicar/talentos.rs`: se o jogador quiser, troca depois os talentos e, no Teste do Ápice, a invocação, com a
  mensagem da tela de talentos. Vai tudo junto, e o que vale é a releitura no fim. O Ápice tem a página 19, só dele; os
  pedidos dela usam o 24.
- As outras etapas de "Tudo", só na formação normal, em `nativo/src/aplicar/`: `tatica.rs`, `ajuda.rs`, `equipamentos.rs`,
  `links.rs` (Assist Links, primeiro do elemento em que o ninja é mais fraco; `links.txt` tem a série, os ninjas e o
  elemento de cada carta) e `tesouros.rs`. Os mais fortes vão para quem
  age primeiro. Cada uma lê, faz só o que falta e lê de novo; um problema em uma não para as outras. Param tudo: uma luta, a
  segunda senha e a carteira baixar. `mensagem.rs` envia as mensagens que não têm comando pronto: sem um ouvinte, a tela de
  espera do jogo não fecha mais. Não acrescente mensagens sem conferir no código do jogo: as vizinhas das usadas gastam itens,
  destroem tesouros ou limpam os links dos outros ninjas.
- `AppNativo/aviso.wav`: o som dos avisos, um trecho da música de vitória do jogo (`btl_rslt.mp3`), mais baixo.
- O modo da raposa é a aba 7 de `comp.rs`: a comp conta as barreiras do Evento Kurama.
- `AppNativo/`: telas, toque, teclado, som e medição.

O motor é o Ruffle `nightly-2026-12-17` com `motor/memoria.patch`, em `nativo/ruffle`, e o wgpu-core com
`motor/wgpu-core.patch`, em `nativo/wgpu-core` (os dois fora do git; `motor/preparar.sh` aplica as correções).

Prova no computador (EN_USUARIO, EN_SENHA e EN_SERVIDOR no ambiente entram na conta): `cargo run --release --bin prova -- <arquivos> <imagens> <segundos>`.
