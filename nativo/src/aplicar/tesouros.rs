//! Os Treasured Tools: um por ninja, o melhor com quem age primeiro. Só três mensagens, duas de ler e a de pôr e tirar:
//! as vizinhas forjam, sobem de nível, compram ou destroem o tesouro.

use super::encaixe::{Encaixe, feito, iguais, proximo};
use super::mensagem::{Carta, Ouvinte, Resposta, SEGUNDA_SENHA, pediu_senha};
use super::{Etapa, Vez};
use ruffle_core::{Argument, Player};
use std::time::Instant;

const LER_BOLSA: f64 = 196_644.0;
const LER_POSTOS: f64 = 261_640.0;
const MUDAR: f64 = 261_641.0;
const QUAIS: &[f64] = &[LER_BOLSA, LER_POSTOS, MUDAR];
/// `PROTO_GET_BAG_LIST_TYPE_BAOJU`.
const NA_BOLSA: [f64; 1] = [15.0];
const POR: f64 = 0.0;
const TIRAR: f64 = 1.0;
/// `ProtoIndependenceBaojuType`: o conjunto que a tela de formação usa, e o do menu, que só é lido para o relatório: não se
/// sabe se as lutas comuns usam um ou outro, nem se são o mesmo.
const DA_FORMACAO: f64 = 4.0;
const DO_MENU: f64 = 1.0;
const NIVEL: f64 = 68.0;
/// Um traço com estado até este ainda está fechado.
const FECHADO: f64 = 1.0;
/// Quatro de tirar e quatro de pôr, na ida e na volta.
const MUDANCAS_NO_MAXIMO: usize = 16;
const POSTO: [&str; 7] = [
    "ninjaSequence", "ninjaId", "index", "bagBaojuInfo.id", "bagBaojuInfo.sequence.low", "bagBaojuInfo.sequence.high", "bagBaojuInfo.level",
];
const TESOURO: [&str; 16] = [
    "sequence.low", "sequence.high", "quality", "level",
    "attr.hp", "attr.bodyAttack", "attr.bodyDefense", "attr.ninjaAttack", "attr.ninjaDefense",
    "specialityDataList.state", "specialityDataList.attr.hp", "specialityDataList.attr.bodyAttack", "specialityDataList.attr.bodyDefense",
    "specialityDataList.attr.ninjaAttack", "specialityDataList.attr.ninjaDefense", "specialityDataList.attr.speed",
];

#[derive(Clone, Debug, PartialEq)]
struct Tesouro {
    id: u64,
    /// Qualidade, nível e a soma do que dá, nesta ordem: é a do jogo, com um desempate.
    valor: [f64; 3],
}

impl Tesouro {
    fn ler(dados: &[Vec<f64>]) -> Option<Self> {
        let numero = |i: usize| dados[i].first().copied().unwrap_or(0.0);
        let id = numero_do(numero(0), numero(1));
        let mut soma = numero(4) / 2.0 + (5..9).map(numero).sum::<f64>();
        let estados = &dados[9];
        // Um traço sem atributos desencontraria as listas: aí nenhum conta.
        if dados[10..].iter().all(|lista| lista.len() == estados.len()) {
            for (i, _) in estados.iter().enumerate().filter(|(_, estado)| **estado > FECHADO) {
                soma += dados[10][i] / 2.0 + dados[11..].iter().map(|lista| lista[i]).sum::<f64>();
            }
        }
        (id > 0).then_some(Self { id, valor: [numero(2), numero(3), soma] })
    }
}

/// O número do tesouro tem 64 bits e o jogo o guarda em duas partes.
fn numero_do(baixo: f64, alto: f64) -> u64 {
    baixo as u64 | (alto as u64) << 32
}

/// Um lugar da formação: o número do ninja na conta, se há um, e o do lugar.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lugar {
    quem: u32,
    tem_ninja: bool,
    indice: u32,
}

