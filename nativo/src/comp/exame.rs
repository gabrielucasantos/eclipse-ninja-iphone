//! O Teste Shinobi (o Ninja Exam do jogo): o time dele que melhor se sai contra os inimigos do andar em que ele está.
//! O jogo só diz quem são os inimigos e o poder recomendado: a força e as casas deles ficam no servidor. Por isso a
//! força sai do poder recomendado, e a luta é contra eles começando por cada um.

use super::duelo::{Adversario, Adversarios};
use super::*;

/// O andar em que o jogador está, como o jogo mandou.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Andar {
    pub numero: u32,
    /// Vazio se ele já passou do último.
    pub inimigos: Vec<u32>,
    pub recomendado: f64,
    pub meu_poder: f64,
}

const SEM_ESCALA: Escala = Escala { ataque: 1.0, ninjutsu: 1.0, vida: 1.0, defesa: 1.0, resistencia: 1.0 };

/// Os inimigos do andar na escala do time `meu`, sem mudar a diferença entre eles.
fn inimigos<'a>(fichas: &'a Fichas, andar: &Andar, nivel: u32, meu: &[&Unidade]) -> Vec<Unidade<'a>> {
    let nova = |id: &u32| Unidade::nova(fichas, &Ninja { id: *id, nivel, ..Ninja::default() }, SEM_ESCALA);
    let mut deles: Vec<_> = andar.inimigos.iter().filter_map(nova).collect();
    let razao = |de: fn(&Unidade) -> f64| {
        let meus = meu.iter().map(|unidade| de(unidade)).sum::<f64>() / meu.len() as f64;
        let razao = meus * deles.len() as f64 / deles.iter().map(de).sum::<f64>();
        if razao.is_finite() { razao } else { 1.0 }
    };
    let (golpe, vida, defesa) = (razao(|u| u.ataque + u.ninjutsu), razao(|u| u.vida), razao(|u| u.defesa + u.resistencia));
    for unidade in &mut deles {
        unidade.ataque *= golpe;
        unidade.ninjutsu *= golpe;
        unidade.vida *= vida;
        unidade.defesa *= defesa;
        unidade.resistencia *= defesa;
    }
    deles
}

/// Os mesmos inimigos começando por cada um: a ordem de verdade o jogo não diz. Há andares com menos de quatro, e a
/// luta é sempre de quatro: os que faltam entram já caídos.
fn rivais(mut deles: Vec<Unidade>) -> Option<Adversarios> {
    let caido = Unidade { id: 0, nome: "", vida: 0.0, ataque: 0.0, ninjutsu: 0.0, defesa: 0.0, resistencia: 0.0, habilidades: Vec::new(), ..deles.first()?.clone() };
    deles.resize(TAMANHO_DO_TIME, caido);
    let times = (0..TAMANHO_DO_TIME).map(|_| {
        deles.rotate_left(1);
        Adversario::pronto(deles.clone(), deles.iter().map(|unidade| unidade.habilidades.clone()).collect())
    });
    Adversarios::dos_times(times.collect())
}

/// O time que mais vence, saindo dos melhores pela força.
fn procurar(busca: &Busca, times: &[Time], rivais: &Adversarios, desistiu: &(dyn Fn() -> bool + Sync)) -> Option<Time> {
    let valor = |time: &Time| rivais.vence(&busca.lado(time));
    let mut saidas = em_partes(times, |time| (valor(time), time.clone()));
    saidas.sort_by(|a, b| b.0.total_cmp(&a.0));
    saidas.truncate(AJUSTADOS);
    let achados = em_partes(&saidas, |(maior, time)| {
        let (mut maior, mut time) = (*maior, time.clone());
        while !desistiu() {
            let vizinhos = busca.vizinhos(&time).into_iter().map(|novo| (valor(&novo), novo));
            match vizinhos.max_by(|a, b| a.0.total_cmp(&b.0)) {
                Some((novo, melhor)) if novo > maior + 1e-9 => (maior, time) = (novo, melhor),
                _ => break,
            }
        }
        (maior, time)
    });
    achados.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, time)| time)
}

/// Quanto os inimigos batem a mais e apanham a menos: o que falta de poder ao jogador. Num andar fácil luta em força
/// igual, para ainda haver diferença entre os times; muito acima, todos perdem e só vence na conta quem enrola.
fn vantagem(andar: &Andar) -> f64 {
    const NO_MAXIMO: f64 = 3.0;
    if andar.meu_poder > 0.0 { (andar.recomendado / andar.meu_poder).clamp(1.0, NO_MAXIMO) } else { 1.0 }
}

