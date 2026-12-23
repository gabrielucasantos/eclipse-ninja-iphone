# Motor (Ruffle corrigido)

Ruffle `nightly-2026-12-17` (o mesmo do site) com `memoria.patch`:

- `Loader.unloadAndStop` libera a biblioteca do SWF, se nenhum outro SWF usar o mesmo ApplicationDomain;
- `System.gc` funciona (antes era vazio);
- coleta completa quando a memória do WebAssembly cresce 48 MB.

A parte do `unloadAndStop` é baseada em https://github.com/ruffle-rs/ruffle/pull/24918 (rluitel403).
Ruffle: licença MIT ou Apache-2.0.
