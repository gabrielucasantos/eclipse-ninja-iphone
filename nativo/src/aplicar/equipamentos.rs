//! Dá os equipamentos mais fortes a quem age primeiro, com o mesmo comando da janela Trocar equipamentos do jogo: uma
//! peça de cada vez, sem tirar a que estava. Os aprimoramentos, joias e runas são da peça e vão com ela.

use super::mensagem::{SEGUNDA_SENHA, pediu_senha};
use super::{Etapa, PRAZO, Vez};
use ruffle_core::{Argument, HeldObject, Player};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// Os ninjas que estão com o jogador, os guardados e a bolsa. O 3 é `ItemTabs.EQUIPMENT`; o 4 são as joias.
const LEITURAS: [(&str, &[Argument], &str); 3] = [
    ("ninja.command::RequestNinjaPackageCommand", &[Argument::Number(1.0)], "ninjas"),
    ("ninja.command::RequestNinjaStorageCommand", &[Argument::Number(1.0)], "ninjas"),
    ("bag.command::GetBagTabDataCommand", &[Argument::Number(3.0), Argument::Bool(true)], "data"),
];
const POR: &str = "equipment.cmd::EquipCommand";
const TIRAR: &str = "equipment.cmd::UnequipCommand";
/// Cabeça, arma, armadura, pergaminho e acessório. Os outros o jogo esconde.
const LUGARES: std::ops::RangeInclusive<u32> = 1..=5;
/// O jogo desiste sozinho antes do nosso prazo, e aí o comando acaba com este erro mesmo que o servidor tenha feito.
const SEM_RESPOSTA: f64 = 1.0;
/// Vinte do time e o que devolver aos outros.
const TROCAS_NO_MAXIMO: usize = 40;
const RECUSAS_NO_MAXIMO: usize = 2;

const DADOS: [&str; 41] = [
    "id", "level", "forgeLevel", "quality",
    "val1", "val2", "val3", "val4", "val5",
    "upgradeVal1", "upgradeVal2", "upgradeVal3", "upgradeVal4", "upgradeVal5",
    "fixed1", "fixed2", "fixed3", "fixed4", "fixed5",
    "gems.val1", "gems.val2", "gems.val3", "gems.val4", "gems.val5",
    "forgePropVal1", "forgePropVal2", "forgePropVal3", "forgePropVal4", "forgePropVal5",
    "forgeQualityVal1", "forgeQualityVal2", "forgeQualityVal3", "forgeQualityVal4", "forgeQualityVal5",
    "stones.val6", "stones.val7", "stones.val8", "stones.val9", "stones.val10",
    "fumoInfo.levelAttr.nowLevelBaseRate", "fumoInfo.levelAttr.hp",
];
/// O encantamento, na ordem dos cinco atributos; a vida já está em `DADOS`.
const ENCANTO: [&str; 4] =
    ["fumoInfo.levelAttr.bodyAttack", "fumoInfo.levelAttr.bodyDefense", "fumoInfo.levelAttr.ninjaAttack", "fumoInfo.levelAttr.ninjaDefense"];

#[derive(Clone, Debug, PartialEq)]
struct Peca {
    /// Tem 64 bits: passar por `f64` apontaria para outra peça.
    id: String,
    lugar: u32,
    forca: f64,
    /// Nível, forja e qualidade, para quando a força empata.
    desempate: [f64; 3],
    /// Quem usa; ninguém é a bolsa.
    dono: Option<u32>,
}

/// O que se quer: em quem, em que lugar e qual peça. Sem peça, o lugar fica vazio.
type Alvo = (u32, u32, Option<String>);

