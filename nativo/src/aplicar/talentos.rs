//! Troca os talentos e a invocação de uma página do jogo com a mesma mensagem que a tela de talentos manda. Vai tudo
//! de uma vez, então nunca fica pela metade: vale a página nova ou a de antes.

use super::mensagem::{SEGUNDA_SENHA, pediu_senha};
use super::{Etapa, Onde, PRAZO, Vez};
use crate::jogo::{MODELO_DOS_NINJAS, MODELO_DOS_TALENTOS};
use ruffle_core::{Argument, HeldObject, Player};
use std::time::{Duration, Instant};

/// `ProtocolCmdDef.MAJOR_SET_TALENT_PAGES`.
const MUDAR: f64 = 196_658.0;
/// O jogo também espera isto entre uma troca e outra.
const ENTRE_TROCAS: Duration = Duration::from_secs(2);
/// Do nível da conta: antes dele o jogo não deixa pôr a invocação que persegue.
const NIVEL_DA_INVOCACAO: f64 = 50.0;
const LINHAS: usize = 5;
const COLUNAS: usize = 4;
/// Cada invocação tem cinco habilidades, uma por classe, de cem em cem.
const HABILIDADE_DA_INVOCACAO: u32 = 20_000_611;
const INVOCACAO: u32 = 20_000_001;
const CLASSES: u32 = 5;

/// O número da invocação que tem esta habilidade, em qualquer classe, e a habilidade dela na `classe`, de 1 a 5.
fn invocacao(habilidade: u32, classe: u32) -> Option<(u32, u32)> {
    let depois = habilidade.checked_sub(HABILIDADE_DA_INVOCACAO).filter(|depois| *depois < 100 * CLASSES)?;
    let qual = depois % 100;
    let classe = classe.checked_sub(1).filter(|classe| *classe < CLASSES)?;
    Some((INVOCACAO + qual, HABILIDADE_DA_INVOCACAO + qual + 100 * classe))
}

/// O jogo pode mostrar a habilidade de outra classe, mas a invocação é a mesma.
fn mesma_invocacao(uma: u32, outra: u32) -> bool {
    let qual = |habilidade| invocacao(habilidade, 1);
    qual(uma).is_some() && qual(uma) == qual(outra)
}

/// Uma opção de uma linha: a habilidade, o nível que a libera e se é a escolhida.
type Opcao = (u32, f64, bool);

#[derive(Debug)]
struct Pagina {
    numero: f64,
    mascara: Option<f64>,
    /// A habilidade da invocação. O 0 não quer dizer que não há uma: às vezes o jogo deixa de ler.
    invocacao: u32,
    linhas: Vec<Vec<Opcao>>,
}

impl Pagina {
    fn escolhidos(&self) -> Vec<Option<usize>> {
        self.linhas.iter().map(|linha| linha.iter().position(|opcao| opcao.2)).collect()
    }

    /// A opção de cada linha para ficar com os talentos que se quer; nas outras linhas, a de hoje.
    fn com(&self, quer: &[u32], nivel: f64) -> Result<Vec<Option<usize>>, &'static str> {
        let mut escolhas = self.escolhidos();
        for id in quer {
            let achado = self.linhas.iter().enumerate().find_map(|(i, linha)| Some((i, linha.iter().position(|opcao| opcao.0 == *id)?)));
            let Some((linha, coluna)) = achado.filter(|_| *id > 0) else {
                return Err("um dos talentos não é da sua classe de agora");
            };
            if self.linhas[linha][coluna].1 > nivel {
                return Err("um dos talentos ainda não está liberado");
            }
            escolhas[linha] = Some(coluna);
        }
        Ok(escolhas)
    }
}

/// Pede a página ao servidor: o jogo só pede de novo o que está marcado como velho.
pub fn pedir_a_pagina(player: &mut Player, onde: Onde) -> bool {
    let mut chamar = |o_que: &str| player.read_list(MODELO_DOS_TALENTOS, &format!("instance.{o_que}"), &[]).is_some();
    chamar("markAllTalentNeedRsync()") && chamar(&format!("getTalentAndListen({},null,true)", onde.origem()))
}

/// O número da página que vale nesta formação.
pub fn pagina_de_agora(player: &mut Player, onde: Onde) -> Option<f64> {
    match onde {
        Onde::Apice(_) => Some(super::PAGINA_DO_APICE),
        Onde::Normal => player.read_list(MODELO_DOS_TALENTOS, "instance", &["currentTalentPage"])?.first()?[0].first().copied(),
    }
}

