# Motor (Ruffle corrigido)

Ruffle `nightly-2026-12-17` (o mesmo do site) com `memoria.patch`:

- `Loader.unloadAndStop` libera a biblioteca do SWF, se nenhum outro SWF usar o mesmo ApplicationDomain;
- `System.gc` funciona (antes era vazio);
- coleta completa quando a memória em uso cresce 48 MB ou as texturas crescem 96 MB;
- essa coleta também libera os SWF, as imagens e os sons que nada no jogo alcança mais, mesmo sem
  `unloadAndStop` (antes a biblioteca do Ruffle os prendia para sempre);
- o carregamento de uma imagem é encerrado ao terminar (antes o Ruffle guardava cada imagem carregada por AS3
  para sempre);
- `ruffle_live_bytes` e `ruffle_texture_bytes` informam o uso real ao app;
- compilado com LTO.

A parte do `unloadAndStop` é baseada em https://github.com/ruffle-rs/ruffle/pull/24918 (rluitel403).
Ruffle: licença MIT ou Apache-2.0.