/// 1650068 vira "1.650.068".
fn com_pontos(numero: f64) -> String {
    let algarismos = format!("{numero:.0}");
    let grupos: Vec<_> = algarismos.as_bytes().rchunks(3).rev().map(String::from_utf8_lossy).collect();
    grupos.join(".")
}

fn sobre_o_poder(andar: &Andar) -> String {
    if andar.recomendado <= 0.0 || andar.meu_poder <= 0.0 {
        return String::new();
    }
    let parte = 100.0 * andar.meu_poder / andar.recomendado;
    let quanto = if parte >= 100.0 { "passa do recomendado".to_owned() } else { format!("{:.0}% do recomendado: pode faltar força mesmo com o time certo", parte.floor()) };
    format!(" Poder recomendado {}, o seu agora {} ({quanto}).", com_pontos(andar.recomendado), com_pontos(andar.meu_poder))
}

pub fn montar(fichas: &Fichas, conta: Conta, desistiu: &(dyn Fn() -> bool + Sync)) -> Result<Montagem, String> {
    let tente = if conta.em_luta { DEPOIS_DA_LUTA } else { "Feche esta tela, abra o Teste Shinobi no jogo e tente de novo." };
    let andar = conta.exame.clone().filter(|andar| conta.patente == 0 || andar.numero as usize == conta.patente);
    let andar = andar.ok_or_else(|| format!("O jogo não mandou o andar do Teste Shinobi. {tente}"))?;
    if andar.inimigos.is_empty() {
        return Err(match conta.patente {
            0 => "Você já passou de todos os andares do Teste Shinobi.".into(),
            dito => format!("O Teste Shinobi não tem o andar {dito}."),
        });
    }
    let nivel = conta.ninjas.iter().find(|ninja| principal(ninja.id).is_some()).map_or(1, |ninja| ninja.nivel);
    let (mut busca, aviso) = preparar(fichas, conta, &[], Aba::Exame, desistiu)?;
    // Daqui em diante é uma luta de dois lados, como a do PvP.
    busca.aba = Aba::Pvp;
    let times: Vec<Time> = busca.procurar(FINALISTAS, PARTIDAS, desistiu).into_iter().map(|(time, _)| time).collect();
    let primeiro = times.first().ok_or(NENHUM_TIME)?.clone();
    let deles = inimigos(fichas, &andar, nivel, &busca.lado(&primeiro).unidades);
    let nomes: Vec<_> = deles.iter().map(|unidade| unidade.nome).collect();
    let nomes = if nomes.is_empty() { "inimigos que as fichas não trazem".to_owned() } else { nomes.join(", ") };
    let (time, como) = match rivais(deles) {
        Some(mut rivais) => (
            {
                rivais.vantagem = vantagem(&andar);
                procurar(&busca, &times, &rivais, desistiu).ok_or(NENHUM_TIME)?
            },
            "De todos os seus, é o time que melhor enfrenta as habilidades deles; a força deles é estimada pelo poder recomendado.",
        ),
        None => (primeiro, "Não deu para simular estes inimigos: este é o seu time mais forte."),
    };
    let observacao = format!(
        "Andar {}, contra {nomes}.{} {como} O teste usa a formação normal. Quando passar, toque em Outro andar.",
        andar.numero,
        sobre_o_poder(&andar)
    );
    let sugestoes = vec![Sugestao { observacao, ..busca.descrever(&time, 1.0) }];
    Ok(Montagem { titulo: "Teste Shinobi", aviso, sugestoes, evolucao: None, padrao: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escreve_o_poder() {
        assert_eq!([0.0, 730.0, 15_138.0, 3_242_768.0].map(com_pontos), ["0", "730", "15.138", "3.242.768"]);
        let andar = |meu_poder| Andar { numero: 3, inimigos: vec![1], recomendado: 1000.0, meu_poder };
        assert!(sobre_o_poder(&andar(999.9)).contains("99% do recomendado"));
        assert!(sobre_o_poder(&andar(1000.0)).contains("passa do recomendado"));
        assert_eq!(sobre_o_poder(&andar(0.0)), "");
        assert_eq!([0.0, 100.0, 500.0, 5000.0].map(|meu_poder| vantagem(&andar(meu_poder))), [1.0, 3.0, 2.0, 1.0]);
    }
}
