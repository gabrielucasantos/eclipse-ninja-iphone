//! O jogo guarda em memória os arquivos que carrega e conta quantos objetos usam cada um. Só que várias
//! telas dele somem sem avisar, e a conta desses arquivos nunca volta a zero: eles ficavam presos até o
//! fim da partida. Aqui o app confere quem os usa de verdade e solta o resto.

use ruffle_core::{AssetCache, AssetQueue, AssetUser, DroppedAssets, Player};

/// As animações das lutas e dos personagens, e onde cada uma guarda o endereço do arquivo.
pub const ANIMACAO: (&str, &str) = ("com.tencent.morefun.naruto.mmefile.render::MmeAssetRender", "url");

const ARQUIVOS: AssetCache = AssetCache {
    class: "com.tencent.morefun.framework.net::MultiThreadLoader",
    entries: "_map",
    files: "_resources",
    uses: "referCount",
    users: &[
        AssetUser { class: "com.tencent.morefun.naruto.plugin.exui.base::Image", manager: "_loader", url: "_url" },
        AssetUser { class: ANIMACAO.0, manager: "loaderManager", url: ANIMACAO.1 },
    ],
};

/// O jogo anota as animações sem uso em `releaseMissionList`, mas nunca lê essa lista.
const ANIMACOES: AssetQueue = AssetQueue {
    class: "com.tencent.morefun.naruto.plugin.exui.base::SWFImage",
    url: "m_url",
    queue: "loader",
    done: "_completQueue",
    name: "name",
    remove: "removeMission",
    uses: "urlRefMap",
};

/// Por que os arquivos que ficaram não foram soltos, com as pastas de onde vêm os que outra parte do jogo segura.
pub fn motivos(arquivos: &DroppedAssets) -> String {
    let mut pastas: Vec<(&str, usize)> = Vec::new();
    for endereco in &arquivos.held_by_others {
        let caminho = endereco.split('?').next().unwrap_or_default();
        let pasta = caminho.rsplit_once('/').map_or("", |(pasta, _)| pasta);
        match pastas.iter_mut().find(|(nome, _)| *nome == pasta) {
            Some((_, quantos)) => *quantos += 1,
            None => pastas.push((pasta, 1)),
        }
    }
    pastas.sort_by_key(|(_, quantos)| std::cmp::Reverse(*quantos));
    let pastas: Vec<_> = pastas.iter().take(8).map(|(pasta, quantos)| format!("{quantos} {pasta}")).collect();
    format!(
        "{} em uso, {} sem uso, {} presos por outra parte do jogo ({})",
        arquivos.in_use,
        arquivos.unused,
        arquivos.held_by_others.len(),
        pastas.join("; ")
    )
}

