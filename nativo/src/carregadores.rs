//! Para achar o que ainda prende memória: diz, no registro, quem segura os `Loader` que o jogo deixou fora da
//! tela e de onde são os arquivos deles. Só observa, não solta nada.

use ruffle_core::{LoaderHolders, Player};
use std::time::Duration;

/// A busca para o jogo enquanto dura: só vale a pena em uma tela de carregamento, e com estes limites.
const OBJETOS: usize = 2_000_000;
const TEMPO: Duration = Duration::from_millis(700);
/// Quantos jeitos de prender anotar, e quantas pastas de cada um.
const JEITOS: usize = 12;
const PASTAS: usize = 4;

pub fn procurar(player: &mut Player) -> LoaderHolders {
    player.loader_holders(OBJETOS, TEMPO)
}

/// Uma linha com o total e uma para cada jeito de prender, do mais comum ao menos.
pub fn linhas(achado: &LoaderHolders, levou: Duration) -> Vec<String> {
    let mut linhas = vec![format!(
        "Carregadores: {} fora da tela, {} sem dono conhecido; {} objetos vistos em {} ms{}",
        achado.loaders,
        achado.unexplained,
        achado.visited,
        levou.as_millis(),
        if achado.complete { "" } else { ", busca incompleta" }
    )];
    linhas.extend(achado.groups.iter().take(JEITOS).map(|jeito| {
        let pastas: Vec<_> =
            jeito.files.iter().take(PASTAS).map(|(pasta, quantos)| format!("{quantos} {pasta}")).collect();
        format!("Carregadores: {} ({} KB) por {} ({})", jeito.count, jeito.bytes >> 10, jeito.path, pastas.join("; "))
    }));
    let resto: usize = achado.groups.iter().skip(JEITOS).map(|jeito| jeito.count).sum();
    if resto > 0 {
        linhas.push(format!("Carregadores: {resto} de outros jeitos"));
    }
    linhas
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruffle_core::HeldLoaders;

    #[test]
    fn acha_quem_segura_cada_carregador() {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/carregadores/carregadores.abc"));
        let mut player = player.lock().unwrap();
        let achado = player.loader_holders(usize::MAX, Duration::MAX);
        let jeitos: Vec<_> = achado.groups.iter().map(|jeito| (jeito.count, jeito.path.as_str())).collect();
        assert_eq!(
            jeitos,
            [
                (2, "static > Guardados._arquivos[assets/som/] > Arquivo._loader"),
                (1, "static > Guardados._fila[]"),
                (1, "static > Principal.avisos on pronto abriu() > Janela.conteudo"),
                (1, "timer closure > locals.loader"),
            ]
        );
        // O que ninguém segura some quando a limpeza passa, que pode já ter passado.
        assert!(achado.complete && achado.unexplained <= 1, "{achado:?}");
        assert_eq!(achado.loaders - achado.unexplained, 5);
        // Não mexe em nada, e a segunda vez vê o mesmo.
        assert_eq!(player.loader_holders(usize::MAX, Duration::MAX).groups, achado.groups);
        // Com pouco tempo ou poucos objetos, para antes e avisa.
        for (objetos, tempo) in [(3, Duration::MAX), (usize::MAX, Duration::ZERO)] {
            let achado = player.loader_holders(objetos, tempo);
            assert!(!achado.complete && achado.visited <= 3, "{achado:?}");
        }
    }

    #[test]
    fn escreve_uma_linha_por_jeito() {
        let jeito = |count| HeldLoaders { path: format!("static > A.b{count}"), count, bytes: 3 << 10, files: vec![("som/".into(), count), ("empty".into(), 1)] };
        let mut achado = LoaderHolders { loaders: 9, unexplained: 1, visited: 50, complete: true, groups: vec![jeito(5)] };
        let levou = Duration::from_millis(12);
        assert_eq!(
            linhas(&achado, levou),
            [
                "Carregadores: 9 fora da tela, 1 sem dono conhecido; 50 objetos vistos em 12 ms",
                "Carregadores: 5 (3 KB) por static > A.b5 (5 som/; 1 empty)",
            ]
        );
        achado.complete = false;
        achado.groups = (1..=JEITOS + 2).rev().map(jeito).collect();
        let linhas = linhas(&achado, levou);
        assert!(linhas[0].ends_with("12 ms, busca incompleta"));
        assert_eq!((linhas.len(), linhas.last().unwrap().as_str()), (JEITOS + 2, "Carregadores: 3 de outros jeitos"));
    }
}