/// A força de uma peça. A vida vale metade: os conjuntos do jogo dão o dobro dela.
fn forca(dados: &[Vec<f64>]) -> f64 {
    let soma = |i: usize| dados.get(i).map_or(0.0, |valores| valores.iter().sum::<f64>());
    let encanto = |atributo: usize| (soma(if atributo == 0 { 40 } else { 40 + atributo }) * soma(39) / 100.0).floor();
    let atributos = (0..5).map(|i| {
        let total = soma(4 + i) + soma(9 + i) + soma(14 + i) + soma(19 + i) + encanto(i);
        if i == 0 { total / 2.0 } else { total }
    });
    atributos.sum::<f64>() + (24..39).map(soma).sum::<f64>()
}

/// Para cada lugar, a mais forte com o primeiro a agir, a segunda com o segundo, e assim vai. Quem já usa uma tão forte
/// quanto fica com ela: repetir não troca nada. As `proibidas` só servem a quem já as usa.
fn escolher(pecas: &[Peca], ordem: &[u32], proibidas: &HashSet<String>) -> Vec<Alvo> {
    let mut alvo = Vec::new();
    for lugar in LUGARES {
        let mut daqui: Vec<&Peca> = pecas.iter().filter(|peca| peca.lugar == lugar).collect();
        for quem in ordem {
            let valor = |peca: &Peca| [peca.forca, peca.desempate[0], peca.desempate[1], peca.desempate[2]];
            // Entre as iguais, a que ele já usa, depois as que não são de ninguém do time.
            let preferencia = |peca: &Peca| match peca.dono {
                Some(dono) if dono == *quem => 2,
                Some(dono) if ordem.contains(&dono) => 0,
                _ => 1,
            };
            let pode = |peca: &Peca| peca.dono == Some(*quem) || !proibidas.contains(&peca.id);
            let melhor = daqui.iter().enumerate().filter(|(_, peca)| pode(peca)).max_by(|(_, a), (_, b)| {
                let valores = valor(a).into_iter().zip(valor(b)).map(|(a, b)| a.total_cmp(&b));
                let mais_forte = valores.fold(std::cmp::Ordering::Equal, std::cmp::Ordering::then);
                mais_forte.then(preferencia(a).cmp(&preferencia(b))).then_with(|| b.id.cmp(&a.id))
            });
            if let Some((i, _)) = melhor {
                alvo.push((*quem, lugar, Some(daqui.remove(i).id.clone())));
            }
        }
    }
    // Quem age primeiro recebe primeiro.
    alvo.sort_by_key(|(quem, lugar, _)| (ordem.iter().position(|outro| outro == quem), *lugar));
    alvo
}

/// O que cada um usa agora, para poder devolver.
fn em_uso(pecas: &[Peca], quem: &[u32]) -> Vec<Alvo> {
    let usa = |quem: u32, lugar: u32| pecas.iter().find(|peca| peca.dono == Some(quem) && peca.lugar == lugar).map(|peca| peca.id.clone());
    quem.iter().flat_map(|quem| LUGARES.map(move |lugar| (*quem, lugar, usa(*quem, lugar)))).collect()
}

/// A primeira troca que falta: em quem, a peça e se é para pôr. Esvaziar fica para o fim.
fn proxima(pecas: &[Peca], alvo: &[Alvo]) -> Option<(u32, String, bool)> {
    let usa = |quem: u32, lugar: u32| pecas.iter().find(|peca| peca.dono == Some(quem) && peca.lugar == lugar);
    let por = alvo.iter().find_map(|(quem, lugar, id)| {
        let id = id.as_ref()?;
        (usa(*quem, *lugar).map(|peca| &peca.id) != Some(id)).then(|| (*quem, id.clone(), true))
    });
    por.or_else(|| {
        let mut vazios = alvo.iter().filter(|(.., id)| id.is_none());
        vazios.find_map(|(quem, lugar, _)| Some((*quem, usa(*quem, *lugar)?.id.clone(), false)))
    })
}

