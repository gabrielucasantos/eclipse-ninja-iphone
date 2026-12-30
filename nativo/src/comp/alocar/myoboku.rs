//! O Monte Myoboku: seis treinos, cada um com um item só dele e páginas de dez pontos. O custo e o ganho de cada ponto
//! não estão nas tabelas do jogo: o servidor manda os da página aberta. Os atributos valem para a formação inteira.

use super::pacotes::{Catalogo, Pacote};
use super::*;

/// O nome que o jogo mostra, o item que gasta e o nome dele, na ordem do número que o servidor usa.
pub const TREINOS: [(&str, u32, &str); 6] = [
    ("Balance", 10_840_044, "Mount Myoboku's Gift"),
    ("Oil Control", 10_840_052, "Mount Myoboku's Grasp"),
    ("Frog Kata", 10_190_618, "Mount Myoboku's Training"),
    ("Physical Training", 10_198_158, "Mount Myoboku's Harvest"),
    ("Ninjutsu Training", 10_198_160, "Mount Myoboku's Elixir"),
    ("Sexto treino", 10_812_001, "Mount Myoboku's Prayer Beads"),
];
/// Os dados de cada ponto, na ordem que `Treino::do_jogo` espera: depois do 1º ataque, os de `ATRIBUTOS`.
pub const DADOS_DO_PONTO: [&str; 16] = [
    "key.pageId", "key.nodeId", "flag", "needMaterial", "property.speed",
    "property.hpUlimit", "property.bodyAttack", "property.bodyDefense", "property.ninjaAttack", "property.ninjaDefense",
    "property.critValue", "property.critDamageValue", "property.comboValue", "property.controlValue",
    "property.bodyPenetrateValue", "property.ninjaPenetrateValue",
];
const ATRIBUTOS: [&str; 11] = [
    "vida", "ataque", "defesa", "ninjutsu", "resistência", "crítico", "dano crítico", "combo", "controle", "penetração de taijutsu",
    "penetração de ninjutsu",
];
/// O `flag` de um ponto já treinado.
const FEITO: u32 = 2;

/// A página em que o jogador está em um dos treinos.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Treino {
    pub qual: usize,
    pub pagina: u32,
    pub feitos: usize,
    /// Os que faltam na página, na ordem de treinar.
    pub faltam: Vec<Ponto>,
    /// A página acaba em uma luta, que ele ainda não venceu.
    pub luta: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ponto {
    pub custo: u32,
    pub iniciativa: u32,
    pub outros: [u32; ATRIBUTOS.len()],
}

impl Treino {
    /// Os pontos com os números na ordem de `DADOS_DO_PONTO`. Nada se o treino ainda não abriu.
    pub fn do_jogo(qual: usize, luta: bool, lista: &[Vec<Vec<f64>>]) -> Option<Self> {
        let numero = |dados: &Vec<Vec<f64>>, i: usize| dados[i].first().map_or(0, |valor| *valor as u32);
        let mut lista: Vec<_> = lista.iter().collect();
        lista.sort_by_key(|dados| numero(dados, 1));
        let pagina = numero(lista.first()?, 0);
        let (feitos, faltam): (Vec<_>, Vec<_>) = lista.into_iter().partition(|dados| numero(dados, 2) == FEITO);
        let ponto = |dados: &Vec<Vec<f64>>| Ponto { custo: numero(dados, 3), iniciativa: numero(dados, 4), outros: std::array::from_fn(|i| numero(dados, 5 + i)) };
        Some(Self { qual, pagina, feitos: feitos.len(), faltam: faltam.into_iter().map(ponto).collect(), luta })
    }
}

/// O custo e o ganho dos primeiros `quantos` pontos.
fn somar(pontos: &[Ponto]) -> Ponto {
    pontos.iter().fold(Ponto::default(), |soma, ponto| Ponto {
        custo: soma.custo + ponto.custo,
        iniciativa: soma.iniciativa + ponto.iniciativa,
        outros: std::array::from_fn(|i| soma.outros[i] + ponto.outros[i]),
    })
}

