//! Põe no jogo a formação que a melhor comp sugere, com o mesmo comando de quando se arrasta um ninja: um de cada
//! vez, conferindo a resposta. Se o jogo recusar algum no meio, devolve os que estavam.
//!
//! Talentos, invocação e tática continuam na mão do jogador.

use crate::comp::{TAMANHO_DO_TIME, principal, vez_da_casa};
use ruffle_core::{Argument, HeldObject, Player};
use serde::Serialize;
use std::time::{Duration, Instant};

/// O próprio jogo desiste em 15 segundos.
const PRAZO: Duration = Duration::from_secs(20);
const CASAS: u32 = 9;
/// `FormationCommands`: pôr em uma casa, que também serve para mudar de casa, e tirar.
const POR: f64 = 0.0;
const TIRAR: f64 = 1.0;
/// Tirar, mudar e pôr um time inteiro dá bem menos; mais que isso é o jogo sem fazer o que responde.
const PASSOS_NO_MAXIMO: usize = 20;

const MEXER: &str = "ninja.command::OperateFormationCommand";
/// Só este diz como a formação está: o de baixo esconde os erros e pode repetir uma velha.
const VER: &str = "ninja.command::RequestFormationCommand";
const VER_NINJAS: &str = "ninja.command::RequestFormationTroopCommand";

/// O tema do Teste do Ápice de agora, se o jogador já abriu a tela dele, e os que têm as regras que a comp segue: um
/// por patente, de Genin a Sábio, só com o limite de fichas. Em outros o principal não pode entrar, ou só entra gente da Folha.
const TEMA: (&str, &str) = ("base::ApplicationData", "singleton.getModel('arena.IArena').arena_theme_info");
const TEMAS: std::ops::RangeInclusive<f64> = 101.0..=106.0;

/// Qual formação mexer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Onde {
    Normal,
    /// A patente, de 0 Genin a 5 Sábio.
    Apice(u32),
}

impl Onde {
    /// `FormationType`: a formação.
    fn formacao(self) -> f64 {
        if let Self::Apice(_) = self { 27.0 } else { 0.0 }
    }

    /// `NinjaSourceType`: de onde vêm os ninjas.
    fn origem(self) -> f64 {
        if let Self::Apice(_) = self { 24.0 } else { 1.0 }
    }
}