/// Como fica depois da troca. A que estava no lugar vai para a bolsa.
fn feita(pecas: &mut [Peca], (quem, id, por): &(u32, String, bool)) {
    let Some(lugar) = pecas.iter().find(|peca| peca.id == *id).map(|peca| peca.lugar) else { return };
    for peca in pecas.iter_mut().filter(|peca| peca.lugar == lugar) {
        if peca.id == *id {
            peca.dono = por.then_some(*quem);
        } else if peca.dono == Some(*quem) && *por {
            peca.dono = None;
        }
    }
}

#[derive(Default)]
struct Leitura {
    pecas: Vec<Peca>,
    donos: HashSet<u32>,
    /// Os emprestados por um tempo: não dão nem recebem.
    alugados: HashSet<u32>,
}

impl Leitura {
    /// Junta uma das respostas. Nada se os textos não casam com as peças: aí não dá para saber qual é qual.
    fn juntar(&mut self, player: &mut Player, pedido: &HeldObject, lista: &str) -> Option<()> {
        let mut dono_de_cada = Vec::new();
        let pecas = if lista == "ninjas" {
            for dados in player.read_held(pedido, lista, &["sequence", "hireLeftCd", "equipments.id"])? {
                let quem = *dados[0].first()? as u32;
                // Os dois comandos podem mostrar o mesmo ninja: vale o primeiro.
                let novo = self.donos.insert(quem);
                if dados[1].first().is_some_and(|resta| *resta > 0.0) {
                    self.alugados.insert(quem);
                }
                dono_de_cada.extend(dados[2].iter().map(|_| (Some(quem), novo)));
            }
            format!("{lista}.equipments")
        } else {
            lista.to_owned()
        };
        let campos: Vec<&str> = DADOS.into_iter().chain(ENCANTO).collect();
        let dados = player.read_held(pedido, &pecas, &campos)?;
        let ids = player.read_held_texts(pedido, &format!("{pecas}.sequenceId"))?;
        if lista == "data" {
            dono_de_cada = vec![(None, true); dados.len()];
        }
        if dados.len() != ids.len() || dados.len() != dono_de_cada.len() {
            tracing::warn!("Aplicar: {} peças, {} números e {} donos", dados.len(), ids.len(), dono_de_cada.len());
            return None;
        }
        for ((dados, id), (dono, novo)) in dados.iter().zip(ids).zip(dono_de_cada) {
            let numero = |i: usize| dados[i].first().copied().unwrap_or(0.0);
            let lugar = numero(0) as u32 / 1000 % 10;
            if !novo || !LUGARES.contains(&lugar) {
                continue;
            }
            if id.is_empty() || id == "0" || self.pecas.iter().any(|peca| peca.id == id) {
                tracing::warn!("Aplicar: peça sem número ou repetida: {id}");
                return None;
            }
            self.pecas.push(Peca { id, lugar, forca: forca(dados), desempate: [numero(1), numero(2), numero(3)], dono });
        }
        Some(())
    }
}

/// Para que é a leitura.
#[derive(Clone, Debug, PartialEq)]
enum Motivo {
    Comecar,
    /// Conferir a primeira troca ou uma sem resposta: a peça que deveria estar em quem.
    Conferir(u32, String, bool),
    Terminar,
}

enum Fase {
    Lendo(usize, Option<(HeldObject, Instant)>, Leitura, Motivo),
    Trocando(Option<(HeldObject, Instant, (u32, String, bool))>),
}

pub struct Equipamentos {
    fase: Fase,
    pecas: Vec<Peca>,
    alugados: HashSet<u32>,
    alvo: Vec<Alvo>,
    antes: Vec<Alvo>,
    /// As que o servidor não deixou mudar de ninja.
    proibidas: HashSet<String>,
    trocas: usize,
    conferida: bool,
    /// Os de fora do time já receberam o que sobrou.
    devolvidas: bool,
    /// Por que está desfazendo.
    voltando: Option<String>,
}