/// "+120 vida, +30 ataque".
fn atributos(ponto: &Ponto) -> String {
    let partes = ponto.outros.iter().zip(ATRIBUTOS).filter(|(valor, _)| **valor > 0);
    partes.map(|(valor, nome)| format!("+{valor} {nome}")).collect::<Vec<_>>().join(", ")
}

/// Os pacotes da bolsa que dão item dos treinos.
struct Pacotes<'a> {
    /// O nome, quantos há e o que dão. Os de escolher vão se gastando.
    todos: Vec<(String, u32, &'a Pacote)>,
}

impl<'a> Pacotes<'a> {
    fn novos(catalogo: Option<&'a Catalogo>, conta: &Conta) -> Self {
        let mut todos: Vec<(String, u32, &Pacote)> = Vec::new();
        for (id, quantos, nome) in conta.bolsa.iter().flat_map(|bolsa| &bolsa.itens) {
            let Some(pacote) = catalogo.and_then(|catalogo| catalogo.de_treino.get(id)) else { continue };
            // O jogo separa em pilhas o que não cabe em uma casa.
            match todos.iter_mut().find(|(.., outro)| std::ptr::eq(*outro, pacote)) {
                Some((_, soma, _)) => *soma += quantos,
                None => todos.push((if nome.is_empty() { pacote.nome.clone() } else { nome.clone() }, *quantos, pacote)),
            }
        }
        Self { todos }
    }

    /// Quais dão o item, e quantos vêm em cada um. Os que não são de escolher não custam nada a ninguém: abre-se todos.
    fn que_dao(&self, item: u32, escolhe: bool) -> impl Iterator<Item = (usize, u32)> {
        let todos = self.todos.iter().enumerate().filter(move |(_, (_, quantos, pacote))| *quantos > 0 && !pacote.misto && pacote.escolhe == escolhe);
        todos.filter_map(move |(i, (.., pacote))| Some((i, pacote.vem.iter().find(|(dele, _)| *dele == item)?.1)))
    }

    fn soma(&self, item: u32, escolhe: bool) -> u32 {
        self.que_dao(item, escolhe).map(|(i, vem)| self.todos[i].1 * vem).sum()
    }

    /// Diz o que abrir para ter mais `falta` do item, e gasta os de escolher.
    fn abrir(&mut self, item: u32, do_item: &str, mut falta: u32) -> String {
        let unidades = |nome: &str, quantos: u32| if quantos == 1 { nome.to_owned() } else { format!("{nome} ({quantos} unidades)") };
        let inteiros: Vec<_> = self.que_dao(item, false).map(|(i, _)| unidades(&self.todos[i].0, self.todos[i].1)).collect();
        falta = falta.saturating_sub(self.soma(item, false));
        let mut quais: Vec<_> = self.que_dao(item, true).collect();
        quais.sort_by_key(|(_, vem)| std::cmp::Reverse(*vem));
        // Dos maiores aos menores sem passar; o que restar sai do menor que ainda tiver.
        let mut usa: Vec<u32> = quais.iter().map(|(i, vem)| {
            let quantos = self.todos[*i].1.min(falta / vem);
            falta -= quantos * vem;
            quantos
        }).collect();
        if falta > 0 && let Some(ultimo) = (0..quais.len()).rev().find(|n| self.todos[quais[*n].0].1 > usa[*n]) {
            usa[ultimo] += 1;
        }
        let mut escolhidos = Vec::new();
        for ((i, _), quantos) in quais.into_iter().zip(usa).filter(|(_, quantos)| *quantos > 0) {
            escolhidos.push(unidades(&self.todos[i].0, quantos));
            self.todos[i].1 -= quantos;
        }
        let mut texto = String::new();
        if !inteiros.is_empty() {
            texto += &format!(" Abra: {}.", inteiros.join(", "));
        }
        if !escolhidos.is_empty() {
            texto += &format!(" Escolha {do_item} em: {}.", escolhidos.join(", "));
        }
        texto
    }

