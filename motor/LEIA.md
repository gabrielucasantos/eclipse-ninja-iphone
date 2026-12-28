# Motor (Ruffle corrigido)

Ruffle `nightly-2026-12-17` (o mesmo do site) com `memoria.patch`:

- `Loader.unloadAndStop` para os eventos do conteúdo e pede uma coleta; as classes e imagens do SWF continuam
  valendo enquanto o jogo guardar o ApplicationDomain (apagá-las na hora quebrava a troca de cena na guilda);
- `System.gc` funciona (antes era vazio);
- coleta completa quando a memória em uso cresce 48 MB (ou um oitavo, se for mais) ou as texturas crescem 192 MB;
  fica mais rara quanto mais memória há em uso. Ela é feita em fatias de poucos milissegundos por quadro
  (`FullCollection` em `player.rs`), e o jogo continua entre uma e outra: antes parava tudo por até 0,8 s;
- `Player::drop_forgotten_assets` solta os arquivos que o jogo carregou e esqueceu no cache dele: quem os usava sumiu
  sem avisar, e a contagem de uso nunca voltava a zero (`player/forgotten_assets.rs`; os nomes das classes do jogo
  ficam em `nativo/src/esquecidos.rs`);
- essa coleta também libera os SWF, as imagens e os sons que nada no jogo alcança mais, mesmo sem
  `unloadAndStop` (antes a biblioteca do Ruffle os prendia para sempre);
- o carregamento de uma imagem é encerrado ao terminar (antes o Ruffle guardava cada imagem carregada por AS3
  para sempre);
- `Player::survey_windows` mede as janelas visíveis, para o app da 2.0 afastar a tela quando uma não cabe, e diz se
  alguma é de tela cheia (essas são cortadas de propósito) ou ainda está abrindo (o palco não pode mudar nessa hora,
  ou o jogo a centraliza pela medida errada: era o Ninja Exam fora do lugar depois da luta);
- `Player::move_first_child` desce o fundo do "Infinite Illusion", que tem o título desenhado nele;
- `Array.sortOn` põe no fim o que não é objeto, como no Flash: antes dava erro, e a janela de juntar runas, que
  completa a lista com `""`, não abria direito;
- `Player::is_on_stage` diz se uma tela do jogo está aberta: na luta o app aproxima a imagem, para tirar as faixas dos lados;
- os vídeos FLV em H.264 informam o instante de cada quadro ao decodificador, que é o do iPhone
  (`nativo/src/video.rs`), e funcionam mesmo sem os metadados no começo do arquivo;
- `set_smooth_all_bitmaps` suaviza todas as imagens quando a tela é desenhada ampliada (imagem nítida);
- `set_submissions_paused` segura o trabalho da placa de vídeo em segundo plano, onde o iOS o recusa;
- `Player::defer_full_collections` segura essa coleta completa enquanto há memória de sobra, e
  `collect_at_good_moment` a faz nas trocas de tela, quando a parada não se nota;
- `stats.rs` soma o tempo gasto em cada parte da lógica, para o registro do app;
- as animações fora da tela que não têm nada a fazer ficam de lado até o jogo mexer nelas
  (`orphan_manager.rs`): o jogo guarda milhares, e o Ruffle percorria todas a cada quadro e a cada `goto`;
- o jogo volta a soltar o que não usa mais, como no Flash: antes, usar um método de um objeto como ouvinte
  (`this.onClick`) prendia o objeto para sempre (`BoundMethods` em `avm2/method.rs`), e as chaves fracas do
  `Dictionary` e o `useWeakReference` do `addEventListener` eram ignorados;
- depois de uma coleta que liberou pouco, a próxima demora mais, a não ser que a memória esteja no fim
  (`full_gc_backoff`);
- `stall_sampler.rs` olha a pilha de chamadas do jogo quando um quadro demora, para o registro dizer que função travou
  (`nativo/src/travadas.rs`). Nos quadros normais, custa só a leitura de uma marca a cada chamada;
- `Player::addresses_on_stage` diz que arquivos as animações na tela usam, para descobrir o golpe da hora;
- `Player::orphan_classes` diz de que tipo elas são, para o registro do app;
- `Player::loader_holders` acha o caminho mais curto do que nunca sai da memória até cada `Loader` fora da tela, para o
  registro dizer quem o prende (`player/loader_holders.rs`). Só observa, e para o jogo enquanto procura;