impl Equipamentos {
    pub fn novos() -> Self {
        Self {
            fase: Fase::Lendo(0, None, Leitura::default(), Motivo::Comecar),
            pecas: Vec::new(),
            alugados: HashSet::new(),
            alvo: Vec::new(),
            antes: Vec::new(),
            proibidas: HashSet::new(),
            trocas: 0,
            conferida: false,
            devolvidas: false,
            voltando: None,
        }
    }

    fn ler(&mut self, motivo: Motivo) {
        self.fase = Fase::Lendo(0, None, Leitura::default(), motivo);
    }

    fn planejar(&mut self, ordem: &[Vez]) {
        let ordem: Vec<u32> = ordem.iter().map(|vez| vez.quem).filter(|quem| !self.alugados.contains(quem)).collect();
        let servem: Vec<Peca> =
            self.pecas.iter().filter(|peca| peca.dono.is_none_or(|dono| !self.alugados.contains(&dono))).cloned().collect();
        self.alvo = escolher(&servem, &ordem, &self.proibidas);
        self.devolvidas = false;
    }

    /// Quem não é do time e ficou sem uma peça recebe a melhor que sobrou na bolsa.
    fn devolver(&mut self, ordem: &[Vez]) {
        self.devolvidas = true;
        let mut usadas: HashSet<String> = self.alvo.iter().filter_map(|(.., id)| id.clone()).collect();
        for (quem, lugar, tinha) in self.antes.clone() {
            let sem = self.pecas.iter().all(|peca| peca.dono != Some(quem) || peca.lugar != lugar);
            if tinha.is_none() || !sem || ordem.iter().any(|vez| vez.quem == quem) {
                continue;
            }
            let livres = self.pecas.iter().filter(|peca| peca.lugar == lugar && peca.dono.is_none() && !usadas.contains(&peca.id));
            if let Some(peca) = livres.max_by(|a, b| a.forca.total_cmp(&b.forca)) {
                usadas.insert(peca.id.clone());
                self.alvo.push((quem, lugar, Some(peca.id.clone())));
            }
        }
    }

    fn desfazer(&mut self, motivo: String) {
        tracing::warn!("Aplicar: equipamentos: {motivo}; desfazendo");
        self.alvo.clone_from(&self.antes);
        self.voltando = Some(motivo);
        self.trocas = 0;
        self.fase = Fase::Trocando(None);
    }

    fn recusada(&mut self, (quem, id, _): &(u32, String, bool), ordem: &[Vez]) -> Option<Result<String, String>> {
        if self.voltando.is_some() {
            return Some(Err("o jogo recusou uma troca de equipamento e também a volta: confira os equipamentos no jogo".into()));
        }
        // Devolver aos de fora é um agrado: se não dá, a peça fica na bolsa.
        if ordem.iter().all(|vez| vez.quem != *quem) {
            self.alvo.retain(|(outro, _, peca)| outro != quem || peca.as_ref() != Some(id));
            self.fase = Fase::Trocando(None);
            return None;
        }
        self.proibidas.insert(id.clone());
        if self.proibidas.len() > RECUSAS_NO_MAXIMO {
            self.desfazer("o jogo recusou as trocas de equipamento".into());
        } else {
            self.planejar(ordem);
            self.fase = Fase::Trocando(None);
        }
        None
    }