struct Envio {
    resposta: HeldObject,
    comando: HeldObject,
    escolhas: Vec<Option<usize>>,
    /// A habilidade que a invocação nova deve mostrar; nada se não mudou.
    invocacao: Option<u32>,
}

enum Fase {
    Pedir,
    Lendo(Instant),
    Enviando(Envio, Instant),
}

pub struct Troca {
    onde: Onde,
    talentos: Vec<u32>,
    invocacao: Option<u32>,
    fase: Fase,
    /// O que foi enviado e ainda falta conferir.
    enviado: Option<(Vec<Option<usize>>, Option<u32>)>,
    ultimo_envio: Option<Instant>,
    /// Por que a invocação ficou de fora.
    sem_a_invocacao: Option<String>,
}

impl Troca {
    pub fn nova(onde: Onde, talentos: Vec<u32>, invocacao: Option<u32>) -> Self {
        // Na página normal só vale a invocação que o jogador tem, e a comp usa a que já está lá.
        let invocacao = invocacao.filter(|_| onde != Onde::Normal);
        Self { onde, talentos, invocacao, fase: Fase::Pedir, enviado: None, ultimo_envio: None, sem_a_invocacao: None }
    }

    fn dar_um_passo(&mut self, player: &mut Player, agora: Instant) -> Option<Result<String, String>> {
        match std::mem::replace(&mut self.fase, Fase::Pedir) {
            Fase::Pedir => {
                if !pedir_a_pagina(player, self.onde) {
                    return Some(Err(self.sem_resposta()));
                }
                self.fase = Fase::Lendo(agora);
                None
            }
            Fase::Lendo(desde) => match self.ler(player) {
                Some(pagina) => self.leu(player, &pagina, agora),
                None if agora.duration_since(desde) < PRAZO => {
                    self.fase = Fase::Lendo(desde);
                    None
                }
                None => Some(Err(self.sem_resposta())),
            },
            Fase::Enviando(envio, desde) => {
                let valor = |lidos: Option<Vec<Vec<Vec<f64>>>>| lidos?.first()?[0].first().copied();
                let codigo = valor(player.read_held(&envio.resposta, "ret", &["code"]));
                let acabou = valor(player.read_held(&envio.comando, "", &["isFinish()"])) == Some(1.0);
                // Numa recusa o comando nunca acaba: só o código da resposta diz.
                if let Some(codigo) = codigo.filter(|codigo| *codigo != 0.0) {
                    return self.recusou(player, &envio, codigo);
                }
                if !acabou && codigo.is_none() && agora.duration_since(desde) < PRAZO {
                    self.fase = Fase::Enviando(envio, desde);
                    return None;
                }
                // Sem resposta pode ter valido: em vez de repetir, lê como ficou.
                self.enviado = Some((envio.escolhas, envio.invocacao));
                None
            }
        }
    }

    fn sem_resposta(&self) -> String {
        if self.enviado.is_some() {
            "o jogo não confirmou os talentos: confira no jogo".into()
        } else {
            "o jogo não mostrou os talentos, e não mexi neles".into()
        }
    }

    /// A página de agora; nada enquanto o servidor não a manda.
    fn ler(&self, player: &mut Player) -> Option<Pagina> {
        let numero = pagina_de_agora(player, self.onde)?;
        let dados = player.read_list(
            MODELO_DOS_TALENTOS,
            &format!("instance.talentDict.{numero}"),
            &["isResponsed()", "page", "talentPageData.index", "talentPageData.chosenMaskRole", "beast"],
        )?;
        let valor = |i: usize| dados.first().and_then(|dados: &Vec<Vec<f64>>| dados[i].first()).copied();
        // O número que vai na mensagem é o da página: com outro, trocaria os talentos de outro modo de jogo.
        if valor(0)? <= 0.0 || valor(1) != Some(numero) || valor(2) != Some(numero) {
            return None;
        }
        let mut opcoes = Vec::new();
        for grupo in ["specialGroupData", "normalGroupData", "skillGroupDatas"] {
            let lista = format!("instance.talentDict.{numero}.talentPageData.{grupo}.skillDatas");
            let lidas = player.read_list(MODELO_DOS_TALENTOS, &lista, &["id", "unlockLevel", "selected"])?;
            if lidas.len() != if grupo == "skillGroupDatas" { COLUNAS * (LINHAS - 2) } else { COLUNAS } {
                return None;
            }
            opcoes.extend(lidas.iter().map(|dados| {
                let valor = |i: usize| dados[i].first().copied().unwrap_or(0.0);
                (valor(0) as u32, valor(1), valor(2) > 0.0)
            }));
        }
        let linhas = opcoes.chunks(COLUNAS).map(<[Opcao]>::to_vec).collect();
        Some(Pagina { numero, mascara: valor(3), invocacao: valor(4).unwrap_or(0.0) as u32, linhas })
    }