/// Devolve o que havia de imagens e de animações, e quanto disso foi solto.
pub fn soltar(player: &mut Player) -> (DroppedAssets, DroppedAssets) {
    let arquivos = player.drop_forgotten_assets(&ARQUIVOS).unwrap_or_default();
    let animacoes = player.drop_forgotten_queue(&ANIMACOES).unwrap_or_default();
    (arquivos, animacoes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruffle_core::{PlayerBuilder, tag_utils::SwfMovieData};
    use std::time::Duration;
    use swf::{DoAbc2, DoAbc2Flag, FileAttributes, Header, SymbolClassLink, Tag};

    /// Feito de `Esquecidos.as` com o `asc.jar` do Ruffle:
    /// `java -classpath asc.jar macromedia.asc.embedding.ScriptCompiler -optimize
    /// -import playerglobal_import.abc -out esquecidos Esquecidos.as`
    const CODIGO: &[u8] = include_bytes!("../tests/esquecidos/esquecidos.abc");

    fn filme() -> SwfMovieData {
        let codigo = DoAbc2 { flags: DoAbc2Flag::empty(), name: "".into(), data: CODIGO };
        let partes = [
            Tag::FileAttributes(FileAttributes::IS_ACTION_SCRIPT_3),
            Tag::DoAbc2(codigo),
            Tag::SymbolClass(vec![SymbolClassLink { id: 0, class_name: "Principal".into() }]),
            Tag::ShowFrame,
        ];
        let mut swf = Vec::new();
        swf::write_swf(&Header::default_with_swf_version(20), &partes, &mut swf).unwrap();
        SwfMovieData::from_data(&swf, "file:///esquecidos.swf".into(), None, None).unwrap()
    }

    /// Roda o jogo até uma limpeza de memória inteira terminar.
    fn limpar(player: &mut Player) {
        let antes = player.full_collections();
        assert!(player.collect_at_good_moment(), "a limpeza não começou");
        for _ in 0..2000 {
            player.run_frame();
            std::thread::sleep(Duration::from_millis(1));
            if player.full_collections() > antes {
                return;
            }
        }
        panic!("a limpeza não terminou");
    }

    #[test]
    fn conta_as_pastas_dos_presos() {
        let enderecos = ["a/x/1.swf?v=2/3", "a/x/2.swf", "b/3.png"].map(String::from).to_vec();
        let arquivos = DroppedAssets { cached: 9, in_use: 4, unused: 2, held_by_others: enderecos, ..Default::default() };
        assert_eq!(motivos(&arquivos), "4 em uso, 2 sem uso, 3 presos por outra parte do jogo (2 a/x; 1 b)");
    }

    #[test]
    fn solta_so_o_que_ninguem_usa() {
        let player = PlayerBuilder::new().with_movie(filme()).with_autoplay(true).build();
        let mut player = player.lock().unwrap();
        for _ in 0..3 {
            player.run_frame();
        }
        let ler = |player: &mut Player, o_que: &str| player.read_texts("Principal", o_que).unwrap().remove(0);
        assert_eq!(
            ler(&mut player, "arquivos(0)"),
            "de_dois2,de_outro2,derivada1,devolvida0,efeito1,efeito_esquecido1,esquecida1,janela_fechada1,na_tela1"
        );
        assert_eq!(ler(&mut player, "animacoes(0)"), "a_mostrar,mostrada,pulada,trocada");

        // Só conta o que está na tela: `efeito_esquecido` e `esquecida` já saíram dela.
        let imagem = ("com.tencent.morefun.naruto.plugin.exui.base::Image", "_url");
        assert_eq!(player.addresses_on_stage(&[ANIMACAO]), ["efeito"]);
        let na_tela = player.addresses_on_stage(&[imagem]);
        assert!(na_tela.contains(&"na_tela".to_string()) && !na_tela.contains(&"esquecida".to_string()), "{na_tela:?}");

        // Até a limpeza, o que foi esquecido ainda está na memória.
        player.request_full_collection();
        limpar(&mut player);
        let (arquivos, animacoes) = soltar(&mut player);
        assert_eq!((arquivos.cached, arquivos.dropped), (9, 2));
        assert_eq!((arquivos.in_use, arquivos.unused, arquivos.held_by_others.len()), (5, 1, 1), "{arquivos:?}");
        assert_eq!((animacoes.cached, animacoes.dropped), (4, 2));
        assert_eq!(
            ler(&mut player, "arquivos(0)"),
            "de_dois2,de_outro2,derivada1,devolvida0,efeito1,janela_fechada1,na_tela1"
        );
        assert_eq!(ler(&mut player, "animacoes(0)"), "a_mostrar,mostrada");
        assert_eq!(soltar(&mut player).0.dropped, 0);

        // O jogo carrega de novo o que foi solto, e a conta volta a funcionar.
        let pedida = ler(&mut player, "pedir(0)");
        let (antes, depois) = pedida.split_once('|').unwrap();
        assert!(antes.contains("esquecida1") && depois.contains("esquecida0"), "{pedida}");
    }
}
