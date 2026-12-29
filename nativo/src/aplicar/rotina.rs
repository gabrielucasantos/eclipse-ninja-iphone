//! A rotina diária: o que o modo offline do próprio jogo faz, com as mesmas mensagens e na mesma ordem dele, sem ligá-lo e só
//! quando o jogador toca. Nada aqui custa, menos os presentes, que só entram se ele marcar. As mensagens vizinhas compram:
//! `ReqeustBuyBathTimesCommand`, a de renovar a loja (260872) e a de flores (199429).

use super::mensagem::{Carta, Ouvinte, Resposta, SEGUNDA_SENHA, pediu_senha};
use super::{Etapa, PRAZO, Vez};
use ruffle_core::{Argument, HeldObject, Player};
use std::time::{Duration, Instant};

const CONTA: &str = "base::ApplicationData";
const TELAS: &str = "com.tencent.morefun.naruto.plugin.ui.box::BoxManager";
const FONTES: &str = "getBoxByName('SpringBathPanel')";
/// `ProtoHudType`: o que a conta já liberou.
const HUD_DA_CASA: u32 = 26;
const HUD_DA_ATIVIDADE: u32 = 121;

const VER_MISSOES: f64 = 199_425.0;
const ENVIAR_AMIGO: f64 = 199_426.0;
const RECEBER_MISSAO: f64 = 199_427.0;
const RECEBER_DE_AMIGOS: f64 = 199_433.0;
const REGAR_AMIGO: f64 = 199_440.0;
const REGAR_DE_VOLTA: f64 = 199_441.0;
const VER_AJUDAS: f64 = 199_443.0;
const VER_ARVORE: f64 = 199_445.0;
const REGAR: f64 = 199_446.0;
const COLHER: f64 = 199_447.0;
const VER_AMIGOS: f64 = 199_450.0;
const VER_ATIVIDADE: f64 = 251_138.0;
const VER_LOJA: f64 = 260_870.0;
const COMPRAR: f64 = 260_871.0;
const SAUDAR: f64 = 260_873.0;
const RECEBER_ATIVIDADE: f64 = 261_921.0;
/// As que não mudam nada na conta.
const SO_DE_LER: [f64; 6] = [VER_MISSOES, VER_AJUDAS, VER_ARVORE, VER_AMIGOS, VER_ATIVIDADE, VER_LOJA];

const MOEDAS: f64 = 11_000_001.0;
const CUPONS: f64 = 11_100_002.0;
/// Muito acima de um dia normal: só para não repetir sem fim se o jogo mudar.
const PEDIDOS_NO_MAXIMO: usize = 60;
const RECUSAS_NO_MAXIMO: usize = 3;
const PARA_CHEGAR: Duration = Duration::from_secs(40);

/// Os itens marcados, separados por vírgula. A atividade fica no fim porque os outros dão pontos para ela.
pub fn etapas(marcados: &str) -> Vec<Box<dyn Etapa>> {
    let marcado = |item: &str| marcados.split(',').any(|outro| outro == item);
    let mut etapas: Vec<Box<dyn Etapa>> = Vec::new();
    if marcado("saudar") {
        etapas.push(Box::new(Roda::nova(Saudar)));
    }
    if marcado("missoes") {
        etapas.push(Box::new(Roda::nova(Missoes::default())));
    }
    if marcado("arvore") {
        etapas.push(Box::new(Roda::nova(Arvore::default())));
    }
    if marcado("presentes") {
        etapas.push(Box::new(Roda::nova(Presentes::default())));
    }
    if marcado("fontes") {
        etapas.push(Box::new(Fontes::default()));
    }
    if !etapas.is_empty() {
        etapas.insert(0, Box::new(Casa(None)));
    }
    if marcado("atividade") {
        etapas.push(Box::new(Roda::nova(Atividade::default())));
    }
    etapas
}

fn numeros(player: &mut Player, classe: &str, onde: &str, campos: &[&str]) -> Vec<Vec<f64>> {
    achatar(player.read_list(classe, onde, campos))
}

/// O primeiro número de cada campo; o que falta é 0, como nas mensagens do jogo.
fn achatar(lidos: Option<Vec<Vec<Vec<f64>>>>) -> Vec<Vec<f64>> {
    let lidos = lidos.unwrap_or_default().into_iter();
    lidos.map(|dados| dados.iter().map(|valor| valor.first().copied().unwrap_or(0.0)).collect()).collect()
}

fn liberado(player: &mut Player, qual: u32) -> Option<bool> {
    Some(numeros(player, "hud.utils::HudUtils", "", &[&format!("isHudOpened({qual})")]).first()?[0] > 0.0)
}

