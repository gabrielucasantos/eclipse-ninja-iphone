# Versão 2.0 (protótipo)

O Ruffle roda dentro do app, sem navegador.

- `nativo/src/arquivos.rs`: publicação do site e arquivos guardados no app (Application Support).
- `nativo/src/conta.rs`: login e túnel. Senha e cookie ficam só na memória.
- `nativo/src/jogo.rs`: o jogo no Ruffle. `nativo/src/lib.rs`: funções que o Swift chama.
- `AppNativo/`: telas, toque, teclado, som e medição.

O motor é o Ruffle `nightly-2026-12-17` com `motor/memoria.patch`, em `nativo/ruffle` (fora do git).

Prova no computador, sem conta: `cargo run --release --bin prova -- <arquivos> <imagens> <segundos>`.