- `Player::memory_survey` soma o tamanho do que o jogo alcança, por tipo e por classe (`player/memory_survey.rs`), e
  `heap::pixel_bytes` conta os pixels dos `BitmapData`, até os que esperam limpeza. Também só observam;
- cada classe guarda só os nomes que muda do que herda, e divide os outros com a classe de cima
  (`avm2/trait_table.rs`): antes copiava tudo, e o jogo tem dezenas de milhares de classes;
- `font::set_smooth_text` suaviza as letras de até 72 pontos mesmo com a qualidade baixa (`font/smooth.rs`): cada uma é
  desenhada uma vez no tamanho exato e reaproveitada. Máscaras e textos inclinados continuam como formas;
- as imagens temporárias do desenho são soltas quando sobram (`TexturePool::trim`): cada efeito de luz ou transparência
  usa uma do tamanho da tela, e o Ruffle guardava todas as de um quadro cheio até a tela mudar de tamanho;
- os efeitos de um mesmo quadro são desenhados em lotes de 6 (`draw_in_chunks` em `surface.rs`), e cada lote devolve
  as imagens temporárias antes do seguinte: antes cada efeito segurava uma do tamanho da tela até o fim do quadro;
- o desenho espera a placa de vídeo quando ela ainda segura mais de 128 MB de imagens de quadros anteriores
  (`ActiveFrame::submitted`): elas só são devolvidas quando a placa termina, e nas lutas se acumulavam até o iOS
  fechar o app (`nativo/tests/em_voo.rs`);
- `Player::release_idle_textures` solta da placa de vídeo as imagens que não aparecem há um tempo, e a textura é refeita
  se o jogo voltar a usá-la (`idle_textures.rs`): as dos `BitmapData`, que também ficam na memória comum, e as que vêm
  dentro dos SWF, que ficam lá compactadas. Estas são quase todas: na build 22 chegaram a 2,1 GB em 30 minutos. Os
  desenhos preenchidos com uma imagem prendem a textura dela, então os parados saem antes (`ShapeSlot`);
- `Player::remove_forgotten_listeners` tira de uma lista global do jogo os objetos que ele esqueceu lá: cada luta
  deixava um `MotionPlayer` preso no `KeyboardManager`;
- `Player::read_list` lê números de uma lista do jogo sem mudar nada: é como o app conhece os ninjas do jogador para
  sugerir times (`nativo/src/comp.rs`); `read_texts` lê os nomes das táticas, e `read_list_on_stage` a ajuda ninja,
  que só existe dentro da tela que a mostra;
- `scale9Grid` funciona (antes era ignorado): os cantos dos balões e das janelas esticadas mantêm o tamanho
  (`display_object/nine_slice.rs`). Só imagens com contorno curvo esticam por inteiro, como antes;
- `Player::is_over_focused_input` diz se o toque foi no campo de texto com o cursor: só assim o app abre o teclado;
- `Player::has_picture_in_layer` acha a foto que o jogo põe no lugar da luta enquanto carrega a seguinte: o app mantém
  a imagem aproximada até lá;
- atualizar uma imagem só envia o trabalho pendente à placa quando há desenho pendente, e cada envio conta 8 MB no
  limite acima: no Metal, cada command buffer segura uns 2 MB do sistema até terminar, fora da conta das imagens;
- `take_pooled_texture_peak` mede essas imagens, e `heap::cache_bytes` as dos objetos com filtro, para o registro do app;
- `ruffle_live_bytes` e `ruffle_texture_bytes` informam o uso real ao app;
- `submissions` conta os envios, para o registro do app;
- compilado com LTO.

O wgpu-core 30.0.2 leva `wgpu-core.patch` (https://github.com/gfx-rs/wgpu/pull/10506): sem ele, cada passo de desenho
vira dois command buffers no Metal, e uma troca de cena somava mais de 2 GB em um segundo. Ao trocar a versão do wgpu,
ver se a correção já entrou nela. `preparar.sh` aplica os dois arquivos.

A parte do `unloadAndStop` é baseada em https://github.com/ruffle-rs/ruffle/pull/24918 (rluitel403).
Ruffle: licença MIT ou Apache-2.0.