fn em_casa(player: &mut Player) -> bool {
    let cena = numeros(player, CONTA, "singleton.globelInfo", &["sceneId", "sceneToId"]);
    let Some([aqui, indo]) = cena.first().map(|cena| [cena[0], cena[1]]) else { return false };
    // Enquanto os dois diferem, a troca de cena ainda não acabou.
    aqui > 0.0 && aqui == indo && numeros(player, "world::SceneConfig", "", &[&format!("isHomeScene({aqui})")]).first().is_some_and(|sim| sim[0] > 0.0)
}

/// Quem é o jogador para o servidor: `uin`, `roleId` e `svrId`.
type Chave = [f64; 3];

#[derive(Clone, Debug, PartialEq)]
struct Amigo {
    chave: Chave,
    nome: String,
    /// Quantas moedas a mais ele rende numa missão.
    rende: f64,
    nivel: f64,
    da_para_regar: bool,
}

fn ler_amigos(player: &mut Player, resposta: &HeldObject) -> Option<Vec<Amigo>> {
    let campos = ["friendKey.uin", "friendKey.roleId", "friendKey.svrId", "friendLevelCoin", "roleLevelCoin", "friendLvl", "canWatering"];
    let lidos = achatar(player.read_held(resposta, "friendList", &campos));
    let nomes = player.read_held_texts(resposta, "friendList.friendName")?;
    // Um amigo sem nome desencontraria as listas.
    (nomes.len() == lidos.len()).then(|| {
        let amigo = |(dados, nome): (Vec<f64>, String)| Amigo {
            chave: [dados[0], dados[1], dados[2]],
            nome,
            rende: dados[3] + dados[4],
            nivel: dados[5],
            da_para_regar: dados[6] == 1.0,
        };
        lidos.into_iter().zip(nomes).map(amigo).collect()
    })
}

enum Pedido {
    /// O número, a classe e os campos do pedido, a classe da resposta e onde ela diz se deu certo.
    Mensagem(f64, &'static str, Vec<(&'static str, f64)>, &'static str, &'static str),
    Atividade,
    Missao(usize, Amigo),
    Regar(Chave),
}

impl Pedido {
    fn vazio(qual: f64, resposta: &'static str) -> Self {
        Self::Mensagem(qual, "serverProto.inc::EmptyMessage", Vec::new(), resposta, "ret")
    }

    fn qual(&self) -> f64 {
        match self {
            Self::Mensagem(qual, ..) => *qual,
            Self::Atividade => VER_ATIVIDADE,
            Self::Missao(..) => ENVIAR_AMIGO,
            Self::Regar(_) => REGAR_AMIGO,
        }
    }
}

enum Passo {
    Pedir(Pedido),
    Fim(Result<String, String>),
}

fn certo(texto: impl Into<String>) -> Passo {
    Passo::Fim(Ok(texto.into()))
}

fn errado(texto: impl Into<String>) -> Passo {
    Passo::Fim(Err(texto.into()))
}

/// Uma parte da rotina feita só de pedidos e respostas.
trait Tarefa {
    const NOME: &'static str;
    const QUAIS: &'static [f64];
    /// Se só se faz de dentro da casa.
    const NA_CASA: bool = true;
    fn comecar(&mut self, player: &mut Player) -> Passo;
    /// A `resposta` é a mensagem ou, nos pedidos feitos por um comando do jogo, o comando.
    fn chegou(&mut self, player: &mut Player, qual: f64, resposta: &HeldObject) -> Passo;
    fn recusou(&mut self, _: f64, texto: &str) -> Passo {
        errado(format!("o jogo recusou: {texto}"))
    }
    fn pode_gastar(&self) -> f64 {
        0.0
    }
}

enum Espera {
    Carta(Carta),
    Comando(HeldObject, Instant),
}

struct Roda<T> {
    tarefa: T,
    ouvinte: Option<Ouvinte>,
    /// O que enviar no próximo passo.
    pedido: Option<Pedido>,
    espera: Option<(f64, Espera)>,
    pedidos: usize,
    comecou: bool,
}

impl<T: Tarefa> Roda<T> {
    fn nova(tarefa: T) -> Self {
        Self { tarefa, ouvinte: None, pedido: None, espera: None, pedidos: 0, comecou: false }
    }