    fn leu(&mut self, leitura: Leitura, motivo: Motivo, ordem: &[Vez]) -> Option<Result<String, String>> {
        if let Some(vez) = ordem.iter().find(|vez| !leitura.donos.contains(&vez.quem)) {
            tracing::warn!("Aplicar: o ninja {} não veio com os equipamentos", vez.quem);
            return Some(Err(self.sem_leitura()));
        }
        (self.pecas, self.alugados) = (leitura.pecas, leitura.alugados);
        match motivo {
            Motivo::Comecar => {
                let mut todos: Vec<u32> = leitura.donos.into_iter().collect();
                todos.sort_unstable();
                self.antes = em_uso(&self.pecas, &todos);
                self.planejar(ordem);
                if proxima(&self.pecas, &self.alvo).is_none() {
                    return Some(Ok("os equipamentos já eram os melhores de cada um".into()));
                }
                self.fase = Fase::Trocando(None);
                None
            }
            Motivo::Conferir(quem, id, por) => {
                let antes: HashMap<&String, u32> = self.antes.iter().filter_map(|(quem, _, id)| Some((id.as_ref()?, *quem))).collect();
                if let Some(some) = antes.keys().find(|id| self.pecas.iter().all(|peca| peca.id != ***id)) {
                    tracing::warn!("Aplicar: a peça {some} sumiu depois da troca");
                    return Some(Err("parei nos equipamentos: uma peça não apareceu depois da troca. Confira no jogo e me mande o relatório".into()));
                }
                self.conferida = true;
                let esta = self.pecas.iter().any(|peca| peca.id == id && peca.dono == Some(quem));
                if esta == por {
                    self.fase = Fase::Trocando(None);
                    return None;
                }
                self.recusada(&(quem, id, por), ordem)
            }
            Motivo::Terminar if proxima(&self.pecas, &self.alvo).is_some() => {
                Some(Err("troquei os equipamentos e o jogo não confirmou todos: confira no jogo".into()))
            }
            Motivo::Terminar => Some(match &self.voltando {
                Some(motivo) => Err(format!("{motivo}, e devolvi os que estavam")),
                None => Ok("os equipamentos também, os mais fortes com quem age primeiro".into()),
            }),
        }
    }

    fn sem_leitura(&self) -> String {
        if self.trocas == 0 && self.voltando.is_none() {
            "o jogo não mostrou os equipamentos, e não mexi neles".into()
        } else {
            "o jogo parou de mostrar os equipamentos no meio da troca: confira no jogo".into()
        }
    }
}

