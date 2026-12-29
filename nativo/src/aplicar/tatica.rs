//! Liga a tática da comp. Só usa as já aprendidas: aprender e subir de nível gastam pergaminhos.

use super::mensagem::{Carta, Ouvinte, Resposta, SEGUNDA_SENHA, pediu_senha};
use super::{Etapa, PRAZO, Vez};
use ruffle_core::{Argument, HeldObject, Player};
use std::time::Instant;

const VER: &str = "tactic.command::TacticQueryCommand";
/// Só existe depois que o jogo abre a tela de táticas uma vez; sem ele vai a mesma mensagem que ele mandaria.
const USAR: &str = "com.tencent.morefun.naruto.plugin.tactic.command::TacticUseCommand";
const MENSAGEM: f64 = 217_602.0;
/// Vem na mesma lista, mas não dá para escolher.
const DO_LOBO: f64 = 15.0;
/// O jogo desistiu de esperar: pode ter valido.
const SEM_RESPOSTA: f64 = 1.0;
/// `NinjaSourceType`: a formação normal.
const NORMAL: Argument = Argument::Number(1.0);

enum Fase {
    /// `true` é para conferir.
    Vendo(Option<(HeldObject, Instant)>, bool),
    Usando(HeldObject, Instant),
    Enviada(Carta),
}

pub struct Tatica {
    nome: String,
    fase: Fase,
    ouvinte: Option<Ouvinte>,
    enviada: bool,
    recusa: Option<String>,
}

impl Tatica {
    pub fn nova(nome: String) -> Self {
        Self { nome, fase: Fase::Vendo(None, false), ouvinte: None, enviada: false, recusa: None }
    }

    /// O índice, se já está em uso; nada se ela não está entre as aprendidas.
    fn achar(&self, player: &mut Player, pedido: &HeldObject) -> Option<(f64, bool)> {
        // O comando só guarda a lista se as duas metades dela chegaram; o erro de uma pode sumir na outra.
        let dados = player.read_held(pedido, "model.list", &["index", "level", "using"])?;
        let nomes = player.read_held_texts(pedido, "model.list.name")?;
        if dados.len() != nomes.len() {
            return None;
        }
        let numero = |dados: &[Vec<f64>], i: usize| dados[i].first().copied();
        let serve = |dados: &[Vec<f64>]| numero(dados, 0) != Some(DO_LOBO) && numero(dados, 1).unwrap_or(0.0) >= 1.0;
        let achada = dados.iter().zip(&nomes).find(|(dados, nome)| **nome == self.nome && serve(dados))?.0;
        Some((numero(achada, 0)?, numero(achada, 2).unwrap_or(0.0) > 0.0))
    }

    fn usar(&mut self, player: &mut Player, indice: f64, agora: Instant) -> Option<Fase> {
        if player.read_list(USAR, "", &[]).is_some() {
            return Some(Fase::Usando(player.create_and_call(USAR, &[Argument::Number(indice), NORMAL], "call")?, agora));
        }
        let ouvinte = self.ouvinte.insert(Ouvinte::novo(player, &[MENSAGEM])?);
        let campos = [("ninjaSourceType", NORMAL), ("tacticIdx", Argument::Number(indice))];
        let pedido = ("serverProto.tactic::ProtoSetCurrentTacticReq", &campos[..]);
        ouvinte.enviar(player, MENSAGEM, pedido, ("serverProto.tactic::ProtoSetCurrentTacticRsp", "ret"), Argument::Null, agora).map(Fase::Enviada)
    }

    fn passo(&mut self, player: &mut Player, agora: Instant) -> Option<Result<String, String>> {
        let sem_ver = || Some(Err("o jogo não mostrou as táticas, e não mexi nelas".to_owned()));
        match std::mem::replace(&mut self.fase, Fase::Vendo(None, true)) {
            Fase::Vendo(None, conferir) => {
                let Some(pedido) = player.create_and_call(VER, &[NORMAL], "call") else {
                    return if conferir { self.confira() } else { sem_ver() };
                };
                self.fase = Fase::Vendo(Some((pedido, agora)), conferir);
            }
            Fase::Vendo(Some((pedido, desde)), conferir) => match super::respondeu(player, &pedido) {
                None if agora.duration_since(desde) < PRAZO => self.fase = Fase::Vendo(Some((pedido, desde)), conferir),
                Some(true) => {
                    let achada = self.achar(player, &pedido);
                    tracing::warn!("Aplicar: tática {}: {achada:?}", self.nome);
                    return match (achada, conferir) {
                        (Some((_, true)), false) => Some(Ok("a tática já era esta".into())),
                        (Some((_, true)), true) => Some(Ok(format!("a tática {} também", self.nome))),
                        (_, true) => self.confira(),
                        (None, false) => Some(Err(format!("não achei a tática {} entre as suas, e não mexi nela", self.nome))),
                        (Some((indice, false)), false) => {
                            let Some(fase) = self.usar(player, indice, agora) else {
                                return Some(Err("o jogo não aceitou o pedido da tática, e não mexi nela".into()));
                            };
                            (self.fase, self.enviada) = (fase, true);
                            None
                        }
                    };
                }
                _ => return if conferir { self.confira() } else { sem_ver() },
            },
            Fase::Usando(pedido, desde) => {
                // Este comando não tem `errorCode`: só o `ecode` diz.
                let lido = player.read_held(&pedido, "", &["isFinish()", "ecode"]).unwrap_or_default();
                let valor = |i: usize| lido.first().and_then(|dados| dados[i].first()).copied().unwrap_or(0.0);
                if valor(0) <= 0.0 && agora.duration_since(desde) < PRAZO {
                    self.fase = Fase::Usando(pedido, desde);
                } else if valor(1) == SEGUNDA_SENHA {
                    return pediu_senha("a tática");
                } else if valor(1) != 0.0 && valor(1) != SEM_RESPOSTA {
                    self.recusa = Some(format!("erro {}", valor(1)));
                }
            }
            Fase::Enviada(carta) => match carta.chegou(player, agora) {
                Resposta::Esperando => self.fase = Fase::Enviada(carta),
                Resposta::Recusado(SEGUNDA_SENHA, _) => return pediu_senha("a tática"),
                Resposta::Recusado(_, texto) => self.recusa = Some(texto),
                Resposta::Certo | Resposta::Perdida => {}
            },
        }
        None
    }

    fn confira(&self) -> Option<Result<String, String>> {
        Some(Err(match &self.recusa {
            Some(motivo) => format!("o jogo recusou a tática {}: {motivo}", self.nome),
            None => format!("o jogo não confirmou a tática {}: confira no jogo", self.nome),
        }))
    }
}

impl Etapa for Tatica {
    fn nome(&self) -> &'static str {
        "a tática"
    }

    fn no_ar(&self) -> bool {
        self.enviada
    }

    fn andar(&mut self, player: &mut Player, agora: Instant, _: &[Vez]) -> Option<Result<String, String>> {
        self.passo(player, agora)
    }

    fn largar(&mut self, player: &mut Player) {
        if let Some(ouvinte) = self.ouvinte.take() {
            ouvinte.sair(player);
        }
    }
}
