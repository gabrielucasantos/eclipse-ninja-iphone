//! As mensagens que não têm um comando do jogo pronto. Sem alguém ouvindo a resposta, o jogo deixa a tela de espera aberta
//! até o fim da sessão: por isso um ouvinte vazio entra antes e sai depois.

use super::PRAZO;
use ruffle_core::{Argument, HeldObject, Player};
use std::time::Instant;

const ENVIO: &str = "base::ProtocalUtil";
const SERVIDOR: &str = "instance.#_gameServer";
/// O servidor pede a segunda senha, e o jogo já abre a janela dela.
pub const SEGUNDA_SENHA: f64 = -15.0;
/// O começo do que dizer aí. Quem lê isto para tudo: cada pedido novo abriria a janela outra vez.
pub const PEDIU_SENHA: &str = "o jogo pediu a segunda senha";

pub fn pediu_senha(para: &str) -> Option<Result<String, String>> {
    Some(Err(format!("{PEDIU_SENHA} para {para}: digite no jogo e aplique de novo")))
}

/// Quem ouve as respostas das mensagens de números `quais`.
pub struct Ouvinte {
    quais: &'static [f64],
    vazio: HeldObject,
    /// As que o jogo já não ouvia.
    minhas: Vec<f64>,
}

fn ouvindo(player: &mut Player, qual: f64) -> usize {
    player.read_list(ENVIO, &format!("{SERVIDOR}.#m_callBackProtocolMap.{qual}"), &["priority"]).map_or(0, |lista| lista.len())
}

/// Se a tela do jogo que usa estas mensagens está aberta: ela também receberia as respostas.
pub fn tela_aberta(player: &mut Player, quais: &[f64]) -> bool {
    quais.iter().any(|qual| ouvindo(player, *qual) > 0)
}

impl Ouvinte {
    /// Nada se não deu para preparar: aí não se pode enviar.
    pub fn novo(player: &mut Player, quais: &'static [f64]) -> Option<Self> {
        let vazio = player.create("Function", &[], &[])?;
        let mut ouvinte = Self { quais, vazio, minhas: Vec::new() };
        for qual in quais {
            // Se o jogo já ouve, ele mesmo cuida da resposta.
            if ouvindo(player, *qual) > 0 {
                continue;
            }
            ouvinte.minhas.push(*qual);
            let ocupa = [Argument::Number(*qual), Argument::Bool(true), Argument::Bool(false)];
            let ouve = [Argument::Number(*qual), Argument::Held(&ouvinte.vazio), Argument::Number(0.0)];
            let pronto = player.call_at(ENVIO, SERVIDOR, "registerBusy", &ocupa) && player.call_at(ENVIO, SERVIDOR, "addProtocolListener", &ouve);
            if !pronto || ouvindo(player, *qual) != 1 {
                tracing::warn!("Aplicar: não deu para ouvir a mensagem {qual}");
                ouvinte.sair(player);
                return None;
            }
        }
        Some(ouvinte)
    }

    pub fn sair(self, player: &mut Player) {
        for qual in &self.minhas {
            player.call_at(ENVIO, SERVIDOR, "removeProtocolListener", &[Argument::Number(*qual), Argument::Held(&self.vazio)]);
        }
    }

    /// Envia uma das mensagens. `codigo` é onde a resposta diz se deu certo.
    #[expect(clippy::too_many_arguments)]
    pub fn enviar(
        &self,
        player: &mut Player,
        qual: f64,
        (pedido, campos): (&str, &[(&str, Argument)]),
        (resposta, codigo): (&str, &'static str),
        // O que volta junto com a resposta, para quem do jogo estiver ouvindo.
        dados: Argument,
        agora: Instant,
    ) -> Option<Carta> {
        debug_assert!(self.quais.contains(&qual));
        let pedido = player.create(pedido, &[], campos)?;
        let resposta = player.create(resposta, &[], &[])?;
        // Os dois últimos são os que o jogo usa.
        let mensagem = [
            Argument::Number(qual), Argument::Held(&pedido), Argument::Held(&resposta), dados, Argument::Bool(true),
            Argument::Number(0.0),
        ];
        player.call_at(ENVIO, "instance", "sendMessage", &mensagem).then_some(Carta { resposta, codigo, desde: agora })
    }
}

/// Uma mensagem enviada, à espera da resposta.
pub struct Carta {
    pub resposta: HeldObject,
    codigo: &'static str,
    desde: Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Resposta {
    Esperando,
    Certo,
    /// O código e o que o jogo disse.
    Recusado(f64, String),
    /// Pode ter valido: ler de novo, e não repetir.
    Perdida,
}

impl Carta {
    pub fn chegou(&self, player: &mut Player, agora: Instant) -> Resposta {
        let codigo = player.read_held(&self.resposta, self.codigo, &["code"]);
        match codigo.and_then(|lidos| lidos.first()?[0].first().copied()) {
            Some(0.0) => Resposta::Certo,
            Some(codigo) => {
                let texto = player.read_held_texts(&self.resposta, &format!("{}.msg", self.codigo)).unwrap_or_default();
                let texto = texto.into_iter().next().filter(|texto| !texto.is_empty() && texto != "null");
                Resposta::Recusado(codigo, texto.unwrap_or_else(|| format!("erro {codigo}")))
            }
            None if agora.duration_since(self.desde) < PRAZO => Resposta::Esperando,
            None => Resposta::Perdida,
        }
    }
}