    /// Os que dão o item no lugar de outro prêmio: gastar ou não é com o jogador.
    fn no_lugar_de_outro(&self, item: u32) -> String {
        let dao = self.todos.iter().filter(|(_, quantos, pacote)| *quantos > 0 && pacote.misto && pacote.vem.iter().any(|(dele, _)| *dele == item));
        let nomes: Vec<_> = dao.map(|(nome, ..)| nome.as_str()).collect();
        if nomes.is_empty() { String::new() } else { format!(" Também sai, no lugar de outro prêmio, de: {}.", nomes.join(", ")) }
    }
}

pub(super) fn montar(catalogo: Option<&Catalogo>, conta: &Conta, plano: &mut Plano) {
    let treinos = &conta.recursos.myoboku;
    if treinos.is_empty() {
        plano.avisos.push("O jogo não mostrou seu Monte Myoboku. Se ele já abriu para você, monte de novo.".into());
        return;
    }
    if catalogo.is_none() {
        plano.avisos.push("Monte Myoboku: seus pacotes ficaram fora da conta, porque o jogo não entregou o que vem neles.".into());
    }
    let mut pacotes = Pacotes::novos(catalogo, conta);
    // Os pacotes de escolher servem a vários treinos: primeiro o que dá mais 1º ataque por item.
    let rende = |treino: &Treino| {
        let soma = somar(&treino.faltam);
        f64::from(soma.iniciativa) / f64::from(soma.custo.max(1))
    };
    let mut em_ordem: Vec<&Treino> = treinos.iter().filter(|treino| treino.qual < TREINOS.len()).collect();
    em_ordem.sort_by(|a, b| rende(b).total_cmp(&rende(a)));
    let (mut agora, mut juntar, mut outros) = (Vec::new(), Vec::new(), Vec::new());
    let mut total = 0;
    // Só depois de atender ao 1º ataque de todos, o que sobrou vai para o resto.
    for pelo_ataque in [true, false] {
        em_ordem.retain(|treino| {
            let (nome, item, do_item) = TREINOS[treino.qual];
            if treino.faltam.is_empty() {
                // Sem luta e sem ponto a treinar, este acabou.
                if treino.luta {
                    outros.push(Etapa { imagem: desenho(item), nome: nome.to_owned(), texto: format!("página {} completa. Vença a luta dela para abrir a próxima.", treino.pagina), ganho: String::new() });
                }
                return false;
            }
            let da_iniciativa = |ate: usize| treino.faltam[..ate].iter().rposition(|ponto| ponto.iniciativa > 0).map_or(0, |i| i + 1);
            let (solto, inteiros, a_escolher) = (na_bolsa(conta, item), pacotes.soma(item, false), pacotes.soma(item, true));
            let chega = |tem: u32| (1..=treino.faltam.len()).take_while(|ate| somar(&treino.faltam[..*ate]).custo <= tem).last().unwrap_or(0);
            let sem_escolher = chega(solto + inteiros);
            let com_tudo = chega(solto + inteiros + a_escolher);
            let ate = if pelo_ataque {
                if da_iniciativa(com_tudo) == 0 {
                    return true;
                }
                da_iniciativa(com_tudo).max(sem_escolher)
            } else if da_iniciativa(treino.faltam.len()) > 0 {
                // O 1º ataque da página ainda está longe: os de escolher ficam guardados para ele.
                sem_escolher
            } else {
                com_tudo
            };
            let da_para = ate > 0;
            // Sem dar para nenhum, o alvo é o primeiro que dá 1º ataque; sem nenhum na página, só o próximo.
            let ate = if da_para { ate } else { treino.faltam.iter().position(|ponto| ponto.iniciativa > 0).unwrap_or(0) + 1 };
            let soma = somar(&treino.faltam[..ate]);
            let mut texto = format!("página {}, ponto {} de {} → ponto {}.", treino.pagina, treino.feitos, treino.feitos + treino.faltam.len(), treino.feitos + ate);
            let falta = soma.custo.saturating_sub(solto + inteiros + a_escolher);
            if da_para && soma.custo <= solto {
                texto += &format!(" Gasta {} de {solto} {do_item}.", soma.custo);
            } else if da_para {
                texto += &format!(" Gasta {} {do_item}: você tem {solto} fora dos pacotes.", soma.custo);
                texto += &pacotes.abrir(item, do_item, soma.custo - solto);
            } else {
                let contando = if inteiros + a_escolher > 0 { ", já contando seus pacotes" } else { "" };
                texto += &format!(" Falta juntar {falta} {do_item}{contando}.");
                texto += &pacotes.no_lugar_de_outro(item);
            }
            let ganho = atributos(&soma);
            if !ganho.is_empty() {
                texto += &format!(" Dá {ganho}.");
            }
            if treino.luta {
                texto += " A página seguinte só abre depois da luta desta.";
            }
            let ganho = if soma.iniciativa > 0 { format!("+{}", soma.iniciativa) } else { String::new() };
            let passo = Etapa { imagem: desenho(item), nome: nome.to_owned(), texto, ganho };
            if soma.iniciativa == 0 {
                outros.push(passo);
            } else if da_para {
                total += soma.iniciativa;
                agora.push(passo);
            } else {
                juntar.push((quanto_falta([soma.custo, 0, 0], [falta, 0, 0]), soma.iniciativa, passo));
            }
            false
        });
    }
    juntar.sort_by(|a, b| a.0.total_cmp(&b.0));
    let perto = juntar.first().map(|(falta, ganho, _)| (*falta, *ganho));
    let mut cartao = |quando: Quando, ganho: String, passos: Vec<Etapa>, peso: f64| {
        if let Some(primeira) = passos.first() {
            let sobre = "Os atributos valem para todos da formação. Cada treino gasta um item só dele.".into();
            plano.focos.push(Foco { quando, titulo: "Treine no Monte Myoboku".into(), imagem: primeira.imagem.clone(), ganho, sobre, passos, peso });
        }
    };
    cartao(Quando::Agora, format!("+{total}"), agora, f64::from(total));
    if let Some((falta, ganho)) = perto {
        cartao(Quando::Juntar, format!("+{ganho}"), juntar.into_iter().map(|(.., passo)| passo).collect(), -falta);
    }
    cartao(Quando::Outros, String::new(), outros, 2.0);
}

