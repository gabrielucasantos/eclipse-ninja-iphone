//! "Seu objetivo": para cada um que ataca, o nível de runa, magatama, encantamento e refino que metade dos times logo
//! acima do jogador já tem na mesma vez. São somas, e não médias: assim o que falta é exato.

use super::extras::{ENCANTO_DA_CABECA, INICIATIVA, MAGATAMAS, Peca, REFINO, Tabelas};
use super::*;
use crate::comp::padrao::Visto;

/// Com menos times que isto, a metade deles não diz nada.
const AMOSTRA: usize = 3;
const MEU: &str = "Seu personagem";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Objetivo {
    pub resumo: String,
    pub sobre: String,
    /// Na ordem de ataque.
    pub alvos: Vec<Alvo>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Alvo {
    pub nome: String,
    pub imagem: String,
    pub texto: String,
    /// O primeiro a que falta algo.
    pub foco: bool,
    pub metas: Vec<Nivel>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Nivel {
    pub nome: String,
    pub imagem: String,
    pub hoje: u32,
    pub meta: u32,
}

impl Objetivo {
    pub fn imagens(&self) -> impl Iterator<Item = &str> {
        self.alvos.iter().flat_map(|alvo| std::iter::once(&*alvo.imagem).chain(alvo.metas.iter().map(|meta| &*meta.imagem)))
    }
}

/// Os níveis de runas, magatamas, encantamento da cabeça e refino de um ninja, somados nas cinco peças: um lugar vazio
/// conta como 0. Nada se o jogo não mostrou nenhuma peça dele.
fn niveis(tabelas: &Tabelas, pecas: &[Peca], ninja: u32) -> Option<[u32; 4]> {
    let e_dele = |peca: &&Peca| peca.ninja == ninja || principal(ninja).is_some() && principal(peca.ninja).is_some();
    let dele: Vec<&Peca> = pecas.iter().filter(e_dele).collect();
    let magatamas = MAGATAMAS.map(|(tipo, _)| tipo);
    let das_joias = |peca: &Peca, tipos: &[u32]| -> Vec<u32> { peca.joias.iter().filter_map(|(id, _)| tabelas.nivel(*id, tipos)).collect() };
    let runas = dele.iter().filter_map(|peca| das_joias(peca, &[INICIATIVA]).into_iter().max()).sum();
    let magatamas = dele.iter().flat_map(|peca| das_joias(peca, &magatamas)).sum();
    let refino = dele.iter().map(|peca| peca.refino).sum();
    let encanto = dele.iter().find(|peca| peca.lugar == 1).map_or(0, |peca| peca.encanto);
    (!dele.is_empty()).then_some([runas, magatamas, encanto, refino])
}

/// "a, b e c".
fn juntar(partes: &[String]) -> String {
    match partes {
        [] => String::new(),
        [so] => so.clone(),
        [antes @ .., ultima] => format!("{} e {ultima}", antes.join(", ")),
    }
}

/// Erra com o que dizer ao jogador.
pub(super) fn montar(tabelas: &Tabelas, fichas: &Fichas, conta: &Conta) -> Result<Objetivo, String> {
    let mut meu: Vec<(u32, usize)> = conta.recursos.casas.iter().copied().filter(|(_, casa)| *casa < ORDEM_DAS_CASAS.len()).collect();
    meu.sort_by_key(|(_, casa)| vez_da_casa(*casa));
    if meu.is_empty() || conta.recursos.pecas.is_empty() {
        return Err("Sem objetivo por enquanto: o jogo não mostrou sua formação ou seus equipamentos. Monte de novo.".into());
    }
    // De cada time, os níveis de quem age em cada vez.
    let perto = conta.ranking.iter().flatten().filter(|time| time.no_geral > 0 && !time.pecas.is_empty());
    let deles: Vec<(u32, Vec<Option<[u32; 4]>>)> = perto.filter_map(Visto::novo).map(|visto| {
        (visto.time.no_geral, visto.ordem.iter().map(|(id, _)| niveis(tabelas, &visto.time.pecas, *id)).collect())
    }).collect();
    if deles.len() < AMOSTRA {
        return Err("Sem objetivo por enquanto: o jogo não mostrou os equipamentos dos times logo acima de você no ranking geral.".into());
    }
    // O que nenhum deles tem é o que o jogo não mostrou.
    let veio: [bool; 4] = std::array::from_fn(|qual| deles.iter().flat_map(|(_, time)| time).flatten().any(|niveis| niveis[qual] > 0));
    let nomes = ["Runas de Iniciativa", "Magatamas", "Encantamento da cabeça", "Refino"];
    let imagens = [INICIATIVA * 1000 + 501, MAGATAMAS[0].0 * 1000 + 501, ENCANTO_DA_CABECA, REFINO[2].0];

    let mut alvos = Vec::new();
    for (vez, (id, _)) in meu.iter().enumerate().take(TAMANHO_DO_TIME) {
        let hoje = niveis(tabelas, &conta.recursos.pecas, *id).unwrap_or_default();
        let metas = (0..4).filter(|qual| veio[*qual]).filter_map(|qual| {
            let mut valores: Vec<u32> = deles.iter().filter_map(|(_, time)| Some(time[vez]?[qual])).collect();
            valores.sort_unstable();
            // Um nível que existe: pelo menos metade tem este ou mais.
            let meta = (valores.len() >= AMOSTRA).then(|| valores[valores.len() / 2])?;
            Some(Nivel { nome: nomes[qual].into(), imagem: desenho(imagens[qual]), hoje: hoje[qual], meta })
        });
        let metas: Vec<Nivel> = metas.collect();
        let faltam = metas.iter().filter(|nivel| nivel.hoje < nivel.meta).count();
        let foco = faltam > 0 && !alvos.iter().any(|alvo: &Alvo| alvo.foco);
        let texto = match faltam {
            0 => "Tudo na meta".to_owned(),
            1 => "Falta 1 meta".to_owned(),
            _ => format!("Faltam {faltam} metas"),
        };
        let nome = if principal(*id).is_some() { MEU } else { fichas.ninjas.get(id).map_or("Ninja sem nome", |ficha| ficha.nome.trim()) };
        alvos.push(Alvo {
            nome: nome.to_owned(),
            imagem: retrato(*id),
            texto: if foco { format!("Foque aqui primeiro. {texto}") } else { texto },
            foco,
            metas,
        });
    }

    let no_topo = deles.iter().all(|(posicao, _)| *posicao <= 11);
    let quem = format!("os {} times {}", deles.len(), if no_topo { "do topo" } else { "logo acima de você no ranking geral" });
    let resumo = match alvos.iter().enumerate().find(|(_, alvo)| alvo.foco) {
        Some((vez, alvo)) => {
            let partes: Vec<String> = alvo.metas.iter().filter(|nivel| nivel.hoje < nivel.meta).map(|nivel| {
                let falta = nivel.meta - nivel.hoje;
                let niveis = if falta == 1 { "nível" } else { "níveis" };
                format!("{falta} {niveis} de {}", nivel.nome.to_lowercase().replace("iniciativa", "Iniciativa"))
            }).collect();
            let nome = if alvo.nome == MEU { "seu personagem" } else { &alvo.nome };
            format!("Para brigar com {quem}: suba em {nome}, {}º do seu time a atacar, {}.", vez + 1, juntar(&partes))
        }
        None => format!("Seu time já tem o nível d{quem}. Para passar deles, siga a lista abaixo."),
    };
    let sobre = format!("Hoje → o nível que metade d{quem} já tem em cada vez de atacar. São os níveis somados das 5 peças; o encantamento é só o da cabeça.");
    Ok(Objetivo { resumo, sobre, alvos })
}

#[cfg(test)]
mod tests {
    use super::super::extras::tests::tabelas;
    use super::super::tests::conta;
    use super::*;

    const EU: u32 = 10_000_101;

    /// Uma peça de cada lugar, todas com a mesma runa, a mesma magatama e o mesmo refino.
    fn pecas(ninja: u32, runa: u32, magatama: u32, encanto: u32, refino: u32) -> Vec<Peca> {
        (1..=5).map(|lugar| Peca { ninja, lugar, refino, encanto, joias: vec![(runa, 0), (magatama, 0)], ..Peca::default() }).collect()
    }

    fn time(no_geral: u32, encanto: u32) -> TimeDoRanking {
        TimeDoRanking {
            // O 30 age primeiro, depois o 20, o principal e o 40.
            ninjas: vec![(20, Some(5)), (30, Some(2)), (40, Some(4))],
            principal: Some((principal(10_000_501).unwrap(), Some(1))),
            no_geral,
            pecas: [30, 20, 10_000_501, 40].into_iter().flat_map(|ninja| pecas(ninja, 44_006_301, 40_702_201, encanto, 8)).collect(),
            ..TimeDoRanking::default()
        }
    }

    fn minha(ranking: Vec<TimeDoRanking>, meus: Vec<Peca>) -> Conta {
        let recursos = Recursos { casas: vec![(EU, 7), (20, 2), (30, 5), (40, 8)], pecas: meus, ..Recursos::default() };
        Conta { ranking: Some(ranking), ..conta(&[], recursos) }
    }

    #[test]
    fn a_meta_e_o_que_metade_dos_de_cima_tem_na_mesma_vez() {
        let mut meus = pecas(20, 44_006_301, 40_702_201, 10, 8);
        meus.extend(pecas(30, 44_006_301, 40_702_101, 4, 9));
        // Só três das cinco peças do principal têm runa: 3 x 3.
        meus.extend(pecas(10_000_102, 44_006_301, 40_702_201, 10, 8));
        meus.iter_mut().rev().take(2).for_each(|peca| peca.joias.clear());
        let longe = time(0, 30);
        let ranking = vec![longe, time(40, 6), time(41, 10), time(42, 12)];
        let objetivo = montar(&tabelas(), &Fichas::default(), &minha(ranking.clone(), meus.clone())).unwrap();
        let visto: Vec<Vec<(u32, u32)>> = objetivo.alvos.iter().map(|alvo| alvo.metas.iter().map(|nivel| (nivel.hoje, nivel.meta)).collect()).collect();
        assert_eq!(visto, [
            vec![(15, 15), (10, 10), (10, 10), (40, 40)],
            vec![(15, 15), (5, 10), (4, 10), (45, 40)],
            vec![(0, 15), (0, 10), (0, 10), (0, 40)],
            vec![(9, 15), (6, 10), (10, 10), (40, 40)],
        ]);
        assert_eq!(objetivo.alvos.iter().map(|alvo| alvo.foco).collect::<Vec<_>>(), [false, true, false, false]);
        assert_eq!(objetivo.alvos[3].nome, "Seu personagem");
        assert_eq!(objetivo.resumo, "Para brigar com os 3 times logo acima de você no ranking geral: suba em Ninja sem nome, 2º do seu time a atacar, 5 níveis de magatamas e 6 níveis de encantamento da cabeça.");
        // Sem as peças deles, sem as dele ou com poucos times, diz por quê.
        let sem_pecas = ranking.iter().map(|time| TimeDoRanking { pecas: Vec::new(), ..time.clone() }).collect();
        for conta in [minha(sem_pecas, meus.clone()), minha(ranking.clone(), Vec::new()), minha(ranking[..3].to_vec(), meus)] {
            assert!(montar(&tabelas(), &Fichas::default(), &conta).unwrap_err().starts_with("Sem objetivo"));
        }
    }

    #[test]
    fn o_que_o_jogo_nao_mostrou_nao_vira_meta() {
        let ranking = (1..=3).map(|posicao| time(posicao, 0)).collect();
        let meus = [20, 30, 40, EU].into_iter().flat_map(|ninja| pecas(ninja, 44_006_301, 40_702_201, 9, 9)).collect();
        let objetivo = montar(&tabelas(), &Fichas::default(), &minha(ranking, meus)).unwrap();
        assert!(objetivo.alvos.iter().all(|alvo| alvo.texto == "Tudo na meta" && alvo.metas.iter().all(|nivel| nivel.nome != "Encantamento da cabeça")));
        assert_eq!(objetivo.resumo, "Seu time já tem o nível dos 3 times do topo. Para passar deles, siga a lista abaixo.");
    }
}