    fn enviar(&self, player: &mut Player, pedido: &Pedido, agora: Instant) -> Option<Espera> {
        let chave = |player: &mut Player, chave: &Chave| {
            let campos = [("uin", chave[0]), ("roleId", chave[1]), ("svrId", chave[2])];
            player.create("serverProto.inc::ProtoPlayerKey", &[], &campos.map(|(nome, valor)| (nome, Argument::Number(valor))))
        };
        let comando = match pedido {
            Pedido::Mensagem(qual, classe, campos, resposta, codigo) => {
                let campos: Vec<_> = campos.iter().map(|(nome, valor)| (*nome, Argument::Number(*valor))).collect();
                let carta = self.ouvinte.as_ref()?.enviar(player, *qual, (classe, &campos), (resposta, codigo), Argument::Null, agora)?;
                return Some(Espera::Carta(carta));
            }
            // Os três levam mais do que os números daqui, e o comando do jogo sabe pôr: o último valor que o servidor mandou.
            Pedido::Atividade => player.create("hud.command::RequestActivityHubItemDataCommand", &[], &[])?,
            Pedido::Missao(indice, amigo) => {
                let quem = chave(player, &amigo.chave)?;
                let partes = [Argument::Number(*indice as f64), Argument::Text(&amigo.nome), Argument::Held(&quem)];
                player.create("com.tencent.morefun.naruto.plugin.home.command::RequestDispatchFriendCommand", &partes, &[])?
            }
            Pedido::Regar(quem) => {
                let quem = chave(player, quem)?;
                let campos = [("friend_id", Argument::Held(&quem))];
                player.create("com.tencent.morefun.naruto.plugin.home.command::HelpWaterWishTreeProtoCommand", &[], &campos)?
            }
        };
        player.read_held(&comando, "", &["call()"])?;
        Some(Espera::Comando(comando, agora))
    }

    /// O que veio, e nada enquanto não vem.
    fn resposta(player: &mut Player, qual: f64, espera: &Espera, agora: Instant) -> Resposta {
        match espera {
            Espera::Carta(carta) => carta.chegou(player, agora),
            Espera::Comando(comando, desde) => {
                let codigo = if qual == REGAR_AMIGO { "status" } else { "ecode" };
                let lido = achatar(player.read_held(comando, "", &["isFinish()", "ecode", codigo]));
                match lido.first().map(|dados| (dados[0] > 0.0, dados[1], dados[2])) {
                    Some((true, 0.0, 0.0)) => Resposta::Certo,
                    // O jogo desiste de esperar com o erro 1.
                    Some((true, 1.0, _)) => Resposta::Perdida,
                    Some((true, erro, codigo)) => {
                        let codigo = if erro == 0.0 { codigo } else { erro };
                        Resposta::Recusado(codigo, format!("erro {codigo}"))
                    }
                    _ if agora.duration_since(*desde) < PRAZO => Resposta::Esperando,
                    _ => Resposta::Perdida,
                }
            }
        }
    }

    fn seguir(&mut self, passo: Passo) -> Option<Result<String, String>> {
        match passo {
            Passo::Fim(fim) => Some(fim),
            Passo::Pedir(pedido) => {
                self.pedido = Some(pedido);
                None
            }
        }
    }
}

impl<T: Tarefa> Etapa for Roda<T> {
    fn nome(&self) -> &'static str {
        T::NOME
    }

    fn andar(&mut self, player: &mut Player, agora: Instant, _: &[Vez]) -> Option<Result<String, String>> {
        if let Some((qual, espera)) = self.espera.take() {
            let passo = match Self::resposta(player, qual, &espera, agora) {
                Resposta::Esperando => {
                    self.espera = Some((qual, espera));
                    return None;
                }
                Resposta::Certo => {
                    let (Espera::Carta(Carta { resposta, .. }) | Espera::Comando(resposta, _)) = &espera;
                    self.tarefa.chegou(player, qual, resposta)
                }
                Resposta::Recusado(SEGUNDA_SENHA, _) => return pediu_senha(T::NOME),
                Resposta::Recusado(codigo, texto) => {
                    tracing::warn!("Rotina: {} recusou {qual}, {codigo}: {texto}", T::NOME);
                    self.tarefa.recusou(qual, &texto)
                }
                Resposta::Perdida => errado("o jogo não respondeu: confira no jogo"),
            };
            return self.seguir(passo);
        }
        if T::NA_CASA && !em_casa(player) {
            return Some(Err("você não está na sua casa".into()));
        }
        if !std::mem::replace(&mut self.comecou, true) {
            let passo = self.tarefa.comecar(player);
            return self.seguir(passo);
        }
        let pedido = self.pedido.take()?;
        self.pedidos += 1;
        if self.pedidos > PEDIDOS_NO_MAXIMO {
            return Some(Err("parei: eram pedidos demais para um dia. Me mande o relatório".into()));
        }
        if self.ouvinte.is_none() {
            self.ouvinte = Ouvinte::novo(player, T::QUAIS);
        }
        let Some(espera) = self.enviar(player, &pedido, agora) else {
            return Some(Err("o jogo não aceitou o pedido".into()));
        };
        self.espera = Some((pedido.qual(), espera));
        None
    }

    fn no_ar(&self) -> bool {
        self.espera.as_ref().is_some_and(|(qual, _)| !SO_DE_LER.contains(qual))
    }

    fn largar(&mut self, player: &mut Player) {
        if let Some(ouvinte) = self.ouvinte.take() {
            ouvinte.sair(player);
        }
    }

    fn pode_gastar(&self) -> f64 {
        self.tarefa.pode_gastar()
    }
}