/// Quem age primeiro fica com o melhor. Entre iguais, cada um fica com o seu.
fn escolher(tesouros: &[Tesouro], agora: &[Encaixe], lugares: &[Lugar], ordem: &[Vez]) -> Vec<Encaixe> {
    let mut livres = tesouros.to_vec();
    livres.sort_by(|a, b| {
        let valores = b.valor.iter().zip(&a.valor).map(|(b, a)| b.total_cmp(a));
        valores.fold(std::cmp::Ordering::Equal, std::cmp::Ordering::then).then(a.id.cmp(&b.id))
    });
    let mut alvo = Vec::new();
    for vez in ordem {
        let (Some(lugar), Some(melhor)) = (lugares.iter().find(|lugar| lugar.tem_ninja && lugar.quem == vez.quem), livres.first()) else { continue };
        let valor = melhor.valor;
        let dele = |tesouro: &Tesouro| agora.contains(&(lugar.quem, lugar.indice, tesouro.id));
        let i = livres.iter().take_while(|tesouro| tesouro.valor == valor).position(dele).unwrap_or(0);
        alvo.push((lugar.quem, lugar.indice, livres.remove(i).id));
    }
    let sobram = agora.iter().filter(|encaixe| {
        alvo.iter().all(|outro| outro.2 != encaixe.2 && (outro.0, outro.1) != (encaixe.0, encaixe.1))
    });
    let sobram: Vec<_> = sobram.copied().collect();
    alvo.extend(sobram);
    alvo
}

enum Fase {
    Comecar,
    Bolsa(Option<Carta>),
    Postos(Option<Carta>, Motivo),
    Mudando(Option<(Carta, (bool, Encaixe))>),
}

#[derive(Clone, Copy)]
enum Motivo {
    /// Só para o relatório, no começo e no fim.
    Espiar,
    Comecar,
    /// Uma resposta que se perdeu.
    Conferir((bool, Encaixe)),
    Terminar,
}

pub struct Tesouros {
    fase: Fase,
    ouvinte: Option<Ouvinte>,
    tesouros: Vec<Tesouro>,
    lugares: Vec<Lugar>,
    antes: Vec<Encaixe>,
    agora: Vec<Encaixe>,
    alvo: Vec<Encaixe>,
    mudancas: usize,
    voltando: Option<String>,
    /// O que dizer; falta só espiar o outro conjunto.
    fim: Option<Result<String, String>>,
}

impl Tesouros {
    pub fn novos() -> Self {
        let (antes, agora, alvo) = (Vec::new(), Vec::new(), Vec::new());
        let (tesouros, lugares) = (Vec::new(), Vec::new());
        Self { fase: Fase::Comecar, ouvinte: None, tesouros, lugares, antes, agora, alvo, mudancas: 0, voltando: None, fim: None }
    }

    fn sem_leitura(&self) -> String {
        if self.mudancas == 0 {
            "o jogo não mostrou os tesouros, e não mexi neles".into()
        } else {
            "o jogo parou de mostrar os tesouros no meio da troca: confira no jogo".into()
        }
    }

    fn recusada(&mut self, texto: &str) -> Option<Result<String, String>> {
        if self.voltando.is_some() {
            return Some(Err(format!("o jogo recusou um tesouro e também a volta ({texto}): confira os tesouros no jogo")));
        }
        if iguais(&self.agora, &self.antes) {
            return Some(Err(format!("o jogo recusou os tesouros, e eles estão como antes: {texto}")));
        }
        self.voltando = Some(format!("o jogo recusou os tesouros: {texto}"));
        self.alvo.clone_from(&self.antes);
        self.fase = Fase::Mudando(None);
        None
    }