impl Etapa for Equipamentos {
    fn nome(&self) -> &'static str {
        "os equipamentos"
    }

    fn no_ar(&self) -> bool {
        self.trocas > 0 || self.voltando.is_some()
    }

    fn andar(&mut self, player: &mut Player, agora: Instant, ordem: &[Vez]) -> Option<Result<String, String>> {
        match std::mem::replace(&mut self.fase, Fase::Trocando(None)) {
            Fase::Lendo(qual, None, leitura, motivo) => {
                let (classe, argumentos, _) = LEITURAS[qual];
                let Some(pedido) = player.create_and_call(classe, argumentos, "call") else {
                    return Some(Err(self.sem_leitura()));
                };
                self.fase = Fase::Lendo(qual, Some((pedido, agora)), leitura, motivo);
                None
            }
            Fase::Lendo(qual, Some((pedido, desde)), mut leitura, motivo) => {
                match super::respondeu(player, &pedido) {
                    None if agora.duration_since(desde) < PRAZO => self.fase = Fase::Lendo(qual, Some((pedido, desde)), leitura, motivo),
                    Some(true) if leitura.juntar(player, &pedido, LEITURAS[qual].2).is_some() => {
                        if qual + 1 == LEITURAS.len() {
                            return self.leu(leitura, motivo, ordem);
                        }
                        self.fase = Fase::Lendo(qual + 1, None, leitura, motivo);
                    }
                    _ => return Some(Err(self.sem_leitura())),
                }
                None
            }
            Fase::Trocando(None) => {
                let mut troca = proxima(&self.pecas, &self.alvo);
                if troca.is_none() && !self.devolvidas && self.voltando.is_none() {
                    self.devolver(ordem);
                    troca = proxima(&self.pecas, &self.alvo);
                }
                let Some(troca) = troca else {
                    self.ler(Motivo::Terminar);
                    return None;
                };
                if self.trocas >= TROCAS_NO_MAXIMO {
                    return Some(Err("parei nos equipamentos: o jogo não fazia o que respondia. Confira no jogo".into()));
                }
                self.trocas += 1;
                let argumentos = [Argument::Number(f64::from(troca.0)), Argument::Text(&troca.1)];
                let Some(pedido) = player.create_and_call(if troca.2 { POR } else { TIRAR }, &argumentos, "call") else {
                    self.ler(Motivo::Conferir(troca.0, troca.1, troca.2));
                    return None;
                };
                self.fase = Fase::Trocando(Some((pedido, agora, troca)));
                None
            }
            Fase::Trocando(Some((pedido, desde, troca))) => {
                let lido = player.read_held(&pedido, "", &["isFinish()", "errorCode", "ecode"]).unwrap_or_default();
                let valor = |i: usize| lido.first().and_then(|dados| dados[i].first()).copied().unwrap_or(0.0);
                let erro = if valor(2) != 0.0 { valor(2) } else { valor(1) };
                if valor(0) <= 0.0 && agora.duration_since(desde) < PRAZO {
                    self.fase = Fase::Trocando(Some((pedido, desde, troca)));
                    return None;
                }
                tracing::warn!("Aplicar: equipamento {troca:?}: acabou {}, erro {erro}", valor(0));
                if valor(0) <= 0.0 || erro == SEM_RESPOSTA {
                    self.ler(Motivo::Conferir(troca.0, troca.1, troca.2));
                } else if erro == SEGUNDA_SENHA {
                    return pediu_senha(self.nome());
                } else if erro != 0.0 {
                    return self.recusada(&troca, ordem);
                } else {
                    feita(&mut self.pecas, &troca);
                    // Para onde vai a peça que estava lá só o servidor sabe: confere na primeira.
                    if self.conferida {
                        self.fase = Fase::Trocando(None);
                    } else {
                        self.ler(Motivo::Conferir(troca.0, troca.1, troca.2));
                    }
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peca(id: &str, lugar: u32, forca: f64, dono: Option<u32>) -> Peca {
        Peca { id: id.into(), lugar, forca, desempate: [0.0; 3], dono }
    }

    #[test]
    fn a_mais_forte_vai_para_quem_age_primeiro() {
        let mut pecas = vec![peca("a", 1, 5.0, Some(9)), peca("b", 1, 9.0, Some(3)), peca("c", 1, 7.0, None), peca("d", 2, 1.0, Some(3)), peca("e", 2, 1.0, None)];
        let alvo = escolher(&pecas, &[0, 3], &HashSet::new());
        let certo = |quem: u32, lugar: u32, id: &str| (quem, lugar, Some(id.to_owned()));
        assert_eq!(alvo, [certo(0, 1, "b"), certo(0, 2, "e"), certo(3, 1, "c"), certo(3, 2, "d")]);
        // A que o jogo não deixa sair fica com quem a usa, e não vai para a bolsa.
        let sem_a_b = escolher(&pecas, &[0, 3], &HashSet::from(["b".to_owned()]));
        assert_eq!(sem_a_b, [certo(0, 1, "c"), certo(0, 2, "e"), certo(3, 1, "b"), certo(3, 2, "d")]);
        let mut passos = 0;
        while let Some(troca) = proxima(&pecas, &alvo) {
            feita(&mut pecas, &troca);
            passos += 1;
        }
        assert_eq!(passos, 3);
        // De novo, nada muda.
        assert_eq!(escolher(&pecas, &[0, 3], &HashSet::new()), alvo);
    }

    #[test]
    fn soma_tudo_o_que_a_peca_da() {
        let mut dados = vec![Vec::new(); DADOS.len() + ENCANTO.len()];
        (dados[4], dados[5], dados[19]) = (vec![100.0], vec![10.0], vec![10.0, 10.0]);
        // Pedra, e 50% de encantamento sobre 7 de ataque.
        (dados[38], dados[39], dados[41]) = (vec![3.0], vec![50.0], vec![7.0]);
        assert_eq!(forca(&dados), 60.0 + 10.0 + 3.0 + 3.0);
    }
}