/// A ida para casa, pelo mesmo link que o jogo usa.
struct Casa(Option<Instant>);

impl Etapa for Casa {
    fn nome(&self) -> &'static str {
        "a ida para casa"
    }

    fn andar(&mut self, player: &mut Player, agora: Instant, _: &[Vez]) -> Option<Result<String, String>> {
        // Os ninjas que visitam a casa chegam depois da cena.
        if em_casa(player) && !numeros(player, CONTA, "singleton.getModel('home').ninjaData", &[""]).is_empty() {
            return Some(Ok("você está em casa".into()));
        }
        let Some(desde) = self.0 else {
            match liberado(player, HUD_DA_CASA) {
                Some(true) => {}
                Some(false) => return Some(Err("a casa ainda não está liberada na sua conta".into())),
                None => return Some(Err("entre na sua conta e tente de novo".into())),
            }
            if numeros(player, CONTA, "singleton.getModel('team')", &["isJoined"]).first().is_some_and(|sim| sim[0] > 0.0) {
                return Some(Err("saia da equipe e tente de novo".into()));
            }
            if numeros(player, "task.utils::TaskUtils", "model", &["isEscorting"]).first().is_some_and(|sim| sim[0] > 0.0) {
                return Some(Err("termine a escolta e tente de novo".into()));
            }
            self.0 = Some(agora);
            if !em_casa(player) && player.create_and_call("task.commands::HrefEventCommand", &[Argument::Text("gotoHome")], "call").is_none() {
                return Some(Err("o jogo não aceitou o pedido".into()));
            }
            return None;
        };
        (agora.duration_since(desde) >= PARA_CHEGAR).then(|| Err("a sua casa não abriu: volte para a vila e tente de novo".into()))
    }

    fn no_ar(&self) -> bool {
        false
    }
}

struct Saudar;

impl Tarefa for Saudar {
    const NOME: &'static str = "a saudação";
    const QUAIS: &'static [f64] = &[SAUDAR];

    fn comecar(&mut self, player: &mut Player) -> Passo {
        let ninjas = numeros(player, CONTA, "singleton.getModel('home').ninjaData.ninjaList", &["refreshFlag", "chatFlag", "level"]);
        // Só os que visitam hoje, ainda não foram saudados e têm amizade 8 ou mais: os outros pedem conversa.
        if !ninjas.iter().any(|dados| dados[0] > 0.0 && dados[1] == 0.0 && dados[2] >= 8.0) {
            return certo("ninguém para saudar de uma vez agora");
        }
        let resposta = "serverProto.familyNinja::ProtoFamilyNinjaChatAllRsp";
        Passo::Pedir(Pedido::Mensagem(SAUDAR, "serverProto.familyNinja::ProtoFamilyNinjaChatAllReq", Vec::new(), resposta, "retInfo"))
    }

    fn chegou(&mut self, _: &mut Player, _: f64, _: &HeldObject) -> Passo {
        certo("saudei todos os que visitavam")
    }
}

#[derive(Default)]
struct Missoes {
    amigos: Option<Vec<Amigo>>,
    /// Os amigos que já estão em missão e a missão livre, da última leitura.
    ocupados: Vec<Chave>,
    livre: usize,
    cobrou_dos_amigos: bool,
    recebidas: Vec<usize>,
    enviadas: Vec<usize>,
}

impl Missoes {
    fn ver() -> Passo {
        Passo::Pedir(Pedido::vazio(VER_MISSOES, "serverProto.family::ProtoDispatchNinjaQueryRsp"))
    }

    fn fim(&self, sem_amigos: bool) -> Passo {
        let mut partes = Vec::new();
        if !self.recebidas.is_empty() {
            partes.push(format!("recebi {}", self.recebidas.len()));
        }
        if self.cobrou_dos_amigos {
            partes.push("recebi as que fiz para amigos".into());
        }
        if !self.enviadas.is_empty() {
            partes.push(format!("enviei {}", self.enviadas.len()));
        }
        if sem_amigos {
            partes.push("faltou amigo livre para enviar".into());
        }
        certo(if partes.is_empty() { "todas já estavam em andamento".into() } else { partes.join(", ") })
    }