    /// Os lugares e o que há neles.
    fn ler_postos(&mut self, player: &mut Player, carta: &Carta) -> Option<()> {
        let lidos = player.read_held(&carta.resposta, "formationBaojuInfo.ninjaBaojuList", &POSTO)?;
        (self.lugares, self.agora) = (Vec::new(), Vec::new());
        for dados in &lidos {
            let numero = |i: usize| dados[i].first().copied().unwrap_or(0.0);
            // O principal é o 0: quem diz que há alguém é o `ninjaId`.
            let lugar = Lugar { quem: numero(0) as i32 as u32, tem_ninja: numero(1) > 0.0, indice: numero(2) as u32 };
            self.lugares.push(lugar);
            let id = numero_do(numero(4), numero(5));
            if numero(3) > 0.0 && id > 0 {
                self.agora.push((lugar.quem, lugar.indice, id));
            }
        }
        Some(())
    }

    fn leu_postos(&mut self, motivo: Motivo, ordem: &[Vez]) -> Option<Result<String, String>> {
        match motivo {
            Motivo::Espiar => {
                tracing::warn!("Aplicar: tesouros do menu: {:?}", self.agora);
                self.fase = Fase::Postos(None, Motivo::Comecar);
                self.fim.take()
            }
            Motivo::Comecar => {
                tracing::warn!("Aplicar: tesouros {:?}, lugares {:?}, em uso {:?}", self.tesouros, self.lugares, self.agora);
                let ocupados: Vec<u32> = self.lugares.iter().filter(|lugar| lugar.tem_ninja).map(|lugar| lugar.quem).collect();
                let certos = ocupados.iter().all(|quem| ordem.iter().any(|vez| vez.quem == *quem));
                if !certos || (1..ocupados.len()).any(|i| ocupados[..i].contains(&ocupados[i])) {
                    return Some(Err("o jogo mostrou outros ninjas na tela dos tesouros, e não mexi neles".into()));
                }
                if ocupados.is_empty() {
                    return Some(Err("o jogo não mostrou lugar para os tesouros, e não mexi neles".into()));
                }
                self.antes.clone_from(&self.agora);
                self.alvo = escolher(&self.tesouros, &self.agora, &self.lugares, ordem);
                if iguais(&self.agora, &self.alvo) {
                    return Some(Ok("os tesouros já eram os melhores".into()));
                }
                self.fase = Fase::Mudando(None);
                None
            }
            Motivo::Conferir((por, encaixe)) => {
                if self.agora.contains(&encaixe) != por {
                    return self.recusada("sem resposta");
                }
                self.fase = Fase::Mudando(None);
                None
            }
            Motivo::Terminar => {
                self.fim = Some(match &self.voltando {
                    _ if !iguais(&self.agora, &self.alvo) => Err("troquei os tesouros e o jogo não confirmou todos: confira no jogo".into()),
                    Some(motivo) => Err(format!("{motivo}. Devolvi os que estavam")),
                    None => Ok("os tesouros da formação também, o melhor com quem age primeiro".into()),
                });
                self.fase = Fase::Postos(None, Motivo::Espiar);
                None
            }
        }
    }

    fn mudar(&self, player: &mut Player, (por, (quem, indice, qual)): (bool, Encaixe), agora: Instant) -> Option<Carta> {
        let partes = [Argument::Number(f64::from(qual as u32)), Argument::Number(f64::from((qual >> 32) as u32))];
        let numero = player.create("com.netease.protobuf::UInt64", &partes, &[])?;
        let lista = [Argument::Held(&numero)];
        let campos = [
            ("cmdId", Argument::Number(if por { POR } else { TIRAR })),
            ("ninjaSeq", Argument::Number(f64::from(quem as i32))),
            ("baojuSeqList", Argument::List(&lista)),
            ("independenceBaojuType", Argument::Number(DA_FORMACAO)),
            ("index", Argument::Number(f64::from(indice))),
        ];
        let pedido = ("serverProto.baoju::ProtoBaojuOperateRequest", &campos[..]);
        let resposta = ("serverProto.baoju::ProtoBaojuOperateResponse", "retInfo");
        self.ouvinte.as_ref()?.enviar(player, MUDAR, pedido, resposta, Argument::Null, agora)
    }

