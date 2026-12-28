//! Quando o jogo para por mais de meio segundo, anota no registro o que ele fazia: quanto foi de cada parte, que
//! função demorou, que animações estavam na tela (é por elas que se descobre o golpe) e a memória da hora.
//! Só observa, não muda nada.

use crate::esquecidos::ANIMACAO;
use ruffle_core::stall_sampler::Stall;
use ruffle_core::{Player, heap, stats};
use std::time::Duration;

/// A mesma medida da tabela de travadas do relatório.
const TRAVADA: Duration = Duration::from_millis(500);
/// Para o registro não encher só com isto.
const MAXIMO: u32 = 100;
/// Quantas animações e quantas chamadas do caminho anotar.
const ANIMACOES: usize = 20;
const CHAMADAS: usize = 14;

/// O que o motor somou até agora, em milissegundos, e a memória, em bytes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Contas {
    timers: u64,
    eventos: u64,
    trocas: u64,
    fora_da_tela: u64,
    rede: u64,
    carga: u64,
    coleta: u64,
    guardadas: usize,
    imagens: usize,
}

impl Contas {
    pub fn agora() -> Self {
        Self {
            timers: stats::TIMERS.millis(),
            eventos: stats::ENTER_FRAME.millis(),
            trocas: stats::GOTOS.millis(),
            fora_da_tela: stats::ORPHANS.millis(),
            rede: stats::SOCKETS.millis(),
            carga: stats::PRELOAD.millis(),
            coleta: stats::INCREMENTAL_GC.millis() + heap::collection_millis() as u64,
            guardadas: heap::cache_bytes(),
            imagens: heap::texture_bytes(),
        }
    }
}

/// Quanto demorou cada passo de um quadro do app.
#[derive(Clone, Copy, Debug, Default)]
pub struct Passos {
    /// Arquivos que chegaram, e o que o jogo faz com eles.
    pub tarefas: Duration,
    /// O que é do próprio app: nitidez, imagens paradas, janelas.
    pub app: Duration,
    pub jogo: Duration,
    pub desenho: Duration,
}

impl Passos {
    fn total(&self) -> Duration {
        self.tarefas + self.app + self.jogo + self.desenho
    }
}

#[derive(Default)]
pub struct Travadas {
    anotadas: u32,
}

impl Travadas {
    pub fn conferir(&mut self, player: &mut Player, passos: Passos, antes: Contas, visto: Option<Stall>, livre: usize) {
        if passos.total() < TRAVADA || self.anotadas >= MAXIMO {
            return;
        }
        self.anotadas += 1;
        let depois = Contas::agora();
        let animacoes = player.addresses_on_stage(&[ANIMACAO]);
        for linha in linhas(passos, antes, depois, visto.as_ref(), &animacoes, livre) {
            tracing::warn!("{linha}");
        }
    }
}

fn linhas(passos: Passos, antes: Contas, depois: Contas, visto: Option<&Stall>, animacoes: &[String], livre: usize) -> Vec<String> {
    let ms = |tempo: Duration| tempo.as_millis();
    let mut linhas = vec![
        format!(
            "Travada de {} ms: jogo {}, arquivos que chegaram {}, app {}, desenho {}",
            ms(passos.total()), ms(passos.jogo), ms(passos.tarefas), ms(passos.app), ms(passos.desenho)
        ),
        // Uma parte pode acontecer dentro de outra.
        format!(
            "Travada, partes que podem se sobrepor: timers {}, eventos {}, trocas {}, fora da tela {}, rede {}, carga {}, limpeza {}",
            depois.timers - antes.timers,
            depois.eventos - antes.eventos,
            depois.trocas - antes.trocas,
            depois.fora_da_tela - antes.fora_da_tela,
            depois.rede - antes.rede,
            depois.carga - antes.carga,
            depois.coleta - antes.coleta,
        ),
        format!(
            "Travada, memória: guardadas de {} para {} MB, imagens de {} para {} MB, {} MB livres",
            antes.guardadas >> 20, depois.guardadas >> 20, antes.imagens >> 20, depois.imagens >> 20, livre >> 20
        ),
    ];
    if let Some(visto) = visto {
        let lista = |nomes: &[(String, u64)], entre: &str| {
            nomes.iter().map(|(nome, tempo)| format!("{} {tempo}", curto(nome))).collect::<Vec<_>>().join(entre)
        };
        linhas.push(format!(
            "Travada, funções: {} ({} fora do código do jogo; {} amostras)",
            lista(&visto.innermost, "; "), visto.outside, visto.samples
        ));
        // As de dentro dizem mais que as de fora.
        let caminho = &visto.path[visto.path.len().saturating_sub(CHAMADAS)..];
        linhas.push(format!("Travada, caminho: {}", lista(caminho, " > ")));
    }
    let nomes: Vec<_> = animacoes.iter().take(ANIMACOES).map(|a| a.split('?').next().unwrap_or_default()).collect();
    linhas.push(format!("Travada, animações na tela ({}): {}", animacoes.len(), nomes.join("; ")));
    linhas
}

/// O começo é igual em quase todas as classes do jogo.
fn curto(nome: &str) -> &str {
    nome.strip_prefix("com.tencent.morefun.").unwrap_or(nome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruffle_core::stall_sampler;
    use std::time::Instant;

    #[test]
    fn diz_o_que_o_jogo_fazia() {
        let ms = Duration::from_millis;
        let passos = Passos { tarefas: ms(10), app: ms(20), jogo: ms(600), desenho: ms(5) };
        let antes = Contas { timers: 100, guardadas: 50 << 20, ..Contas::default() };
        let depois = Contas { timers: 690, guardadas: 900 << 20, ..Contas::default() };
        let visto = Stall {
            total: 630,
            samples: 24,
            outside: 30,
            innermost: vec![("com.tencent.morefun.naruto.A/b()".into(), 500)],
            path: (0..20).map(|i| (format!("f{i}()"), 600)).collect(),
        };
        let texto = linhas(passos, antes, depois, Some(&visto), &["assets/battle/effect/1.swf?v=2".into()], 1000 << 20).join("\n");
        assert!(texto.starts_with("Travada de 635 ms: jogo 600, arquivos que chegaram 10, app 20, desenho 5\n"), "{texto}");
        assert!(texto.contains("timers 590, eventos 0"), "{texto}");
        assert!(texto.contains("guardadas de 50 para 900 MB") && texto.contains("1000 MB livres"), "{texto}");
        assert!(texto.contains("funções: naruto.A/b() 500 (30 fora do código do jogo; 24 amostras)"), "{texto}");
        assert!(texto.contains("caminho: f6() 600 > f7() 600") && texto.contains("f19() 600"), "{texto}");
        assert!(texto.ends_with("animações na tela (1): assets/battle/effect/1.swf"), "{texto}");
    }

    #[test]
    fn acha_a_funcao_que_demora() {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/esquecidos/esquecidos.abc"));
        let mut player = player.lock().unwrap();
        stall_sampler::begin();
        let comeco = Instant::now();
        while comeco.elapsed() < Duration::from_millis(600) {
            player.read_texts("Principal", "arquivos(0)").unwrap();
        }
        let visto = stall_sampler::end().expect("não viu a travada");
        assert!(visto.samples >= 5 && visto.total >= 600, "{visto:?}");
        assert!(visto.innermost.iter().any(|(nome, _)| nome.contains("Principal/arquivos")
            || nome.contains("MultiThreadLoader")), "{visto:?}");
    }
}