    fn enviar(&mut self) -> Passo {
        let livre = self.amigos.iter().flatten().find(|amigo| !self.ocupados.contains(&amigo.chave));
        match livre.cloned() {
            Some(amigo) => {
                self.enviadas.push(self.livre);
                Passo::Pedir(Pedido::Missao(self.livre, amigo))
            }
            None => self.fim(true),
        }
    }
}

impl Tarefa for Missoes {
    const NOME: &'static str = "as missões";
    const QUAIS: &'static [f64] = &[VER_MISSOES, RECEBER_DE_AMIGOS, RECEBER_MISSAO, VER_AMIGOS];

    fn comecar(&mut self, _: &mut Player) -> Passo {
        Self::ver()
    }

    fn chegou(&mut self, player: &mut Player, qual: f64, resposta: &HeldObject) -> Passo {
        if qual == VER_AMIGOS {
            let Some(mut amigos) = ler_amigos(player, resposta) else { return errado("o jogo não mostrou os seus amigos") };
            // Quem rende mais vai primeiro, como o jogo põe na lista.
            amigos.sort_by(|a, b| b.rende.total_cmp(&a.rende).then(b.nivel.total_cmp(&a.nivel)));
            self.amigos = Some(amigos);
            return self.enviar();
        }
        if qual != VER_MISSOES {
            return Self::ver();
        }
        let sobram = achatar(player.read_held(resposta, "", &["remainAwardCount"])).first().is_some_and(|dados| dados[0] > 0.0);
        let de_amigos = achatar(player.read_held(resposta, "dispatchRecord", &["awardStatus"]));
        if sobram && !self.cobrou_dos_amigos && de_amigos.iter().any(|dados| dados[0] == 0.0) {
            self.cobrou_dos_amigos = true;
            let campos = vec![("type", 1.0), ("idx", 0.0)];
            let (pedido, volta) = ("serverProto.family::ProtoDispatchNinjaFriendAwardReq", "serverProto.family::ProtoDispatchNinjaFriendAwardRsp");
            return Passo::Pedir(Pedido::Mensagem(RECEBER_DE_AMIGOS, pedido, campos, volta, "ret"));
        }
        let missoes = achatar(player.read_held(resposta, "tasks", &["taskStatus", "friendId.uin", "friendId.roleId", "friendId.svrId"]));
        if missoes.is_empty() {
            return errado("o jogo não mostrou as missões");
        }
        // Cada uma no máximo uma vez, mesmo que o jogo continue mostrando igual.
        let no_estado = |estado: f64, feitas: &[usize]| (0..missoes.len()).find(|i| missoes[*i][0] == estado && !feitas.contains(i));
        if let Some(i) = no_estado(2.0, &self.recebidas) {
            self.recebidas.push(i);
            let (pedido, volta) = ("serverProto.family::ProtoDispatchNinjaAwardReq", "serverProto.family::ProtoDispatchNinjaAwardRsp");
            return Passo::Pedir(Pedido::Mensagem(RECEBER_MISSAO, pedido, vec![("idx", i as f64)], volta, "ret"));
        }
        let Some(i) = no_estado(0.0, &self.enviadas) else { return self.fim(false) };
        self.livre = i;
        self.ocupados = missoes.iter().map(|dados| [dados[1], dados[2], dados[3]]).filter(|chave| chave[0] > 0.0).collect();
        if self.amigos.is_none() {
            return Passo::Pedir(Pedido::vazio(VER_AMIGOS, "serverProto.family::ProtoWishTreeQueryFriendListRsp"));
        }
        self.enviar()
    }

    fn recusou(&mut self, qual: f64, texto: &str) -> Passo {
        if qual == ENVIAR_AMIGO {
            self.enviadas.pop();
        }
        errado(format!("o jogo recusou: {texto}"))
    }
}

#[derive(Default)]
struct Arvore {
    colheu: bool,
    regou: bool,
    viu_ajudas: bool,
    /// Os que ainda faltam regar, o primeiro da vez no fim.
    amigos: Vec<Amigo>,
    regados: usize,
    recusas: usize,
}

impl Arvore {
    fn ver() -> Passo {
        Passo::Pedir(Pedido::vazio(VER_ARVORE, "serverProto.family::ProtoQueryWishTreeRsp"))
    }

