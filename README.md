# Eclipse Ninja para iPhone

App pessoal que abre o Eclipse Ninja no iPhone. Na versão 2.0 o Ruffle roda dentro do próprio app, sem navegador, e os arquivos do jogo ficam guardados nele.

- `AppNativo/`: o app da 2.0 (telas, toque, teclado, som).
- `nativo/`: a parte em Rust, que liga o Ruffle ao app. Veja [nativo/LEIA.md](nativo/LEIA.md).
- `motor/`: as correções aplicadas ao Ruffle. Veja [motor/LEIA.md](motor/LEIA.md).

Cada envio ao GitHub gera o IPA na aba Actions, sem assinatura: ele precisa ser assinado ao instalar.