    fn leu(&mut self, player: &mut Player, pagina: &Pagina, agora: Instant) -> Option<Result<String, String>> {
        if let Some((escolhas, invocacao)) = self.enviado.take() {
            tracing::warn!("Aplicar: talentos {escolhas:?} e invocação {invocacao:?}, ficou {:?} e {}", pagina.escolhidos(), pagina.invocacao);
            if pagina.escolhidos() != escolhas {
                return Some(Err("o jogo não trocou os talentos: confira no jogo".into()));
            }
            return Some(match (&self.sem_a_invocacao, invocacao) {
                (Some(motivo), _) => Ok(format!("os talentos também; a invocação não: {motivo}")),
                (None, None) => Ok("os talentos também".into()),
                (None, Some(certa)) if mesma_invocacao(certa, pagina.invocacao) => Ok("os talentos e a invocação também".into()),
                (None, Some(_)) if pagina.invocacao == 0 => Ok("os talentos também; confira a invocação, que o jogo não mostrou".into()),
                (None, Some(_)) => Ok("os talentos também; a invocação o jogo não trocou".into()),
            });
        }
        let conta = player.read_list(MODELO_DOS_NINJAS, "singleton.selfInfo", &["level", "professions"]).unwrap_or_default();
        let conta = conta.first().and_then(|dados| Some((*dados[0].first()?, *dados[1].first()?)));
        let Some((nivel, classe)) = conta else {
            return Some(Err("o jogo não mostrou o seu nível, e não mexi nos talentos".into()));
        };
        let escolhas = match pagina.com(&self.talentos, nivel) {
            Ok(escolhas) => escolhas,
            Err(motivo) => return Some(Err(format!("não mexi nos talentos: {motivo}. Monte a comp de novo"))),
        };
        let mut nova = None;
        if let Some(habilidade) = self.invocacao {
            match invocacao(habilidade, classe as u32) {
                _ if nivel < NIVEL_DA_INVOCACAO => self.sem_a_invocacao = Some("libera no nível 50".into()),
                None => self.sem_a_invocacao = Some("não sei qual é".into()),
                Some((_, certa)) if mesma_invocacao(certa, pagina.invocacao) => {}
                Some(achada) => nova = Some(achada),
            }
        }
        if escolhas == pagina.escolhidos() && nova.is_none() {
            return Some(Ok(match &self.sem_a_invocacao {
                Some(motivo) => format!("os talentos já eram estes; a invocação não mudou: {motivo}"),
                None if self.invocacao.is_some() => "os talentos e a invocação já eram estes".into(),
                None => "os talentos já eram estes".into(),
            }));
        }
        if self.ultimo_envio.is_some_and(|quando| agora.duration_since(quando) < ENTRE_TROCAS) {
            self.fase = Fase::Lendo(agora);
            return None;
        }
        self.ultimo_envio = Some(agora);
        let Some((resposta, comando)) = enviar(player, pagina, &escolhas, nova.map(|(numero, _)| numero)) else {
            return Some(Err("o jogo não aceitou o pedido dos talentos, e não mexi neles".into()));
        };
        tracing::warn!("Aplicar: talentos de {:?} para {escolhas:?}, invocação de {} para {nova:?}", pagina.escolhidos(), pagina.invocacao);
        let invocacao = nova.map(|(_, habilidade)| habilidade);
        self.fase = Fase::Enviando(Envio { resposta, comando, escolhas, invocacao }, agora);
        None
    }

