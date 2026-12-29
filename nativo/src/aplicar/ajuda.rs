//! Liga a ajuda ninja da comp, entre as que o jogador já liberou. O jogo guarda a escolha na página de talentos.

use super::mensagem::{Carta, Ouvinte, Resposta, SEGUNDA_SENHA, pediu_senha};
use super::talentos::{pagina_de_agora, pedir_a_pagina};
use super::{Etapa, Onde, PRAZO, Vez};
use crate::jogo::MODELO_DOS_TALENTOS;
use ruffle_core::{Argument, Player};
use std::time::Instant;

const MENSAGEM: f64 = 197_169.0;
/// O único comando conhecido desta mensagem: escolher.
const ESCOLHER: Argument = Argument::Number(1.0);

enum Fase {
    Pedir,
    Lendo(Instant),
    Enviada(Carta),
}

pub struct Ajuda {
    /// O número que o servidor usa, que não é o do ninja.
    qual: f64,
    fase: Fase,
    ouvinte: Option<Ouvinte>,
    enviada: bool,
}

impl Ajuda {
    pub fn nova(qual: u32) -> Self {
        Self { qual: f64::from(qual), fase: Fase::Pedir, ouvinte: None, enviada: false }
    }

    fn sem_ver(&self) -> Option<Result<String, String>> {
        Some(Err(if self.enviada {
            "o jogo não confirmou a ajuda ninja: confira no jogo".into()
        } else {
            "o jogo não mostrou a ajuda ninja, e não mexi nela".into()
        }))
    }

    /// A de hoje; 0 é nenhuma. Nada enquanto a página não chega.
    fn de_hoje(player: &mut Player) -> Option<f64> {
        let pagina = pagina_de_agora(player, Onde::Normal)?;
        let lidos = player.read_list(
            MODELO_DOS_TALENTOS,
            &format!("instance.talentDict.{pagina}"),
            &["isResponsed()", "page", "talentPageData.cohensionNinjaId"],
        )?;
        let valor = |i: usize| lidos.first().and_then(|dados| dados[i].first()).copied();
        (valor(0)? > 0.0 && valor(1) == Some(pagina)).then(|| valor(2)).flatten()
    }
}

impl Etapa for Ajuda {
    fn nome(&self) -> &'static str {
        "a ajuda ninja"
    }

    fn no_ar(&self) -> bool {
        self.enviada
    }

    fn andar(&mut self, player: &mut Player, agora: Instant, _: &[Vez]) -> Option<Result<String, String>> {
        match std::mem::replace(&mut self.fase, Fase::Pedir) {
            Fase::Pedir => {
                if !pedir_a_pagina(player, Onde::Normal) {
                    return self.sem_ver();
                }
                self.fase = Fase::Lendo(agora);
            }
            Fase::Lendo(desde) => match Self::de_hoje(player) {
                None if agora.duration_since(desde) < PRAZO => self.fase = Fase::Lendo(desde),
                None => return self.sem_ver(),
                Some(hoje) if hoje == self.qual => {
                    return Some(Ok(if self.enviada { "a ajuda ninja também" } else { "a ajuda ninja já era esta" }.into()));
                }
                Some(_) if self.enviada => return self.sem_ver(),
                Some(hoje) => {
                    tracing::warn!("Aplicar: ajuda ninja de {hoje} para {}", self.qual);
                    let campos = [("cmd", ESCOLHER), ("ninjaId", Argument::Number(self.qual)), ("ninjaSourceType", Argument::Number(1.0))];
                    let pedido = ("serverProto.ninjaCohesion::ProtoCohesionNinjaReq", &campos[..]);
                    let resposta = ("serverProto.inc::EmptyRspStruct", "ret");
                    self.ouvinte = Ouvinte::novo(player, &[MENSAGEM]);
                    let carta = self.ouvinte.as_ref().and_then(|o| o.enviar(player, MENSAGEM, pedido, resposta, Argument::Null, agora));
                    let Some(carta) = carta else {
                        return Some(Err("o jogo não aceitou o pedido da ajuda ninja, e não mexi nela".into()));
                    };
                    (self.fase, self.enviada) = (Fase::Enviada(carta), true);
                }
            },
            Fase::Enviada(carta) => match carta.chegou(player, agora) {
                Resposta::Esperando => self.fase = Fase::Enviada(carta),
                Resposta::Recusado(SEGUNDA_SENHA, _) => return pediu_senha(self.nome()),
                Resposta::Recusado(_, texto) => return Some(Err(format!("o jogo recusou a ajuda ninja: {texto}"))),
                // Lê a página de novo.
                Resposta::Certo | Resposta::Perdida => {}
            },
        }
        None
    }

    fn largar(&mut self, player: &mut Player) {
        if let Some(ouvinte) = self.ouvinte.take() {
            ouvinte.sair(player);
        }
    }
}