    fn fim(&self) -> Passo {
        let mut partes = Vec::new();
        if self.colheu {
            partes.push("colhi o prêmio".into());
        }
        if self.regou {
            partes.push("reguei a sua".into());
        }
        if self.regados > 0 {
            partes.push(format!("reguei a de {} amigo{}", self.regados, if self.regados == 1 { "" } else { "s" }));
        }
        if self.recusas >= RECUSAS_NO_MAXIMO {
            partes.push("o jogo recusou o resto dos amigos".into());
        }
        certo(if partes.is_empty() { "nada para regar nem colher agora".into() } else { partes.join(", ") })
    }

    fn proximo_amigo(&mut self) -> Passo {
        match self.amigos.pop() {
            Some(amigo) if self.recusas < RECUSAS_NO_MAXIMO => Passo::Pedir(Pedido::Regar(amigo.chave)),
            _ => self.fim(),
        }
    }
}

/// O lugar do prêmio na lista: cupons ou, se não há, moedas.
fn premio(itens: &[f64]) -> Option<usize> {
    [CUPONS, MOEDAS].iter().find_map(|qual| itens.iter().position(|item| item == qual))
}

impl Tarefa for Arvore {
    const NOME: &'static str = "a árvore";
    const QUAIS: &'static [f64] = &[VER_ARVORE, COLHER, REGAR, VER_AJUDAS, REGAR_DE_VOLTA, VER_AMIGOS];

    fn comecar(&mut self, _: &mut Player) -> Passo {
        Self::ver()
    }

    fn chegou(&mut self, player: &mut Player, qual: f64, resposta: &HeldObject) -> Passo {
        match qual {
            VER_ARVORE => {
                let campos = ["canWish", "wishTreeState.treeLevel", "wishTreeState.canWater", "wishTreeState.leftHelpNum"];
                let lido = achatar(player.read_held(resposta, "", &campos));
                let Some(&[madura, nivel, da_para_regar, ajudas]) = lido.first().and_then(|dados| dados.first_chunk()) else {
                    return errado("o jogo não mostrou a árvore");
                };
                if madura == 1.0 && !self.colheu {
                    let premios = player.read_held(resposta, "wishAwards", &["wishItems.itemId"]).unwrap_or_default();
                    let Some(qual) = premios.get((nivel - 1.0) as usize).and_then(|itens| premio(&itens[0])) else {
                        return errado("está pronta para colher, mas sem cupons nem moedas: escolha o prêmio no jogo");
                    };
                    let (pedido, volta) = ("serverProto.family::ProtoWishTreeWishReq", "serverProto.family::ProtoWishTreeWishRsp");
                    return Passo::Pedir(Pedido::Mensagem(COLHER, pedido, vec![("awardIdx", qual as f64)], volta, "ret"));
                }
                if madura != 1.0 && da_para_regar == 1.0 && !self.regou {
                    return Passo::Pedir(Pedido::vazio(REGAR, "serverProto.family::ProtoWaterWishTreeRsp"));
                }
                if !self.viu_ajudas {
                    return Passo::Pedir(Pedido::vazio(VER_AJUDAS, "serverProto.family::ProtoQueryFriendHelpRecordRsp"));
                }
                if ajudas > 0.0 {
                    return Passo::Pedir(Pedido::vazio(VER_AMIGOS, "serverProto.family::ProtoWishTreeQueryFriendListRsp"));
                }
                self.fim()
            }
            VER_AJUDAS => {
                self.viu_ajudas = true;
                // Regar de uma vez a de quem regou a minha.
                if achatar(player.read_held(resposta, "", &["canOneKeyWater"])).first().is_some_and(|dados| dados[0] == 1.0) {
                    return Passo::Pedir(Pedido::vazio(REGAR_DE_VOLTA, "serverProto.family::ProtoOneKeyWaterRsp"));
                }
                Self::ver()
            }
            VER_AMIGOS => {
                let Some(mut amigos) = ler_amigos(player, resposta) else { return errado("o jogo não mostrou os seus amigos") };
                amigos.retain(|amigo| amigo.da_para_regar);
                amigos.sort_by(|a, b| a.nivel.total_cmp(&b.nivel));
                self.amigos = amigos;
                self.proximo_amigo()
            }
            REGAR_AMIGO => {
                self.regados += 1;
                let sobram = achatar(player.read_held(resposta, "result.myWishTreeState", &["leftHelpNum"]));
                if sobram.first().is_some_and(|dados| dados[0] == 0.0) { self.fim() } else { self.proximo_amigo() }
            }
            _ => {
                self.colheu |= qual == COLHER;
                self.regou |= qual == REGAR;
                Self::ver()
            }
        }
    }

    fn recusou(&mut self, qual: f64, texto: &str) -> Passo {
        if qual == REGAR_AMIGO {
            self.recusas += 1;
            return self.proximo_amigo();
        }
        errado(format!("o jogo recusou: {texto}"))
    }
}