    fn passo(&mut self, player: &mut Player, agora: Instant, ordem: &[Vez]) -> Option<Result<String, String>> {
        match std::mem::replace(&mut self.fase, Fase::Mudando(None)) {
            Fase::Comecar => {
                let conta = player.read_list("base::ApplicationData", "singleton", &["openBaoju", "selfInfo.level"]).unwrap_or_default();
                let valor = |i: usize| conta.first().and_then(|dados| dados[i].first()).copied();
                let especial = player.read_list("base::PlayerKeyUtils", "selfIsSpecial()", &[""]);
                let especial = especial.and_then(|lido| lido.first()?[0].first().copied());
                match (valor(0), valor(1), especial) {
                    (Some(aberto), Some(nivel), Some(especial)) if aberto <= 0.0 || nivel < NIVEL || especial > 0.0 => {
                        return Some(Ok("os tesouros ainda não estão liberados na sua conta".into()));
                    }
                    (Some(_), Some(_), Some(_)) => {}
                    _ => return Some(Err(self.sem_leitura())),
                }
                self.ouvinte = Ouvinte::novo(player, QUAIS);
                if self.ouvinte.is_none() {
                    return Some(Err(self.sem_leitura()));
                }
                self.fase = Fase::Bolsa(None);
            }
            Fase::Bolsa(None) => {
                let campos = [("typeList", Argument::Numbers(&NA_BOLSA))];
                let pedido = ("serverProto.bag::ProtoGetBagListReq", &campos[..]);
                let resposta = ("serverProto.bag::ProtoGetBagListRsp", "ret");
                let carta = self.ouvinte.as_ref().and_then(|o| o.enviar(player, LER_BOLSA, pedido, resposta, Argument::Null, agora));
                if carta.is_none() {
                    return Some(Err(self.sem_leitura()));
                }
                self.fase = Fase::Bolsa(carta);
            }
            Fase::Bolsa(Some(carta)) => match carta.chegou(player, agora) {
                Resposta::Esperando => self.fase = Fase::Bolsa(Some(carta)),
                Resposta::Certo => {
                    let Some(lidos) = player.read_held(&carta.resposta, "bagInfo.baojuList", &TESOURO) else {
                        return Some(Err(self.sem_leitura()));
                    };
                    self.tesouros = lidos.iter().filter_map(|dados| Tesouro::ler(dados)).collect();
                    if self.tesouros.is_empty() {
                        return Some(Ok("você ainda não tem tesouros".into()));
                    }
                    self.fase = Fase::Postos(None, Motivo::Espiar);
                }
                _ => return Some(Err(self.sem_leitura())),
            },
            Fase::Postos(None, motivo) => {
                let conjunto = Argument::Number(if let Motivo::Espiar = motivo { DO_MENU } else { DA_FORMACAO });
                let campos = [("independenceBaojuType", conjunto)];
                let pedido = ("serverProto.baoju::ProtoBaojuOpenUIRequest", &campos[..]);
                let resposta = ("serverProto.baoju::ProtoBaojuOpenUIResponse", "retInfo");
                // A tela do jogo manda o conjunto junto, e espera que ele volte.
                let carta = self.ouvinte.as_ref().and_then(|o| o.enviar(player, LER_POSTOS, pedido, resposta, conjunto, agora));
                if carta.is_none() {
                    // No fim só faltava espiar: o que há a dizer já está decidido.
                    return self.fim.take().or_else(|| Some(Err(self.sem_leitura())));
                }
                self.fase = Fase::Postos(carta, motivo);
            }
            Fase::Postos(Some(carta), motivo) => match carta.chegou(player, agora) {
                Resposta::Esperando => self.fase = Fase::Postos(Some(carta), motivo),
                // Quem nunca abriu a tela dos tesouros ainda tem a apresentação deles, que dá um presente.
                Resposta::Certo if player.read_held(&carta.resposta, "", &["isNeedNewGuild"]).is_some_and(|lido| lido[0][0] == [1.0]) => {
                    return Some(Err("não mexi nos tesouros: abra os Treasured Tools uma vez no jogo e aplique de novo".into()));
                }
                Resposta::Certo if self.ler_postos(player, &carta).is_some() => return self.leu_postos(motivo, ordem),
                // O do menu não faz falta.
                _ if matches!(motivo, Motivo::Espiar) => {
                    self.fase = Fase::Postos(None, Motivo::Comecar);
                    return self.fim.take();
                }
                _ => return Some(Err(self.sem_leitura())),
            },
            Fase::Mudando(None) => {
                let Some(mudanca) = proximo(&self.agora, &self.alvo) else {
                    self.fase = Fase::Postos(None, Motivo::Terminar);
                    return None;
                };
                if self.mudancas >= MUDANCAS_NO_MAXIMO {
                    return Some(Err("parei nos tesouros: o jogo não fazia o que respondia. Confira no jogo".into()));
                }
                self.mudancas += 1;
                self.fase = match self.mudar(player, mudanca, agora) {
                    Some(carta) => Fase::Mudando(Some((carta, mudanca))),
                    None => Fase::Postos(None, Motivo::Conferir(mudanca)),
                };
            }
            Fase::Mudando(Some((carta, mudanca))) => match carta.chegou(player, agora) {
                Resposta::Esperando => self.fase = Fase::Mudando(Some((carta, mudanca))),
                Resposta::Certo => feito(&mut self.agora, mudanca),
                Resposta::Perdida => self.fase = Fase::Postos(None, Motivo::Conferir(mudanca)),
                Resposta::Recusado(SEGUNDA_SENHA, _) => return pediu_senha(self.nome()),
                Resposta::Recusado(codigo, texto) => {
                    tracing::warn!("Aplicar: tesouro {mudanca:?}: {codigo} {texto}");
                    return self.recusada(&texto);
                }
            },
        }
        None
    }
}