    fn recusou(&mut self, player: &mut Player, envio: &Envio, codigo: f64) -> Option<Result<String, String>> {
        let texto = player.read_held_texts(&envio.resposta, "ret.msg").unwrap_or_default();
        let texto = texto.into_iter().next().filter(|texto| !texto.is_empty()).unwrap_or_else(|| format!("erro {codigo}"));
        tracing::warn!("Aplicar: talentos recusados, {codigo}: {texto}");
        if codigo == SEGUNDA_SENHA {
            return pediu_senha("os talentos");
        }
        // Uma recusa vale para a mensagem toda: talvez só a invocação não possa.
        if envio.invocacao.is_some() {
            self.invocacao = None;
            self.sem_a_invocacao = Some(texto);
            return None;
        }
        Some(Err(format!("o jogo recusou os talentos: {texto}")))
    }
}

impl Etapa for Troca {
    fn nome(&self) -> &'static str {
        "os talentos"
    }

    fn andar(&mut self, player: &mut Player, agora: Instant, _: &[Vez]) -> Option<Result<String, String>> {
        self.dar_um_passo(player, agora)
    }

    fn no_ar(&self) -> bool {
        self.enviado.is_some() || matches!(self.fase, Fase::Enviando(..))
    }
}

/// Monta a mensagem como a tela de talentos do jogo e a envia. Nada do que o jogo mostra muda antes da resposta.
fn enviar(player: &mut Player, pagina: &Pagina, escolhas: &[Option<usize>], invocacao: Option<u32>) -> Option<(HeldObject, HeldObject)> {
    let numero = |valor: usize| Argument::Number(valor as f64);
    // O comando só acompanha a mensagem: sem ele o jogo dá erro ao receber a resposta.
    let dados = [("pageIndex", Argument::Number(pagina.numero)), ("pages", Argument::List(&[]))];
    let dados = player.create("majorRole.datas::TalentData", &[], &dados)?;
    let comando = "com.tencent.morefun.naruto.plugin.majorRole.commands::RequestSetTalentCommand";
    let comando = player.create(comando, &[Argument::Held(&dados)], &[])?;

    let mut grupos = Vec::new();
    for (i, escolha) in escolhas[2..].iter().enumerate() {
        if let Some(escolha) = escolha {
            let campos = [("groupIndex", numero(i)), ("skillIndex", numero(*escolha))];
            grupos.push(player.create("serverProto.talent::ProtoSetTalentGroup", &[], &campos)?);
        }
    }
    let grupos: Vec<_> = grupos.iter().map(Argument::Held).collect();
    let nome = player.read_texts(MODELO_DOS_TALENTOS, &format!("instance.talentDict.{}.talentPageData.name", pagina.numero))?;
    let mut campos = vec![("pageIndex", Argument::Number(pagina.numero)), ("talentGroups", Argument::List(&grupos))];
    campos.extend(nome.first().map(|nome| ("pageName", Argument::Text(nome))));
    campos.extend(pagina.mascara.map(|mascara| ("chosenMaskRole", Argument::Number(mascara))));
    campos.extend(escolhas[0].map(|escolha| ("awakenSkillIndex", numero(escolha))));
    campos.extend(escolhas[1].map(|escolha| ("commonSkillIndex", numero(escolha))));
    campos.extend(invocacao.map(|qual| ("chaseSummonMonsterId", Argument::Number(f64::from(qual)))));
    let nova = player.create("serverProto.talent::ProtoSetTalentPage", &[], &campos)?;
    let paginas = [Argument::Held(&nova)];
    let pedido = player.create("serverProto.talent::ProtoSetTalentRequest", &[], &[("talentPages", Argument::List(&paginas))])?;
    let resposta = player.create("serverProto.talent::ProtoSetTalentResponse", &[], &[])?;
    // Os dois últimos são os que o jogo usa quando não diz nada: qualquer conexão.
    let mensagem = [Argument::Number(MUDAR), Argument::Held(&pedido), Argument::Held(&resposta), Argument::Held(&comando), Argument::Bool(true), Argument::Number(0.0)];
    player.call_at("base::ProtocalUtil", "instance", "sendMessage", &mensagem).then_some((resposta, comando))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_invocacao_vale_na_forma_de_qualquer_classe() {
        // Pedida na classe 3, o jogo mostrou a mesma na classe 5.
        assert!(super::mesma_invocacao(20_000_822, 20_001_022));
        assert!(!super::mesma_invocacao(20_000_822, 20_001_050));
        assert!(!super::mesma_invocacao(20_000_822, 0));
    }
}