#[cfg(test)]
mod tests {
    use super::super::tests::{conta, foco, passos};
    use super::*;

    const TITULO: &str = "Treine no Monte Myoboku";

    /// Um ponto como o servidor manda: o número, se já foi feito, o custo, o 1º ataque e a vida.
    fn ponto(numero: u32, flag: u32, custo: u32, iniciativa: u32, vida: u32) -> Vec<Vec<f64>> {
        let mut dados = vec![vec![]; DADOS_DO_PONTO.len()];
        for (i, valor) in [6, numero, flag, custo, iniciativa, vida].into_iter().enumerate() {
            dados[i] = vec![f64::from(valor)];
        }
        dados
    }

    fn plano_de(bolsa: &[(u32, u32)], myoboku: Vec<Treino>) -> Plano {
        let mut plano = Plano::default();
        let catalogo = pacotes::testes::de_treino();
        montar(Some(&catalogo), &conta(bolsa, Recursos { myoboku, ..Recursos::default() }), &mut plano);
        plano
    }

    #[test]
    fn diz_ate_que_ponto_da_para_ir() {
        assert_eq!(Treino::do_jogo(1, false, &[]), None);
        // Fora de ordem, para ver que segue o número do ponto.
        let lista = [ponto(3, 0, 20, 8, 0), ponto(1, 2, 10, 5, 0), ponto(2, 1, 10, 0, 100), ponto(4, 0, 30, 9, 0)];
        let treino = Treino::do_jogo(0, false, &lista).unwrap();
        assert_eq!((treino.pagina, treino.feitos, treino.faltam.len()), (6, 1, 3));

        let plano = plano_de(&[(10_840_044, 35)], vec![treino.clone()]);
        let agora = foco(&plano, Quando::Agora, TITULO);
        assert_eq!(agora.ganho, "+8");
        assert_eq!(passos(agora), ["Balance: página 6, ponto 1 de 4 → ponto 3. Gasta 30 de 35 Mount Myoboku's Gift. Dá +100 vida. +8"]);
        // O primeiro que cabe não dá 1º ataque.
        let plano = plano_de(&[(10_840_044, 10)], vec![treino.clone()]);
        assert_eq!(passos(foco(&plano, Quando::Outros, TITULO)), ["Balance: página 6, ponto 1 de 4 → ponto 2. Gasta 10 de 10 Mount Myoboku's Gift. Dá +100 vida. "]);
        // Não dá para nenhum: junta até o que dá 1º ataque.
        let plano = plano_de(&[(10_840_044, 5)], vec![treino]);
        assert_eq!(passos(foco(&plano, Quando::Juntar, TITULO)), ["Balance: página 6, ponto 1 de 4 → ponto 3. Falta juntar 25 Mount Myoboku's Gift. Dá +100 vida. +8"]);
    }