/// Os presentes que se pagam com moedas, um de cada. Nunca os de lingotes ou cupons, nem renovar a loja.
#[derive(Default)]
struct Presentes {
    gasto: f64,
    comprados: Vec<f64>,
}

impl Tarefa for Presentes {
    const NOME: &'static str = "os presentes";
    const QUAIS: &'static [f64] = &[VER_LOJA, COMPRAR];

    fn comecar(&mut self, _: &mut Player) -> Passo {
        let (pedido, volta) = ("serverProto.familyNinja::ProtoFamilyNinjaGiftStoreQueryReq", "serverProto.familyNinja::ProtoFamilyNinjaGiftStoreQueryRsp");
        Passo::Pedir(Pedido::Mensagem(VER_LOJA, pedido, Vec::new(), volta, "retInfo"))
    }

    fn chegou(&mut self, player: &mut Player, qual: f64, resposta: &HeldObject) -> Passo {
        let loja = achatar(player.read_held(resposta, "storeInfo.itemList", &["itemId", "sellFlag", "needItemId", "needItemNum"]));
        // A resposta da compra pode vir sem a loja.
        if qual == COMPRAR && loja.is_empty() {
            return self.comecar(player);
        }
        let feito = |outro: &str| {
            let compras = if self.comprados.is_empty() { String::new() } else { format!("comprei {} por {} moedas", self.comprados.len(), self.gasto) };
            certo([compras.as_str(), outro].into_iter().filter(|texto| !texto.is_empty()).collect::<Vec<_>>().join(", "))
        };
        let Some(item) = loja.iter().find(|item| item[2] == MOEDAS && item[1] == 0.0 && !self.comprados.contains(&item[0])) else {
            return feito(if self.comprados.is_empty() { "nenhum à venda por moedas agora" } else { "" });
        };
        let tenho = numeros(player, CONTA, "singleton.selfInfo", &["money"]);
        if tenho.first().is_none_or(|dados| dados[0] < item[3]) {
            return feito("faltaram moedas");
        }
        self.gasto += item[3];
        self.comprados.push(item[0]);
        let (pedido, volta) = ("serverProto.familyNinja::ProtoFamilyNinjaGiftStoreBuyItemReq", "serverProto.familyNinja::ProtoFamilyNinjaGiftStoreBuyItemRsp");
        Passo::Pedir(Pedido::Mensagem(COMPRAR, pedido, vec![("itemId", item[0]), ("num", 1.0)], volta, "retInfo"))
    }

    fn pode_gastar(&self) -> f64 {
        self.gasto
    }
}

/// Os baús da atividade do dia que os pontos já alcançam.
#[derive(Default)]
struct Atividade {
    recebidos: Vec<f64>,
}

impl Tarefa for Atividade {
    const NOME: &'static str = "a atividade";
    const QUAIS: &'static [f64] = &[RECEBER_ATIVIDADE];
    const NA_CASA: bool = false;

    fn comecar(&mut self, player: &mut Player) -> Passo {
        match liberado(player, HUD_DA_ATIVIDADE) {
            Some(true) => Passo::Pedir(Pedido::Atividade),
            Some(false) => certo("ainda não está liberada na sua conta"),
            None => errado("o jogo não mostrou a atividade"),
        }
    }

    fn chegou(&mut self, player: &mut Player, qual: f64, _: &HeldObject) -> Passo {
        // Lê de novo depois de cada baú, o que também atualiza a tela do jogo.
        if qual != VER_ATIVIDADE {
            return Passo::Pedir(Pedido::Atividade);
        }
        let modelo = "singleton.getModel('activityHub')";
        let pontos = numeros(player, CONTA, modelo, &["activePoint"]).first().map(|dados| dados[0]);
        let baus = numeros(player, CONTA, &format!("{modelo}.dailyItemStore.items"), &["id", "needPoint", "exchangeCount"]);
        let (Some(pontos), false) = (pontos, baus.is_empty()) else { return errado("o jogo não mostrou a atividade") };
        match baus.iter().find(|bau| bau[1] <= pontos && bau[2] == 0.0 && !self.recebidos.contains(&bau[0])) {
            Some(bau) => {
                self.recebidos.push(bau[0]);
                let (pedido, volta) = ("serverProto.activityHub::ProtoExchangeStoreReq", "serverProto.activityHub::ProtoExchangeStoreRsp");
                Passo::Pedir(Pedido::Mensagem(RECEBER_ATIVIDADE, pedido, vec![("id", bau[0])], volta, "retInfo"))
            }
            None => certo(match self.recebidos.len() {
                0 => format!("nenhum baú para abrir com {pontos} pontos"),
                1 => "abri 1 baú".into(),
                quantos => format!("abri {quantos} baús"),
            }),
        }
    }
}