impl Etapa for Tesouros {
    fn nome(&self) -> &'static str {
        "os tesouros"
    }

    fn no_ar(&self) -> bool {
        self.mudancas > 0
    }

    fn andar(&mut self, player: &mut Player, agora: Instant, ordem: &[Vez]) -> Option<Result<String, String>> {
        self.passo(player, agora, ordem)
    }

    fn largar(&mut self, player: &mut Player) {
        if let Some(ouvinte) = self.ouvinte.take() {
            ouvinte.sair(player);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_melhor_vai_para_quem_age_primeiro() {
        let tesouro = |id: u64, qualidade: f64, nivel: f64| Tesouro { id, valor: [qualidade, nivel, 0.0] };
        let vez = |quem: u32| Vez { quem, id: 1, serie: None };
        let lugar = |quem: u32, tem_ninja: bool, indice: u32| Lugar { quem, tem_ninja, indice };
        let lugares = [lugar(3, true, 0), lugar(0, true, 1), lugar(5, true, 2), lugar(0, false, 3)];
        let tesouros = [tesouro(10, 2.0, 9.0), tesouro(11, 3.0, 1.0), tesouro(12, 2.0, 9.0)];
        let agora = [(3, 0, 11), (5, 2, 12)];
        let alvo = escolher(&tesouros, &agora, &lugares, &[vez(0), vez(5), vez(3)]);
        assert_eq!(alvo, [(0, 1, 11), (5, 2, 12), (3, 0, 10)]);
        assert!(iguais(&escolher(&tesouros, &alvo, &lugares, &[vez(0), vez(5), vez(3)]), &alvo));
        assert_eq!(numero_do(f64::from(u32::MAX), 2.0), 3 * (1 << 32) - 1);
        // Só o traço aberto conta.
        let mut dados = vec![vec![0.0]; 16];
        (dados[0], dados[4], dados[9], dados[11]) = (vec![7.0], vec![10.0], vec![1.0, 2.0], vec![100.0, 3.0]);
        for i in [10, 12, 13, 14, 15] {
            dados[i] = vec![0.0; 2];
        }
        assert_eq!(Tesouro::ler(&dados).unwrap(), Tesouro { id: 7, valor: [0.0, 0.0, 8.0] });
    }
}