/// O número do ninja na conta e a casa dele, de 0 a 8.
type Posto = (u32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Passo {
    Tirar(Posto),
    Por(Posto),
}

impl Passo {
    fn feito_em(self, time: &[Posto]) -> Vec<Posto> {
        let (Self::Tirar((quem, _)) | Self::Por((quem, _))) = self;
        let mut novo: Vec<_> = time.iter().copied().filter(|posto| posto.0 != quem).collect();
        if let Self::Por(posto) = self {
            novo.push(posto);
        }
        novo.sort_unstable();
        novo
    }
}

/// O que falta fazer primeiro. Tira antes de pôr, para nunca passar do limite de fichas, e nunca põe em uma casa
/// ocupada: não se sabe o que o servidor faria.
fn proximo(agora: &[Posto], alvo: &[Posto]) -> Option<Passo> {
    let no_alvo = |quem: u32| alvo.iter().find(|posto| posto.0 == quem).copied();
    if let Some(sobra) = agora.iter().find(|posto| no_alvo(posto.0).is_none()) {
        return Some(Passo::Tirar(*sobra));
    }
    let livre = |casa: u32| agora.iter().all(|posto| posto.1 != casa);
    let fora: Vec<_> = agora.iter().filter_map(|posto| no_alvo(posto.0).filter(|certo| certo != posto)).collect();
    if let Some(posto) = fora.iter().find(|posto| livre(posto.1)) {
        return Some(Passo::Por(*posto));
    }
    if let Some((quem, _)) = fora.first() {
        // Um está na casa do outro: um deles espera em uma casa que ninguém quer.
        let casa = (0..CASAS).find(|casa| livre(*casa) && alvo.iter().all(|posto| posto.1 != *casa))?;
        return Some(Passo::Por((*quem, casa)));
    }
    alvo.iter().find(|posto| !agora.contains(posto)).map(|posto| Passo::Por(*posto))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Estado {
    Andamento(String),
    Feito(String),
    Erro(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Fase {
    /// Os ninjas que o jogador tem.
    Lendo,
    /// A formação antes de mexer.
    Vendo,
    /// Espera o comando que deixa o time assim.
    Mexendo(Vec<Posto>),
    /// O comando falhou ou não respondeu: vê como o time ficou de verdade.
    Relendo(Vec<Posto>),
    Conferindo,
    /// Atualiza as listas das telas do jogo; o resultado já está decidido.
    Renovando(Estado),
}

pub struct Aplicar {
    onde: Onde,
    /// O ninja e a casa.
    time: Vec<(u32, u32)>,
    fase: Fase,
    /// Os da conta: número do ninja, número na conta e o tamanho.
    ninjas: Vec<Vec<Option<u32>>>,
    pedido: Option<(HeldObject, Instant)>,
    antes: Vec<Posto>,
    agora: Vec<Posto>,
    alvo: Vec<Posto>,
    passos: usize,
    /// Por que está devolvendo os que estavam.
    voltando: Option<String>,
    pub estado: Estado,
}

impl Aplicar {
    pub fn novo(onde: Onde, time: Vec<(u32, u32)>) -> Self {
        let mut casas: Vec<_> = time.iter().map(|posto| posto.1).collect();
        casas.sort_unstable();
        casas.dedup();
        let inteiro = time.len() == TAMANHO_DO_TIME
            && casas.len() == time.len()
            && casas.iter().all(|casa| *casa < CASAS)
            && time.iter().filter(|posto| principal(posto.0).is_some()).count() == 1;
        let estado = if inteiro {
            Estado::Andamento("Vendo a sua formação de agora…".into())
        } else {
            Estado::Erro("Este time está incompleto. Monte a comp de novo.".into())
        };
        Self {
            onde,
            time,
            fase: Fase::Lendo,
            ninjas: Vec::new(),
            pedido: None,
            antes: Vec::new(),
            agora: Vec::new(),
            alvo: Vec::new(),
            passos: 0,
            voltando: None,
            estado,
        }
    }

    pub fn acabou(&self) -> bool {
        !matches!(self.estado, Estado::Andamento(_))
    }

    /// Se a formação pode não ser mais a de antes. Um comando sem resposta conta.
    fn mexeu(&self) -> bool {
        let sem_resposta = matches!(self.fase, Fase::Relendo(_)) || matches!(self.fase, Fase::Mexendo(_)) && self.pedido.is_some();
        self.agora != self.antes || sem_resposta
    }

    /// O que dizer se o jogo caiu agora; nada se a formação está inteira.
    pub fn interrompida(&self) -> Option<&'static str> {
        let no_meio = !self.acabou() && self.agora != self.alvo && self.mexeu();
        no_meio.then_some("A troca da formação parou no meio: confira a formação no jogo antes de lutar.")
    }

    /// Um passo. Quem chama espera um pouco entre um e outro, o que também espaça os pedidos.
    pub fn andar(&mut self, player: &mut Player, em_luta: bool, agora: Instant) {
        if self.acabou() {
            return;
        }
        if let Some((pedido, desde)) = self.pedido.take() {
            match respondeu(player, &pedido) {
                None if agora.duration_since(desde) < PRAZO => self.pedido = Some((pedido, desde)),
                resposta => self.chegou(player, &pedido, resposta),
            }
            return;
        }
        // Mexer na formação com uma luta aberta o servidor pode recusar ou, pior, aceitar pela metade.
        if em_luta {
            if let Fase::Renovando(fim) = &self.fase {
                self.estado = fim.clone();
                return;
            }
            return self.falhar(if self.mexeu() {
                "Uma luta abriu no meio e parei. Confira a formação no jogo antes da próxima."
            } else {
                "Saia da luta e toque de novo. Não mudei nada."
            });
        }
        let formacao = Argument::Number(self.onde.formacao());
        let numero = |valor: u32| Argument::Number(f64::from(valor));
        let (classe, argumentos) = match &self.fase {
            Fase::Lendo | Fase::Renovando(_) => {
                (VER_NINJAS, vec![Argument::Number(self.onde.origem()), Argument::Number(3.0), Argument::Number(-1.0)])
            }
            Fase::Vendo | Fase::Relendo(_) | Fase::Conferindo => (VER, vec![formacao]),
            Fase::Mexendo(_) => match proximo(&self.agora, &self.alvo) {
                None => {
                    self.fase = Fase::Conferindo;
                    return;
                }
                Some(_) if self.passos >= PASSOS_NO_MAXIMO => {
                    return self.falhar("O jogo não fez as trocas pedidas. Confira a formação no jogo.");
                }
                Some(passo) => {
                    self.passos += 1;
                    self.fase = Fase::Mexendo(passo.feito_em(&self.agora));
                    let (cmd, (quem, casa)) = match passo {
                        Passo::Tirar(posto) => (TIRAR, posto),
                        Passo::Por(posto) => (POR, posto),
                    };
                    (MEXER, vec![Argument::Number(cmd), numero(quem), numero(casa), formacao, Argument::Number(-1.0)])
                }
            },
        };
        match (player.create_and_call(classe, &argumentos, "call"), &self.fase) {
            (Some(pedido), _) => self.pedido = Some((pedido, agora)),
            (None, Fase::Renovando(fim)) => self.estado = fim.clone(),
            (None, _) if !self.mexeu() => self.falhar("O jogo não aceitou o pedido. Entre na sua conta e tente de novo."),
            (None, _) => self.falhar("O jogo parou de aceitar os pedidos. Confira a formação no jogo."),
        }
    }

    fn chegou(&mut self, player: &mut Player, pedido: &HeldObject, resposta: Option<bool>) {
        let certo = resposta == Some(true);
        match self.fase.clone() {
            Fase::Lendo if certo => {
                for lista in ["packageNinjas", "storageNinjas"] {
                    self.ninjas.extend(ler(player, pedido, lista, &["id", "sequence", "cfg.occupyWidth", "cfg.occupyHeight"]));
                }
                self.fase = Fase::Vendo;
            }
            Fase::Vendo if certo => self.comecar(player, pedido),
            Fase::Lendo | Fase::Vendo => self.falhar("O jogo não mostrou a sua formação. Não mudei nada."),
            Fase::Mexendo(esperado) => {
                let ficou = postos(player, pedido);
                tracing::warn!("Aplicar: {:?} para {esperado:?}: {resposta:?}, ficou {ficou:?}", self.agora);
                if certo && ficou == esperado {
                    self.agora = esperado;
                } else {
                    self.fase = Fase::Relendo(esperado);
                }
            }
            Fase::Relendo(esperado) => {
                let ficou = postos(player, pedido);
                if !certo || ficou.is_empty() && (self.onde == Onde::Normal || !tem_formacao(player, pedido)) {
                    return self.falhar("O jogo parou de responder no meio da troca. Confira a formação no jogo.");
                }
                self.agora = ficou;
                self.fase = Fase::Mexendo(Vec::new());
                // A resposta se perdeu, mas a troca valeu.
                if self.agora == esperado {
                    return;
                }
                if self.voltando.is_some() {
                    return self.falhar("O jogo recusou a troca e também a volta. Confira a formação no jogo.");
                }
                self.voltando = Some("O jogo recusou uma das trocas".into());
                self.alvo.clone_from(&self.antes);
                self.estado = Estado::Andamento("O jogo recusou. Devolvendo os que estavam…".into());
            }
            Fase::Conferindo => {
                let ficou = postos(player, pedido);
                if !certo || ficou != self.alvo {
                    tracing::warn!("Aplicar: no fim era {:?} e está {ficou:?}", self.alvo);
                    return self.falhar("Troquei, mas o jogo não confirmou. Confira a formação no jogo.");
                }
                if let Some(motivo) = self.voltando.take() {
                    self.falhar(&format!("{motivo}. Sua formação voltou a ser a de antes."));
                } else if na_ordem(player, pedido) {
                    self.estado = Estado::Feito("Formação aplicada no jogo.".into());
                } else {
                    self.estado = Estado::Feito("Formação aplicada, mas o jogo deu outra ordem de ação. Me mande o relatório.".into());
                }
                let fim = std::mem::replace(&mut self.estado, Estado::Andamento("Conferindo…".into()));
                self.fase = Fase::Renovando(fim);
            }
            Fase::Renovando(fim) => self.estado = fim,
        }
    }

    /// Descobre o número de cada ninja na conta. Daqui para trás nada mudou no jogo.
    fn comecar(&mut self, player: &mut Player, pedido: &HeldObject) {
        let no_time = ler(player, pedido, "formation.arranges", &["ninjaId", "sequence", "location"]);
        let limite = ler(player, pedido, "formation", &["maxFormationNum"]);
        let todos = std::mem::take(&mut self.ninjas);
        self.antes = arrumar(no_time.iter().filter_map(|dados| Some((dados[1]?, dados[2]?))).collect());
        self.agora.clone_from(&self.antes);
        // No Ápice o time pode estar vazio mesmo; na normal o principal está sempre.
        if self.antes.is_empty() && (self.onde == Onde::Normal || !tem_formacao(player, pedido)) {
            return self.falhar("O jogo não mostrou a sua formação. Não mudei nada.");
        }
        if limite.first().and_then(|dados| dados[0]).is_some_and(|limite| limite > 0 && (limite as usize) < self.time.len()) {
            return self.falhar("Sua conta ainda não pode pôr quatro ninjas na formação. Não mudei nada.");
        }
        let tema = player.read_list(TEMA.0, TEMA.1, &["arenaThemeId"]).unwrap_or_default();
        let tema = tema.first().and_then(|dados| dados[0].first()).copied().filter(|tema| *tema > 0.0);
        if let (Onde::Apice(patente), Some(tema)) = (self.onde, tema) {
            tracing::warn!("Aplicar: patente {patente}, tema {tema}");
            if !TEMAS.contains(&tema) {
                return self.falhar("O Teste do Ápice está com outro tema, com regras que a comp não conhece. Não mudei nada.");
            }
            if tema != TEMAS.start() + f64::from(patente) {
                return self.falhar("Este time é de outra patente. Escolha a sua em Outra patente e monte de novo. Não mudei nada.");
            }
        }
        if !na_ordem(player, pedido) {
            return self.falhar("A ordem de ação do jogo não é a que o app usa. Não mudei nada; me mande o relatório.");
        }
        let mut alvo = Vec::new();
        for (id, casa) in &self.time {
            // O principal pode mudar de número com a classe e, na formação, o jogo o chama de 0.
            let meu = principal(*id).is_some();
            let e_ele = |dados: &&Vec<Option<u32>>| {
                dados[0].is_some_and(|outro| if meu { principal(outro).is_some() } else { outro == *id })
            };
            let Some(quem) = no_time.iter().find(e_ele).or_else(|| todos.iter().find(e_ele)).and_then(|dados| dados[1]) else {
                return self.falhar("Um ninja deste time não está na sua conta agora. Não mudei nada.");
            };
            alvo.push((quem, *casa));
        }
        let grande = |dados: &Vec<Option<u32>>| dados[2].unwrap_or(1) * dados[3].unwrap_or(1) > 1;
        let envolvido = |quem: u32| alvo.iter().chain(&self.antes).any(|posto| posto.0 == quem);
        if todos.iter().any(|dados| grande(dados) && dados[1].is_some_and(envolvido)) {
            return self.falhar("Um dos ninjas ocupa mais de uma casa, e isso ainda não sei trocar. Não mudei nada.");
        }
        self.alvo = arrumar(alvo);
        if self.alvo.windows(2).any(|dois| dois[0].0 == dois[1].0) {
            return self.falhar("Este time repete um ninja. Monte a comp de novo.");
        }
        tracing::warn!("Aplicar: {:?}, de {:?} para {:?}", self.onde, self.antes, self.alvo);
        self.fase = Fase::Mexendo(Vec::new());
        self.estado = Estado::Andamento("Trocando os ninjas no jogo…".into());
    }

    fn falhar(&mut self, motivo: &str) {
        tracing::warn!("Aplicar: {motivo}");
        self.estado = Estado::Erro(motivo.to_owned());
    }
}

/// A vez de cada um quem decide é o servidor, pela casa. Diz se é a que o app imagina.
fn na_ordem(player: &mut Player, pedido: &HeldObject) -> bool {
    let mut ordem: Vec<_> = ler(player, pedido, "formation.arranges", &["order", "location"])
        .iter()
        .filter_map(|dados| Some((dados[0]?, vez_da_casa(dados[1]? as usize))))
        .collect();
    ordem.sort_unstable();
    // Vezes iguais são o jogo sem dizer a ordem.
    let certa = ordem.windows(2).any(|dois| dois[0].0 == dois[1].0) || ordem.is_sorted_by_key(|(_, casa)| *casa);
    if !certa {
        tracing::warn!("Aplicar: o jogo deu outra ordem às casas (vez e casa): {ordem:?}");
    }
    certa
}

/// Se a resposta trouxe a formação, mesmo sem ninguém nela.
fn tem_formacao(player: &mut Player, pedido: &HeldObject) -> bool {
    ler(player, pedido, "formation", &["maxFormationNum"]).first().is_some_and(|dados| dados[0].is_some())
}

fn ler(player: &mut Player, pedido: &HeldObject, lista: &str, dados: &[&str]) -> Vec<Vec<Option<u32>>> {
    let lidos = player.read_held(pedido, lista, dados).unwrap_or_default();
    lidos.into_iter().map(|dados| dados.iter().map(|valor| valor.first().map(|valor| *valor as u32)).collect()).collect()
}

fn arrumar(mut time: Vec<Posto>) -> Vec<Posto> {
    time.sort_unstable();
    time
}

/// Nada enquanto não responde. Quando o servidor recusa, estes comandos só mudam `errorCode`: o `ecode` fica 0.
fn respondeu(player: &mut Player, pedido: &HeldObject) -> Option<bool> {
    let lido = player.read_held(pedido, "", &["isFinish()", "errorCode", "ecode"]).unwrap_or_default();
    let valor = |i: usize| lido.first().and_then(|dados| dados[i].first()).copied();
    (valor(0)? > 0.0).then(|| valor(1) == Some(0.0) && valor(2).unwrap_or(0.0) == 0.0)
}

/// Como o time ficou, na resposta de um comando.
fn postos(player: &mut Player, pedido: &HeldObject) -> Vec<Posto> {
    let lidos = ler(player, pedido, "formation.arranges", &["sequence", "location"]);
    arrumar(lidos.iter().filter_map(|dados| Some((dados[0]?, dados[1]?))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O principal, que na formação é o 0, e os ninjas da conta imitada: o 20 tem o número 2, o 30 o 3, e assim vai.
    const EU: u32 = 10_000_101;

    fn aplicar(preparo: &str, onde: Onde, time: &[(u32, u32)]) -> (Estado, String) {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
        let mut player = player.lock().unwrap();
        if !preparo.is_empty() {
            player.read_texts("Principal", preparo).unwrap();
        }
        let mut aplicar = Aplicar::novo(onde, time.to_vec());
        let comeco = Instant::now();
        for vez in 0..2000 {
            aplicar.andar(&mut player, false, comeco + Duration::from_millis(300) * vez);
            if aplicar.acabou() {
                return (aplicar.estado, player.read_texts("Principal", "registro(0)").unwrap().remove(0));
            }
            player.run_frame();
        }
        panic!("não acabou");
    }

    const NOVO: [(u32, u32); 4] = [(EU, 2), (20, 8), (50, 5), (60, 1)];

    #[test]
    fn todo_time_chega_ao_alvo_sem_casa_ocupada() {
        // De todo jeito de pôr quatro em nove casas para um alvo com dois que ficam e dois novos.
        let alvo = [(0, 2), (2, 8), (5, 5), (6, 1)];
        for sorte in 0..9_u32.pow(4) {
            let casas: Vec<_> = (0..4).map(|i| sorte / 9_u32.pow(i) % 9).collect();
            // O principal, que é o 0, nunca sai: só muda de casa.
            for quem in [[0, 2, 3, 4], [0, 2, 5, 6]] {
                let mut time: Vec<_> = quem.into_iter().zip(casas.iter().copied()).collect();
                if (0..4).any(|i| casas[..i].contains(&casas[i])) {
                    continue;
                }
                let mut passos = 0;
                while let Some(passo) = proximo(&time, &alvo) {
                    if let Passo::Por((_, casa)) = passo {
                        assert!(time.iter().all(|posto| posto.1 != casa), "{time:?} {passo:?}");
                    }
                    assert!(!matches!(passo, Passo::Tirar((0, _))));
                    time = passo.feito_em(&time);
                    passos += 1;
                    assert!(passos <= 8, "{casas:?}");
                }
                assert_eq!(time, arrumar(alvo.to_vec()));
            }
        }
    }

    #[test]
    fn troca_no_jogo() {
        let (estado, registro) = aplicar("", Onde::Normal, &NOVO);
        assert_eq!(estado, Estado::Feito("Formação aplicada no jogo.".into()));
        // Saem o 30 e o 40; o principal e o 20 estavam um na casa do outro.
        assert_eq!(registro, "tudo:1 ve:0 tira:3:0 tira:4:0 poe:0:0:0 poe:2:8:0 poe:0:2:0 poe:5:5:0 poe:6:1:0 ve:0 tudo:1 | 0:2 2:8 5:5 6:1");
        // Já aplicada: não pede nada além de ver.
        let (estado, registro) = aplicar("", Onde::Normal, &[(EU, 8), (20, 2), (30, 5), (40, 1)]);
        assert!(matches!(estado, Estado::Feito(_)));
        assert_eq!(registro, "tudo:1 ve:0 ve:0 tudo:1 | 0:8 2:2 3:5 4:1");
    }

    #[test]
    fn no_apice_mexe_so_na_formacao_dele() {
        let (estado, registro) = aplicar("", Onde::Apice(1), &NOVO);
        assert!(matches!(estado, Estado::Feito(_)), "{estado:?}");
        assert!(registro.starts_with("tudo:24 ve:27 tira:3:27 "), "{registro}");
        assert!(!registro.contains(":0 ve"), "{registro}");
        // Com outro tema as regras são outras.
        let (estado, registro) = aplicar("tema(1)", Onde::Apice(1), &NOVO);
        assert!(matches!(estado, Estado::Erro(motivo) if motivo.contains("outro tema")));
        assert!(!registro.contains("tira"), "{registro}");
        assert!(matches!(aplicar("tema(102)", Onde::Apice(1), &NOVO).0, Estado::Feito(_)));
        let (estado, registro) = aplicar("tema(101)", Onde::Apice(1), &NOVO);
        assert!(matches!(estado, Estado::Erro(motivo) if motivo.contains("outra patente")));
        assert!(!registro.contains("tira"), "{registro}");
        // Lá o time pode começar vazio; na normal isso é o jogo sem responder direito.
        let (estado, registro) = aplicar("esvaziar(0)", Onde::Apice(1), &NOVO);
        assert!(matches!(estado, Estado::Feito(_)), "{estado:?}");
        assert!(registro.ends_with("| 0:2 2:8 5:5 6:1"), "{registro}");
        assert!(matches!(aplicar("esvaziar(0)", Onde::Normal, &NOVO).0, Estado::Erro(_)));
    }

    #[test]
    fn devolve_a_de_antes_se_o_jogo_recusar() {
        for vez in 1..=7 {
            let (estado, registro) = aplicar(&format!("recusar({vez})"), Onde::Normal, &NOVO);
            assert_eq!(estado, Estado::Erro("O jogo recusou uma das trocas. Sua formação voltou a ser a de antes.".into()));
            assert!(registro.ends_with("| 0:8 2:2 3:5 4:1"), "{vez}: {registro}");
        }
        // Se nem a volta ele aceita, diz para conferir.
        let (estado, _) = aplicar("travar(4)", Onde::Normal, &NOVO);
        assert!(matches!(estado, Estado::Erro(motivo) if motivo.contains("também a volta")));
    }

    #[test]
    fn segue_quando_so_a_resposta_se_perde() {
        for vez in 1..=7 {
            let (estado, registro) = aplicar(&format!("perder({vez})"), Onde::Normal, &NOVO);
            assert!(matches!(estado, Estado::Feito(_)), "{vez}: {estado:?}");
            assert!(registro.ends_with("| 0:2 2:8 5:5 6:1"), "{vez}: {registro}");
        }
        let (estado, _) = aplicar("calar(4)", Onde::Normal, &NOVO);
        assert!(matches!(estado, Estado::Erro(motivo) if motivo.contains("Confira a formação")));
        let (estado, registro) = aplicar("calar(0)", Onde::Normal, &NOVO);
        assert!(matches!(estado, Estado::Erro(motivo) if motivo.contains("Não mudei nada")));
        assert!(registro.ends_with("| 0:8 2:2 3:5 4:1"));
    }

    /// Se o jogo cai ou uma luta abre, só diz que não mudou nada quando é verdade.
    #[test]
    fn avisa_quando_para_no_meio() {
        for parada in (0..60).step_by(3) {
            for preparo in ["", "perder(1)", "perder(4)"] {
                let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
                let mut player = player.lock().unwrap();
                if !preparo.is_empty() {
                    player.read_texts("Principal", preparo).unwrap();
                }
                let mut aplicar = Aplicar::novo(Onde::Normal, NOVO.to_vec());
                let agora = Instant::now();
                for _ in 0..parada {
                    aplicar.andar(&mut player, false, agora);
                    player.run_frame();
                }
                if aplicar.acabou() {
                    continue;
                }
                let casas = |player: &mut Player| player.read_texts("Principal", "registro(0)").unwrap()[0].split_once("| ").unwrap().1.to_owned();
                let inteira = |casas: &str| casas == "0:8 2:2 3:5 4:1" || casas == "0:2 2:8 5:5 6:1";
                assert!(inteira(&casas(&mut player)) || aplicar.interrompida().is_some(), "{parada} {preparo}");
                for _ in 0..4 {
                    aplicar.andar(&mut player, true, agora);
                    player.run_frame();
                }
                if let Estado::Erro(motivo) = &aplicar.estado
                    && motivo.contains("Não mudei nada")
                {
                    assert_eq!(casas(&mut player), "0:8 2:2 3:5 4:1", "{parada} {preparo}");
                }
            }
        }
    }

    #[test]
    fn nao_comeca_o_que_nao_da_para_terminar() {
        for time in [
            &NOVO[..3],
            &[(EU, 2), (20, 2), (50, 5), (60, 1)],
            &[(70, 2), (20, 8), (50, 5), (60, 1)],
            // Não está na conta, ocupa quatro casas, ou é repetido.
            &[(EU, 2), (20, 8), (50, 5), (999, 1)],
            &[(EU, 2), (20, 8), (50, 5), (80, 1)],
            &[(EU, 2), (20, 8), (50, 5), (50, 1)],
        ] {
            let (estado, registro) = aplicar("", Onde::Normal, time);
            assert!(matches!(estado, Estado::Erro(_)), "{time:?}");
            assert!(!registro.contains("tira") && !registro.contains("poe"), "{registro}");
        }
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
        let mut aplicar = Aplicar::novo(Onde::Normal, NOVO.to_vec());
        aplicar.andar(&mut player.lock().unwrap(), true, Instant::now());
        assert_eq!(aplicar.estado, Estado::Erro("Saia da luta e toque de novo. Não mudei nada.".into()));
    }

    #[test]
    fn avisa_se_a_ordem_do_jogo_for_outra() {
        let (estado, registro) = aplicar("inverter(0)", Onde::Normal, &NOVO);
        assert!(matches!(estado, Estado::Erro(motivo) if motivo.contains("ordem de ação")));
        assert!(!registro.contains("tira"), "{registro}");
    }
}