/// O banho nas fontes, pela tela do jogo e pelos mesmos botões. A tela fica aberta: fechar acaba com o banho.
#[derive(Default)]
struct Fontes {
    fase: Banho,
    ajudas: usize,
}

#[derive(Clone, Copy, Default)]
enum Banho {
    #[default]
    Abrir,
    Abrindo(Instant),
    Entrando(Instant),
    /// Desde quando a lista de amigos não aparece.
    Ajudar(Instant),
    /// Desde quando, e quantas ajudas restavam.
    Ajudando(Instant, f64),
}

impl Fontes {
    fn tela(player: &mut Player, o_que: &str) -> Option<f64> {
        numeros(player, TELAS, FONTES, &[o_que]).first().map(|dados| dados[0])
    }

    fn fim(&self) -> Option<Result<String, String>> {
        let ajudas = match self.ajudas {
            0 => String::new(),
            1 => "ajudei 1 amigo; ".into(),
            quantas => format!("ajudei {quantas} amigos; "),
        };
        Some(Ok(format!("{ajudas}você está no banho: feche a tela das fontes quando quiser sair")))
    }
}

impl Etapa for Fontes {
    fn nome(&self) -> &'static str {
        "as fontes"
    }

    fn andar(&mut self, player: &mut Player, agora: Instant, _: &[Vez]) -> Option<Result<String, String>> {
        if !em_casa(player) {
            return Some(Err("você não está na sua casa".into()));
        }
        let banho = numeros(player, CONTA, "singleton.getModel('home').bathData", &["isBathing", "restSec", "restHelpBathTimes"]);
        let banho = banho.first();
        let no_banho = banho.is_some_and(|dados| dados[0] > 0.0);
        match self.fase {
            Banho::Abrir => {
                if player.create_and_call("home.cmd::OpenSpringBathCommand", &[], "call").is_none() {
                    return Some(Err("o jogo não aceitou o pedido".into()));
                }
                self.fase = Banho::Abrindo(agora);
            }
            Banho::Abrindo(desde) => {
                let pronta = Self::tela(player, "AI__getInfoCommandIsFinish()").is_some_and(|sim| sim > 0.0);
                let Some(dados) = banho.filter(|_| pronta) else {
                    return (agora.duration_since(desde) >= PRAZO).then(|| Err("a tela das fontes não abriu".into()));
                };
                if no_banho {
                    self.fase = Banho::Ajudar(agora);
                    return None;
                }
                let energia = numeros(player, CONTA, "singleton.selfInfo", &["strength", "maxStrength"]);
                let cheia = energia.first().is_none_or(|dados| dados[0] >= dados[1]);
                if cheia || dados[1] <= 0.0 {
                    player.call_at(TELAS, "", "hideBoxByName", &[Argument::Text("SpringBathPanel")]);
                    return Some(Ok(if cheia { "a sua energia já está cheia" } else { "o tempo de banho de hoje já acabou" }.into()));
                }
                if Self::tela(player, "AI__clickTakeBathButton()") != Some(1.0) {
                    return Some(Err("o jogo não deixou entrar no banho".into()));
                }
                self.fase = Banho::Entrando(agora);
            }
            Banho::Entrando(_) if no_banho => self.fase = Banho::Ajudar(agora),
            Banho::Entrando(desde) => {
                return (agora.duration_since(desde) >= PRAZO).then(|| Err("o jogo não confirmou o banho: confira no jogo".into()));
            }
            Banho::Ajudar(desde) => {
                let restam = banho.map_or(0.0, |dados| dados[2]);
                if restam <= 0.0 {
                    return self.fim();
                }
                // A lista de amigos chega depois do banho: até lá não há o que ler, e o jogo daria erro.
                if numeros(player, TELAS, &format!("{FONTES}.#mFriendPanel.#mPlayerList"), &[]).is_empty() {
                    return if agora.duration_since(desde) >= PRAZO / 4 { self.fim() } else { None };
                }
                if Self::tela(player, "AI__helpFriendBath()") != Some(1.0) {
                    return self.fim();
                }
                self.fase = Banho::Ajudando(agora, restam);
            }
            Banho::Ajudando(desde, restavam) => {
                if banho.is_some_and(|dados| dados[2] < restavam) {
                    self.ajudas += 1;
                    self.fase = Banho::Ajudar(agora);
                } else if agora.duration_since(desde) >= PRAZO {
                    return self.fim();
                }
            }
        }
        None
    }

    fn no_ar(&self) -> bool {
        matches!(self.fase, Banho::Entrando(_) | Banho::Ajudando(..))
    }
}