    #[test]
    fn conta_os_pacotes_da_bolsa_uma_vez_so() {
        let treino = |qual, custo, iniciativa| Treino::do_jogo(qual, false, &[ponto(1, 0, custo, iniciativa, 0)]).unwrap();
        // O 21 abre inteiro (10); do 22 (5 à escolha) bastam dois para os 20 que faltam.
        let plano = plano_de(&[(10_840_044, 5), (21, 1), (22, 4)], vec![treino(0, 25, 8)]);
        let certo = "Balance: página 6, ponto 0 de 1 → ponto 1. Gasta 25 Mount Myoboku's Gift: você tem 5 fora dos pacotes. Abra: P21. Escolha Mount Myoboku's Gift em: P22 (2 unidades). +8";
        assert_eq!(passos(foco(&plano, Quando::Agora, TITULO)), [certo]);

        // Dois treinos querem o mesmo pacote: fica com o que rende mais, e o outro sabe que não sobrou.
        let plano = plano_de(&[(23, 1)], vec![treino(0, 15, 3), treino(1, 15, 9)]);
        let certo = "Oil Control: página 6, ponto 0 de 1 → ponto 1. Gasta 15 Mount Myoboku's Grasp: você tem 0 fora dos pacotes. Escolha Mount Myoboku's Grasp em: P23. +9";
        assert_eq!(passos(foco(&plano, Quando::Agora, TITULO)), [certo]);
        assert_eq!(passos(foco(&plano, Quando::Juntar, TITULO)), ["Balance: página 6, ponto 0 de 1 → ponto 1. Falta juntar 15 Mount Myoboku's Gift. +3"]);

        // O que tira outra coisa do jogador e o sorteio não entram na conta; o primeiro é só dito.
        let plano = plano_de(&[(22, 1), (24, 1), (25, 1)], vec![treino(0, 20, 8)]);
        let certo = "Balance: página 6, ponto 0 de 1 → ponto 1. Falta juntar 15 Mount Myoboku's Gift, já contando seus pacotes. Também sai, no lugar de outro prêmio, de: P24. +8";
        assert_eq!(passos(foco(&plano, Quando::Juntar, TITULO)), [certo]);
    }

    #[test]
    fn a_pagina_completa_pede_a_luta_e_o_treino_acabado_some() {
        let feita = |luta| Treino::do_jogo(1, luta, &[ponto(1, 2, 10, 5, 0)]).unwrap();
        let plano = plano_de(&[], vec![feita(true)]);
        assert_eq!(passos(foco(&plano, Quando::Outros, TITULO)), ["Oil Control: página 6 completa. Vença a luta dela para abrir a próxima. "]);
        let plano = plano_de(&[], vec![feita(false)]);
        assert!(plano.focos.is_empty() && plano.avisos.is_empty(), "{plano:#?}");
        assert!(plano_de(&[], Vec::new()).avisos[0].contains("Monte Myoboku"));
    }
}
