//! Põe no jogo a formação que a melhor comp sugere, com o mesmo comando de quando se arrasta um ninja: um de cada
//! vez, conferindo a resposta. Se o jogo recusar algum no meio, devolve os que estavam. Depois, se o jogador quiser,
//! deixa o resto pronto, uma etapa de cada vez: um problema em uma não desfaz a formação nem para as outras.

mod ajuda;
mod encaixe;
mod equipamentos;
mod links;
mod mensagem;
mod rotina;
mod talentos;
mod tatica;
mod tesouros;

use crate::comp::{TAMANHO_DO_TIME, principal, vez_da_casa};
use ruffle_core::{Argument, HeldObject, Player};
use serde::Serialize;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use talentos::Troca;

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

/// `TalentSkillTypeDef.THEME_SEASON`: o Teste do Ápice tem talentos só dele.
pub const PAGINA_DO_APICE: f64 = 19.0;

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

/// Um ninja do time: o número na conta e o da ficha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vez {
    pub quem: u32,
    pub id: u32,
    /// Os da mesma série são o mesmo personagem; 0 é nenhuma.
    pub serie: Option<u32>,
}

/// O que vem depois da formação.
pub trait Etapa {
    /// Com o artigo: "os talentos".
    fn nome(&self) -> &'static str;
    /// Nada enquanto não acaba; depois, o que dizer. O texto completa uma frase. A `ordem` é a de ação.
    fn andar(&mut self, player: &mut Player, agora: Instant, ordem: &[Vez]) -> Option<Result<String, String>>;
    /// Se já pode ter mudado algo que ainda não foi conferido.
    fn no_ar(&self) -> bool;
    /// Quantas moedas o jogador deixou gastar até agora nesta etapa.
    fn pode_gastar(&self) -> f64 {
        0.0
    }
    /// Desfaz o que preparou para trocar mensagens. Chamada quando acaba e quando é abandonada.
    fn largar(&mut self, _: &mut Player) {}
}

/// O que fazer depois da formação, pelo `para_o_resto` da sugestão: os talentos, a invocação, a tática e a ajuda ninja,
/// separados por ponto e vírgula. Vazio não mexe em mais nada.
pub fn etapas(onde: Onde, resto: &str) -> Vec<Box<dyn Etapa>> {
    if resto.is_empty() {
        return Vec::new();
    }
    let mut partes = resto.split(';');
    let mut parte = || partes.next().unwrap_or_default();
    let (talentos, invocacao, nome, qual) = (parte(), parte(), parte(), parte());
    let talentos: Vec<u32> = talentos.split(',').filter_map(|id| id.parse().ok()).collect();
    let mut etapas: Vec<Box<dyn Etapa>> = Vec::new();
    if !talentos.is_empty() {
        etapas.push(Box::new(Troca::nova(onde, talentos, invocacao.parse().ok())));
    }
    // No Teste do Ápice não há tática nem ajuda, todos têm os mesmos atributos e os ninjas são emprestados. Ele tem um
    // conjunto de tesouros só dele, mas ainda não se sabe se vale e se não mexe nos outros.
    if onde == Onde::Normal {
        if !nome.is_empty() {
            etapas.push(Box::new(tatica::Tatica::nova(nome.to_owned())));
        }
        if let Ok(qual) = qual.parse() {
            etapas.push(Box::new(ajuda::Ajuda::nova(qual)));
        }
        etapas.push(Box::new(equipamentos::Equipamentos::novos()));
        etapas.push(Box::new(links::Links::novos()));
        etapas.push(Box::new(tesouros::Tesouros::novos()));
    }
    etapas
}

/// O que o jogador tem para gastar. Nada daqui deve custar, mas só o servidor sabe: se algo baixar, para.
const CARTEIRA: [(&str, &str); 3] = [("money", "moedas"), ("yuanbao", "lingotes"), ("dianquan", "cupons")];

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

/// Como foi cada parte da troca, para a tela mostrar em lista.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Como {
    Espera,
    Andando,
    Certo,
    Falhou,
    /// Parou depois de pedir algo ao jogo e antes de conferir.
    Confira,
    /// Parou antes de chegar nela.
    Faltou,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Parte {
    pub nome: String,
    pub como: Como,
    pub texto: String,
}

impl Parte {
    fn nova(nome: &str, como: Como, texto: &str) -> Self {
        // "os talentos" vira "Talentos".
        let nome = nome.split_once(' ').map_or(nome, |(_, nome)| nome);
        Self { nome: maiuscula(nome), como, texto: maiuscula(&enxuto(nome, texto, como == Como::Certo)) }
    }
}

/// A linha da tela já diz o nome da parte e se deu certo: fica só o que houver a mais, sem ponto no fim.
fn enxuto(nome: &str, texto: &str, certo: bool) -> String {
    const ANTES: [&str; 17] =
        ["para os", "para as", "para o", "para a", "dos", "das", "do", "da", "nos", "nas", "no", "na", "os", "as", "o", "a", "de"];
    let mut texto = format!(" {}", texto.trim_end_matches('.'));
    if let Some(ja) = texto.find(" já er") {
        texto.drain(..ja);
    }
    for antes in ANTES {
        // No fim da frase o nome faz falta: "o jogo não mostrou a árvore". E quando deu certo só se repete no começo.
        let repetido = format!(" {antes} {nome}");
        if let Some(onde) = texto.find(&repetido).filter(|onde| *onde == 0 || !certo && onde + repetido.len() < texto.len()) {
            texto.replace_range(onde..onde + repetido.len(), "");
        }
    }
    let texto = texto.replacen(" da formação também", "", 1).replacen(" também", "", 1);
    let texto = texto.trim_start_matches([' ', ',', ';', ':']);
    texto.strip_prefix("e a ").map_or(texto.to_owned(), |resto| format!("com a {resto}"))
}

fn maiuscula(texto: &str) -> String {
    let mut letras = texto.chars();
    letras.next().map_or(String::new(), |primeira| primeira.to_uppercase().chain(letras).collect())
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
    /// A formação já está no jogo, com isto a dizer; faltam as etapas.
    Resto(String),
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
    etapas: VecDeque<Box<dyn Etapa>>,
    /// Quem age primeiro vem primeiro.
    ordem: Vec<Vez>,
    /// O máximo que havia na carteira desde o começo das etapas.
    carteira: Vec<Option<f64>>,
    /// As moedas que as etapas que já acabaram podiam gastar.
    permitido: f64,
    /// Se é a rotina diária, que não mexe na formação.
    rotina: bool,
    /// As partes que já acabaram ou que não vão mais acontecer.
    partes: Vec<Parte>,
    /// Por que parou antes do fim, se não foi por uma das partes.
    parou: Option<String>,
    pub estado: Estado,
}

impl Aplicar {
    /// As `etapas` só começam se a formação der certo.
    pub fn novo(onde: Onde, time: Vec<(u32, u32)>, etapas: Vec<Box<dyn Etapa>>) -> Self {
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
            etapas: etapas.into(),
            ordem: Vec::new(),
            carteira: Vec::new(),
            permitido: 0.0,
            rotina: false,
            partes: Vec::new(),
            parou: None,
            estado,
        }
    }

    /// A rotina diária, com os itens marcados separados por vírgula: só etapas, sem mexer na formação.
    pub fn rotina(marcados: &str) -> Self {
        let mut rotina = Self::novo(Onde::Normal, Vec::new(), rotina::etapas(marcados));
        rotina.rotina = true;
        if rotina.etapas.is_empty() {
            rotina.estado = Estado::Erro("Escolha o que fazer.".into());
        } else {
            rotina.seguir(String::new());
        }
        rotina
    }

    pub fn acabou(&self) -> bool {
        !matches!(self.estado, Estado::Andamento(_))
    }

    /// O estado com cada parte, para a tela.
    pub fn relato(&self) -> serde_json::Value {
        let mut partes = self.partes.clone();
        match &self.estado {
            _ if self.rotina => {}
            Estado::Erro(motivo) => partes.push(Parte::nova("a formação", Como::Falhou, motivo)),
            _ if partes.is_empty() => partes.push(Parte::nova("a formação", Como::Andando, "")),
            _ => {}
        }
        let no_resto = matches!(self.fase, Fase::Resto(_));
        for (i, etapa) in self.etapas.iter().enumerate() {
            let como = if self.acabou() { Como::Faltou } else if no_resto && i == 0 { Como::Andando } else { Como::Espera };
            partes.push(Parte::nova(etapa.nome(), como, ""));
        }
        let mut tudo = serde_json::json!(self.estado);
        tudo["partes"] = serde_json::json!(partes);
        tudo["parou"] = serde_json::json!(self.parou);
        tudo
    }

    /// Desiste das etapas que faltam.
    fn abandonar(&mut self, player: &mut Player) {
        for mut etapa in std::mem::take(&mut self.etapas) {
            let como = if etapa.no_ar() { Como::Confira } else { Como::Faltou };
            etapa.largar(player);
            self.partes.push(Parte::nova(etapa.nome(), como, ""));
        }
    }

    /// Se a formação pode não ser mais a de antes. Um comando sem resposta conta.
    fn mexeu(&self) -> bool {
        let sem_resposta = matches!(self.fase, Fase::Relendo(_)) || matches!(self.fase, Fase::Mexendo(_)) && self.pedido.is_some();
        self.agora != self.antes || sem_resposta
    }

    /// O que dizer se o jogo caiu agora; nada se a formação está inteira.
    pub fn interrompida(&self) -> Option<String> {
        let formacao_pronta = match &self.fase {
            Fase::Resto(_) | Fase::Renovando(Estado::Feito(_)) => true,
            Fase::Conferindo => self.voltando.is_none(),
            _ => false,
        };
        if let (Some(etapa), true, false) = (self.etapas.front(), formacao_pronta, self.acabou()) {
            let faltam = self.faltam();
            return Some(if self.rotina {
                format!("A rotina parou no meio, e faltou conferir ou fazer: {faltam}.")
            } else if etapa.no_ar() {
                format!("A formação foi aplicada, mas o jogo caiu no meio do resto. Confira antes de lutar: {faltam}.")
            } else {
                format!("A formação foi aplicada, mas {faltam} não: o jogo caiu antes.")
            });
        }
        let no_meio = !self.acabou() && self.agora != self.alvo && self.mexeu();
        no_meio.then(|| "A troca da formação parou no meio: confira a formação no jogo antes de lutar.".into())
    }

    /// "os talentos, a tática e os equipamentos".
    fn faltam(&self) -> String {
        let nomes: Vec<_> = self.etapas.iter().map(|etapa| etapa.nome()).collect();
        match &nomes[..] {
            [] => String::new(),
            [um] => (*um).to_owned(),
            [varios @ .., ultimo] => format!("{} e {ultimo}", varios.join(", ")),
        }
    }

    /// A etapa da vez acabou: guarda o que ela disse e passa à próxima.
    fn passar(&mut self, player: &mut Player, mut feito: String, resultado: Result<String, String>) {
        if let Some(etapa) = self.etapas.front() {
            let nome = etapa.nome();
            self.partes.push(match &resultado {
                Ok(texto) => Parte::nova(nome, Como::Certo, texto),
                Err(motivo) => Parte::nova(nome, Como::Falhou, motivo),
            });
        }
        let senha = resultado.as_ref().is_err_and(|motivo| motivo.contains(mensagem::PEDIU_SENHA));
        feito += &match resultado {
            Ok(texto) => format!(" E {texto}."),
            Err(motivo) => {
                tracing::warn!("Aplicar: {motivo}");
                format!(" Mas {motivo}.")
            }
        };
        if let Some(mut etapa) = self.etapas.pop_front() {
            self.permitido += etapa.pode_gastar();
            etapa.largar(player);
        }
        if let Some(gastou) = self.gastou(player) {
            feito += &gastou;
            self.parou = Some(gastou.trim().to_owned());
            self.abandonar(player);
        } else if senha && !self.etapas.is_empty() {
            feito += &format!(" Faltou trocar {}.", self.faltam());
            self.abandonar(player);
        }
        self.seguir(feito);
    }

    /// O que dizer se a carteira baixou mais do que o jogador deixou.
    fn gastou(&mut self, player: &mut Player) -> Option<String> {
        let agora = carteira(player);
        let permitido = self.permitido + self.etapas.front().map_or(0.0, |etapa| etapa.pode_gastar());
        let gastou = CARTEIRA.iter().zip(self.carteira.iter().zip(&agora)).find_map(|((campo, nome), (antes, agora))| {
            let gastou = (*antes)? - (*agora)? - if *campo == "money" { permitido } else { 0.0 };
            (gastou > 0.0).then(|| format!("{gastou} {nome}"))
        });
        // Um prêmio que chegou não pode esconder uma cobrança de depois. Já com uma compra no meio, a baixa dela pode não
        // ter chegado ainda, e contar o que há agora daria alarme falso.
        if permitido == 0.0 {
            self.carteira = self.carteira.iter().zip(&agora).map(|(antes, agora)| antes.zip(*agora).map(|(a, b)| a.max(b)).or(*antes).or(*agora)).collect();
        }
        let gastou = gastou?;
        tracing::warn!("Aplicar: a carteira foi de {:?} para {agora:?}", self.carteira);
        Some(format!(" Parei: sua conta baixou {gastou}, e isto não devia custar nada. Me mande o relatório."))
    }

    fn seguir(&mut self, feito: String) {
        self.estado = match self.etapas.front() {
            None => Estado::Feito(feito),
            Some(etapa) => {
                let andamento = Estado::Andamento(format!("Arrumando {}…", etapa.nome()));
                self.fase = Fase::Resto(feito);
                andamento
            }
        };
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
        if self.rotina && self.carteira.is_empty() {
            self.carteira = carteira(player);
        }
        // Mexer na formação com uma luta aberta o servidor pode recusar ou, pior, aceitar pela metade.
        if em_luta {
            match &self.fase {
                Fase::Renovando(fim) if self.etapas.is_empty() || !matches!(fim, Estado::Feito(_)) => {
                    self.estado = fim.clone();
                    return;
                }
                Fase::Renovando(Estado::Feito(feito)) | Fase::Resto(feito) => {
                    let no_ar = self.etapas.front().is_some_and(|etapa| etapa.no_ar());
                    let o_que = if no_ar { "confira" } else { "faltou trocar" };
                    if self.partes.is_empty() && !self.rotina {
                        self.partes.push(Parte::nova("a formação", Como::Certo, ""));
                    }
                    self.estado = Estado::Feito(format!("{feito} Uma luta abriu antes do fim: {o_que} {}.", self.faltam()));
                    self.parou = Some("Uma luta abriu antes do fim.".into());
                    self.abandonar(player);
                    return;
                }
                _ => {}
            }
            return self.falhar(if self.mexeu() {
                "Uma luta abriu no meio e parei. Confira a formação no jogo antes da próxima."
            } else {
                "Saia da luta e toque de novo. Não mudei nada."
            });
        }
        if let (Fase::Resto(feito), Some(etapa)) = (&self.fase, self.etapas.front()) {
            // Antes de cada passo, e não no fim da etapa: no máximo uma troca foi cobrada.
            let (nome, feito) = (etapa.nome(), feito.clone());
            if let Some(gastou) = self.gastou(player) {
                self.estado = Estado::Feito(format!("{feito}{gastou} Confira {nome} no jogo."));
                self.parou = Some(gastou.trim().to_owned());
                self.abandonar(player);
            } else if let Some(resultado) = self.etapas.front_mut().and_then(|etapa| etapa.andar(player, agora, &self.ordem)) {
                self.passar(player, feito, resultado);
            }
            return;
        }
        let formacao = Argument::Number(self.onde.formacao());
        let numero = |valor: u32| Argument::Number(f64::from(valor));
        let (classe, argumentos) = match &self.fase {
            // Sem etapas, esta fase não começa.
            Fase::Resto(_) => return,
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
            (None, Fase::Renovando(fim)) => {
                let fim = fim.clone();
                self.concluir(player, fim);
            }
            (None, _) if !self.mexeu() => self.falhar("O jogo não aceitou o pedido. Entre na sua conta e tente de novo."),
            (None, _) => self.falhar("O jogo parou de aceitar os pedidos. Confira a formação no jogo."),
        }
    }

    fn chegou(&mut self, player: &mut Player, pedido: &HeldObject, resposta: Option<bool>) {
        let certo = resposta == Some(true);
        match self.fase.clone() {
            Fase::Lendo if certo => {
                for lista in ["packageNinjas", "storageNinjas"] {
                    self.ninjas.extend(ler(player, pedido, lista, &["id", "sequence", "cfg.occupyWidth", "cfg.occupyHeight", "cfg.ninjaSeries"]));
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
            Fase::Renovando(fim) => self.concluir(player, fim),
            Fase::Resto(_) => {}
        }
    }

    fn concluir(&mut self, player: &mut Player, fim: Estado) {
        match fim {
            Estado::Feito(feito) => {
                self.carteira = carteira(player);
                let texto = feito.strip_prefix("Formação aplicada").unwrap_or_default();
                self.partes.push(Parte::nova("a formação", Como::Certo, texto.trim_start_matches(" no jogo.").trim_start_matches([' ', ','])));
                self.seguir(feito);
            }
            fim => self.estado = fim,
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
            // O jogo dá aos dois comandos o mesmo ninja; a série só vem na lista da conta.
            let serie = todos.iter().find(e_ele).and_then(|dados| dados[4]);
            self.ordem.push(Vez { quem, id: *id, serie });
        }
        let casa_de = |quem: u32| alvo.iter().find(|posto| posto.0 == quem).map(|posto| vez_da_casa(posto.1 as usize));
        self.ordem.sort_by_key(|vez| casa_de(vez.quem));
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

fn carteira(player: &mut Player) -> Vec<Option<f64>> {
    let lida = player.read_list("base::ApplicationData", "singleton.selfInfo", &CARTEIRA.map(|(campo, _)| campo)).unwrap_or_default();
    (0..CARTEIRA.len()).map(|i| lida.first()?.get(i)?.first().copied()).collect()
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
        let mut aplicar = Aplicar::novo(onde, time.to_vec(), Vec::new());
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
    fn a_lista_nao_repete_o_que_a_linha_ja_diz() {
        let certo = |nome, texto| Parte::nova(nome, Como::Certo, texto).texto;
        assert_eq!(certo("os talentos", "os talentos também"), "");
        assert_eq!(certo("os talentos", "os talentos e a invocação também"), "Com a invocação");
        assert_eq!(certo("os talentos", "os talentos e a invocação já eram estes"), "Já eram estes");
        assert_eq!(certo("os talentos", "os talentos também; a invocação não: não pode"), "A invocação não: não pode");
        assert_eq!(certo("a tática", "a tática Vento também"), "Vento");
        assert_eq!(certo("os equipamentos", "os equipamentos já eram os melhores de cada um"), "Já eram os melhores de cada um");
        assert_eq!(certo("os tesouros", "os tesouros da formação também, o melhor com quem age primeiro"), "O melhor com quem age primeiro");
        let falhou = |nome, texto| Parte::nova(nome, Como::Falhou, texto).texto;
        assert_eq!(falhou("a ajuda ninja", "o jogo recusou a ajuda ninja: não pode"), "O jogo recusou: não pode");
        assert_eq!(falhou("os talentos", "não mexi nos talentos: um não é da sua classe. Monte a comp de novo"), "Não mexi: um não é da sua classe. Monte a comp de novo");
        assert_eq!(falhou("os talentos", "o jogo pediu a segunda senha para os talentos: digite no jogo e tente de novo"), "O jogo pediu a segunda senha: digite no jogo e tente de novo");
        assert_eq!(falhou("a formação", "O jogo recusou a troca e também a volta. Confira a formação no jogo."), "O jogo recusou a troca e a volta. Confira no jogo");
        assert_eq!(falhou("a árvore", "o jogo não mostrou a árvore"), "O jogo não mostrou a árvore");
    }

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
                let mut aplicar = Aplicar::novo(Onde::Normal, NOVO.to_vec(), Vec::new());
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
        let mut aplicar = Aplicar::novo(Onde::Normal, NOVO.to_vec(), Vec::new());
        aplicar.andar(&mut player.lock().unwrap(), true, Instant::now());
        assert_eq!(aplicar.estado, Estado::Erro("Saia da luta e toque de novo. Não mudei nada.".into()));
    }

    #[test]
    fn avisa_se_a_ordem_do_jogo_for_outra() {
        let (estado, registro) = aplicar("inverter(0)", Onde::Normal, &NOVO);
        assert!(matches!(estado, Estado::Erro(motivo) if motivo.contains("ordem de ação")));
        assert!(!registro.contains("tira"), "{registro}");
    }

    /// Aplica a formação e os talentos; devolve o que disse e o que o servidor recebeu, com as duas páginas no fim.
    fn com_talentos(modo: u32, onde: Onde, talentos: &[u32], invocacao: Option<u32>) -> (String, String) {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
        let mut player = player.lock().unwrap();
        player.read_texts("Principal", &format!("modo({modo})")).unwrap();
        let troca = Troca::nova(onde, talentos.to_vec(), invocacao);
        let mut aplicar = Aplicar::novo(onde, NOVO.to_vec(), vec![Box::new(troca)]);
        let comeco = Instant::now();
        for vez in 0..2000 {
            aplicar.andar(&mut player, false, comeco + Duration::from_millis(300) * vez);
            if let Estado::Feito(texto) = &aplicar.estado {
                let texto = texto.strip_prefix("Formação aplicada no jogo. ").unwrap().to_owned();
                return (texto, player.read_texts("Principal", "talentos(0)").unwrap().remove(0));
            }
            assert!(!aplicar.acabou(), "{:?}", aplicar.estado);
            player.run_frame();
        }
        panic!("não acabou");
    }

    const QUER: [u32; 5] = [2, 13, 21, 32, 43];
    /// A quarta invocação, com o número da primeira classe; a conta é da segunda.
    const QUARTA: Option<u32> = Some(20_000_614);

    #[test]
    fn troca_os_talentos_so_da_pagina_certa() {
        let apice = Onde::Apice(1);
        let (texto, servidor) = com_talentos(0, apice, &QUER, QUARTA);
        assert_eq!(texto, "E os talentos e a invocação também.");
        assert_eq!(servidor, "19:Página:7:12012:20000004 | 000001 120124");
        // Na normal a invocação fica como está.
        let (texto, servidor) = com_talentos(0, Onde::Normal, &QUER, QUARTA);
        assert_eq!(texto, "E os talentos também.");
        assert_eq!(servidor, "1:Página:7:12012:0 | 120121 000001");
        // O que já está certo não é enviado, e a linha que falta fica como está.
        let (texto, servidor) = com_talentos(0, apice, &[1, 11, 21], Some(20_000_611));
        assert_eq!((&*texto, &*servidor), ("E os talentos e a invocação já eram estes.", " | 000001 000001"));
        assert_eq!(com_talentos(0, apice, &[2], None).1, "19:Página:7:10000:0 | 000001 100001");
    }

    #[test]
    fn nao_envia_talento_que_nao_pode() {
        for (modo, talentos) in [(0, &[4][..]), (0, &[99]), (0, &[0]), (8, &QUER), (9, &QUER)] {
            let (texto, servidor) = com_talentos(modo, Onde::Apice(1), talentos, QUARTA);
            assert!(texto.starts_with("Mas ") && texto.contains("não mexi n"), "{texto}");
            assert_eq!(servidor, " | 000001 000001");
        }
    }

    #[test]
    fn diz_a_verdade_quando_o_servidor_nao_faz() {
        for (modo, diz, servidor) in [
            (1, "Mas o jogo não trocou os talentos: confira no jogo.", "19:Página:7:12012:20000004 | 000001 000001"),
            // Só a resposta se perdeu.
            (2, "E os talentos e a invocação também.", "19:Página:7:12012:20000004 | 000001 120124"),
            (3, "Mas o jogo não trocou os talentos: confira no jogo.", "19:Página:7:12012:20000004 | 000001 000001"),
            (4, "E os talentos também; confira a invocação, que o jogo não mostrou.", "19:Página:7:12012:20000004 | 000001 120124"),
            (5, "E os talentos também; a invocação não: não pode.", "19:Página:7:12012:20000004 19:Página:7:12012:0 | 000001 120121"),
            (6, "Mas o jogo pediu a segunda senha para os talentos: digite no jogo e tente de novo.", "19:Página:7:12012:20000004 | 000001 000001"),
            (7, "Mas o jogo recusou os talentos: erro 9.", "19:Página:7:12012:20000004 19:Página:7:12012:0 | 000001 000001"),
        ] {
            assert_eq!(com_talentos(modo, Onde::Apice(1), &QUER, QUARTA), (diz.to_owned(), servidor.to_owned()), "{modo}");
        }
    }

    #[test]
    fn talentos_so_depois_da_formacao() {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
        let mut player = player.lock().unwrap();
        player.read_texts("Principal", "recusar(2)").unwrap();
        let mut aplicar = Aplicar::novo(Onde::Normal, NOVO.to_vec(), vec![Box::new(Troca::nova(Onde::Normal, QUER.to_vec(), None))]);
        while !aplicar.acabou() {
            aplicar.andar(&mut player, false, Instant::now());
            player.run_frame();
        }
        assert!(matches!(aplicar.estado, Estado::Erro(_)));
        assert_eq!(player.read_texts("Principal", "talentos(0)").unwrap(), [" | 000001 000001"]);

        // Uma luta que abre no meio para tudo, e o texto diz se já tinha enviado.
        let mut vistos = [false; 2];
        for parada in 0..80 {
            let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
            let mut player = player.lock().unwrap();
            let mut aplicar = Aplicar::novo(Onde::Normal, NOVO.to_vec(), vec![Box::new(Troca::nova(Onde::Normal, QUER.to_vec(), None))]);
            let agora = Instant::now();
            for _ in 0..parada {
                aplicar.andar(&mut player, false, agora);
                player.run_frame();
            }
            if aplicar.acabou() || !matches!(aplicar.fase, Fase::Resto(_) | Fase::Renovando(Estado::Feito(_))) {
                // Conferindo, a formação já está lá e os talentos não.
                assert!(aplicar.fase != Fase::Conferindo || aplicar.interrompida().unwrap().contains("os talentos não"));
                continue;
            }
            let trocou = player.read_texts("Principal", "talentos(0)").unwrap()[0] != " | 000001 000001";
            let aviso = aplicar.interrompida().unwrap();
            // A resposta que já vinha é lida antes de parar.
            for _ in 0..4 {
                aplicar.andar(&mut player, true, agora);
                player.run_frame();
            }
            let Estado::Feito(texto) = &aplicar.estado else { panic!("{:?}", aplicar.estado) };
            if trocou {
                assert!(texto.contains("confira os talentos") && aviso.contains("Confira"), "{texto} {aviso}");
            }
            vistos[usize::from(trocou)] = true;
        }
        assert_eq!(vistos, [true; 2]);
    }

    const RESTO: &str = "2,13,21,32,43;;Vento;7";

    /// Aplica tudo com uma falha imitada; devolve o que disse, o que o servidor recebeu e como ficou.
    fn com_tudo(falha: u32, onde: Onde) -> (String, String, String) {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
        let mut player = player.lock().unwrap();
        player.read_texts("Principal", &format!("falhar({falha})")).unwrap();
        let mut aplicar = Aplicar::novo(onde, NOVO.to_vec(), etapas(onde, RESTO));
        let comeco = Instant::now();
        for vez in 0..4000 {
            aplicar.andar(&mut player, false, comeco + Duration::from_millis(300) * vez);
            if let Estado::Feito(texto) = &aplicar.estado {
                let texto = texto.strip_prefix("Formação aplicada no jogo. ").unwrap().to_owned();
                let registro = player.read_texts("Principal", "resto(0)").unwrap().remove(0);
                let (feitos, ficou) = registro.split_once(" | ").unwrap();
                assert_eq!(player.read_texts("Principal", "ouvintes(0)").unwrap(), ["0"], "{falha}");
                return (texto, feitos.to_owned(), ficou.to_owned());
            }
            assert!(!aplicar.acabou(), "{:?}", aplicar.estado);
            player.run_frame();
        }
        panic!("não acabou: {falha} {:?}", aplicar.estado);
    }

    /// Como ficam a tática e a ajuda, as peças, os links e os tesouros quando tudo dá certo, e como estavam.
    const PRONTO: [&str; 4] = [
        "3 | 7",
        "13=2 14=6 15=5 25=0 9007199254740993=3 9007199254740995=0",
        "14700001=0:0 14700002=0:1 14700003=0:2 14700004=0:3 14700005=5:0 14700006=5:1",
        "101=2:1 102=0:0 103=5:2",
    ];
    const ANTES: [&str; 4] =
        ["2 | 5", "13=5 14=-1 15=-1 25=3 9007199254740993=0 9007199254740995=3", "14700001=3:0 14700006=0:2", "101=0:0 102=6:3"];

    #[test]
    fn deixa_tudo_pronto() {
        let (texto, feitos, ficou) = com_tudo(0, Onde::Normal);
        assert_eq!(
            texto,
            "E os talentos também. E a tática Vento também. E a ajuda ninja também. E os equipamentos também, os mais fortes com quem \
             age primeiro. E os Assist Links também, para proteger cada um do elemento em que é mais fraco (1 ninja de fora do \
             time cedeu cartas). E os tesouros da formação também, o melhor com quem age primeiro."
        );
        assert_eq!(ficou, PRONTO.join(" | "));
        // Os de fora do time, o 6 e o 3, ficam com o que sobrou.
        assert!(feitos.starts_with("tatica:3 ajuda:7 veste:0:9007199254740995 veste:0:25 veste:5:15 veste:2:13 veste:6:14 veste:3:"), "{feitos}");
        // No Teste do Ápice só os talentos.
        let (texto, feitos, ficou) = com_tudo(0, Onde::Apice(1));
        assert_eq!((&*texto, &*feitos, ficou), ("E os talentos também.", "", ANTES.join(" | ")));
        assert!(etapas(Onde::Normal, "").is_empty());
    }

    /// O que a tela mostra de cada parte, do começo ao fim.
    #[test]
    fn a_lista_diz_como_foi_cada_parte() {
        let ver = |falha: u32| {
            let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
            let mut player = player.lock().unwrap();
            player.read_texts("Principal", &format!("falhar({falha})")).unwrap();
            let mut aplicar = Aplicar::novo(Onde::Normal, NOVO.to_vec(), etapas(Onde::Normal, RESTO));
            let comeco = Instant::now();
            let como = |relato: &serde_json::Value| relato["partes"].as_array().unwrap().iter().map(|parte| parte["como"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
            assert_eq!(como(&aplicar.relato()), ["andando", "espera", "espera", "espera", "espera", "espera", "espera"]);
            for vez in 0..4000 {
                aplicar.andar(&mut player, false, comeco + Duration::from_millis(300) * vez);
                assert_eq!(como(&aplicar.relato()).len(), 7);
                if aplicar.acabou() {
                    return (como(&aplicar.relato()), aplicar.relato());
                }
                player.run_frame();
            }
            panic!("não acabou: {falha}");
        };
        let (como, relato) = ver(0);
        assert_eq!(como, ["certo"; 7]);
        let textos: Vec<_> = relato["partes"].as_array().unwrap().iter().map(|parte| format!("{}: {}", parte["nome"].as_str().unwrap(), parte["texto"].as_str().unwrap())).collect();
        assert_eq!(textos[..5], ["Formação: ", "Talentos: ", "Tática: Vento", "Ajuda ninja: ", "Equipamentos: Os mais fortes com quem age primeiro"]);
        assert!(relato["parou"].is_null() && relato["feito"].is_string());
        // Recusada a tática, o resto segue; com a segunda senha, falta; com uma cobrança, diz por quê.
        assert_eq!(ver(11).0, ["certo", "certo", "falhou", "certo", "certo", "certo", "certo"]);
        assert_eq!(ver(24).0, ["certo", "certo", "certo", "falhou", "faltou", "faltou", "faltou"]);
        let (como, relato) = ver(37);
        assert!(como[4] != "espera" && como[5..] == ["faltou", "faltou"], "{como:?}");
        assert!(relato["parou"].as_str().unwrap().contains("30 moedas"));
    }

    /// Uma etapa que dá errado não estraga as outras, e a dela volta a ser como era ou é dita.
    #[test]
    fn cada_etapa_cuida_do_que_da_errado() {
        let certo = PRONTO.join(" | ");
        for (falha, diz, qual, ficou) in [
            (11, "recusou a tática Vento: não pode", 0, "2 | 7"),
            (13, "não confirmou a tática Vento", 0, "2 | 7"),
            (16, "não confirmou a tática Vento", 0, "2 | 7"),
            (18, "não mostrou as táticas, e não mexi nelas", 0, "2 | 7"),
            (21, "recusou a ajuda ninja: não pode", 0, "3 | 5"),
            (23, "não confirmou a ajuda ninja", 0, "3 | 5"),
            // Recusada uma peça, segue com a segunda melhor.
            (31, "E os equipamentos também", 1, "13=5 14=2 15=0 25=0 9007199254740993=6 9007199254740995=3"),
            (33, "E os equipamentos também", 1, "13=5 14=2 15=0 25=0 9007199254740993=6 9007199254740995=3"),
            (35, "recusou uma troca de equipamento e também a volta", 1, "13=5 14=-1 15=-1 25=3 9007199254740993=-1 9007199254740995=0"),
            (36, "o jogo não confirmou todos", 1, ANTES[1]),
            (38, "não mostrou os equipamentos, e não mexi neles", 1, ANTES[1]),
            (41, "e devolvi os que estavam", 2, ANTES[2]),
            (43, "e devolvi os que estavam", 2, ANTES[2]),
            (45, "e também a volta", 2, "14700006=0:2"),
            (46, "o jogo não confirmou todos", 2, ANTES[2]),
            (48, "não mostrou os Assist Links, e não mexi neles", 2, ANTES[2]),
            // A carta que o de fora cedeu volta para ele.
            (49, "e devolvi os que estavam", 2, ANTES[2]),
            (51, "eles estão como antes: não pode", 3, ANTES[3]),
            (53, "eles estão como antes: sem resposta", 3, ANTES[3]),
            (55, "e também a volta", 3, "102=6:3"),
            (56, "o jogo não confirmou todos", 3, ANTES[3]),
            (58, "não mostrou os tesouros, e não mexi neles", 3, ANTES[3]),
        ] {
            let (texto, _, no_fim) = com_tudo(falha, Onde::Normal);
            let mut esperado = PRONTO;
            esperado[qual] = ficou;
            assert_eq!(no_fim, esperado.join(" | "), "{falha}: {texto}");
            assert!(texto.contains(diz), "{falha}: {texto}");
        }
        // Só a resposta se perdeu: relê e segue sem repetir.
        for falha in [12, 22, 32, 42, 52] {
            assert_eq!(com_tudo(falha, Onde::Normal).2, certo, "{falha}");
        }
        for (etapa, faltou) in [(1, "a ajuda ninja, os equipamentos"), (2, "os equipamentos"), (3, "os Assist Links e os tesouros"), (4, "os tesouros")] {
            // A segunda senha para tudo, com um pedido só: cada outro abriria a janela de novo.
            let (texto, feitos, _) = com_tudo(etapa * 10 + 4, Onde::Normal);
            assert!(texto.contains("segunda senha") && texto.contains(&format!("Faltou trocar {faltou}")), "{texto}");
            let ja = [0, 1, 2, 8][etapa as usize - 1];
            assert_eq!(feitos.split(' ').count(), ja + 1, "{feitos}");
            // Se algo custou, para na primeira cobrança.
            let (texto, feitos, _) = com_tudo(etapa * 10 + 7, Onde::Normal);
            assert!(texto.contains("baixou 30 moedas"), "{texto}");
            assert_eq!(feitos.split(' ').count(), ja + 1, "{feitos}");
        }
    }

    const ROTINA: &str = "saudar,missoes,arvore,presentes,fontes,atividade";
    const TUDO_DO_DIA: &str = "casa sauda recebe-amigos recebe:0 envia:0:4 envia:1:1 colhe:2 rega devolve rega:4 rega:2 compra:1 compra:4 \
                               banho ensaboa ensaboa bau:2 bau:3";

    /// Faz a rotina com um preparo; devolve a lista da tela, por que parou e o que o servidor recebeu.
    fn rotina(marcados: &str, preparos: &[&str]) -> (Vec<String>, String, String) {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
        let mut player = player.lock().unwrap();
        for preparo in preparos {
            player.read_texts("Principal", preparo).unwrap();
        }
        let mut aplicar = Aplicar::rotina(marcados);
        let comeco = Instant::now();
        for vez in 0..4000 {
            aplicar.andar(&mut player, false, comeco + Duration::from_millis(300) * vez);
            if aplicar.acabou() {
                assert_eq!(player.read_texts("Principal", "ouvintes(0)").unwrap(), ["0"], "{preparos:?}");
                let relato = aplicar.relato();
                let texto = |parte: &serde_json::Value, qual: &str| parte[qual].as_str().unwrap_or_default().to_owned();
                let partes = relato["partes"].as_array().unwrap().iter();
                let partes = partes.map(|parte| format!("{} {}: {}", texto(parte, "nome"), texto(parte, "como"), texto(parte, "texto"))).collect();
                return (partes, texto(&relato, "parou"), player.read_texts("Principal", "rotina(0)").unwrap().remove(0));
            }
            player.run_frame();
        }
        panic!("não acabou: {preparos:?} {:?}", aplicar.estado);
    }

    #[test]
    fn a_rotina_faz_o_dia_inteiro() {
        let (partes, parou, feitos) = rotina(ROTINA, &[]);
        assert_eq!(partes, [
            "Ida para casa certo: Você está em casa",
            "Saudação certo: Saudei todos os que visitavam",
            "Missões certo: Recebi 1, recebi as que fiz para amigos, enviei 2",
            "Árvore certo: Colhi o prêmio, reguei a sua, reguei a de 2 amigos",
            "Presentes certo: Comprei 2 por 700 moedas, faltaram moedas",
            "Fontes certo: Ajudei 2 amigos; você está no banho: feche a tela das fontes quando quiser sair",
            "Atividade certo: Abri 2 baús",
        ]);
        assert_eq!((&*parou, &*feitos), ("", TUDO_DO_DIA));
        // Sem marcar os presentes, nada é comprado; e a atividade sozinha não sai da vila.
        assert!(!rotina("saudar,missoes,arvore,fontes,atividade", &[]).2.contains("compra"));
        assert_eq!(rotina("atividade", &[]).2, "bau:2 bau:3");
        assert_eq!(Aplicar::rotina("").estado, Estado::Erro("Escolha o que fazer.".into()));
    }

    #[test]
    fn a_rotina_de_um_dia_ja_feito_nao_muda_nada() {
        let (partes, _, feitos) = rotina(ROTINA, &["parado(0)"]);
        assert_eq!(feitos, "casa fecha-fontes");
        assert!(partes.iter().all(|parte| parte.contains(" certo: ")), "{partes:?}");
        for texto in ["Ninguém para saudar", "Todas já estavam", "Nada para regar", "Nenhum à venda", "energia já está cheia", "Nenhum baú"] {
            assert!(partes.iter().any(|parte| parte.contains(texto) || parte.contains(&texto.to_lowercase())), "{texto}: {partes:?}");
        }
    }

    /// Uma recusa ou um silêncio só atinge a parte dela, sem repetir o pedido.
    #[test]
    fn cada_parte_da_rotina_cuida_do_que_da_errado() {
        for (como, qual, parte, diz, some) in [
            ("recusa", 260_873, 1, "recusou: não pode", ""),
            ("cala", 260_873, 1, "não respondeu", ""),
            ("recusa", 199_425, 2, "recusou", "recebe-amigos recebe:0 envia:0:4 envia:1:1"),
            ("recusa", 199_427, 2, "recusou", "envia:0:4 envia:1:1"),
            ("recusa", 199_426, 2, "recusou: erro 9", "envia:1:1"),
            ("cala", 199_426, 2, "não respondeu", "envia:1:1"),
            ("recusa", 199_447, 3, "recusou", "rega devolve rega:4 rega:2"),
            ("cala", 199_441, 3, "não respondeu", "rega:4 rega:2"),
            ("cala", 199_440, 3, "não respondeu", "rega:2"),
            ("recusa", 260_871, 4, "recusou", "compra:4"),
            ("recusa", 2, 5, "não deixou entrar", "banho ensaboa ensaboa"),
            ("cala", 2, 5, "não confirmou o banho", "ensaboa ensaboa"),
            ("recusa", 251_138, 6, "recusou", "bau:2 bau:3"),
            ("recusa", 261_921, 6, "recusou", "bau:3"),
        ] {
            let (partes, parou, feitos) = rotina(ROTINA, &[&format!("estragar('{como}',{qual})")]);
            assert!(partes[parte].contains(diz), "{como} {qual}: {partes:?}");
            assert_eq!(partes.iter().filter(|parte| parte.contains(" certo: ")).count(), 6, "{como} {qual}: {partes:?}");
            assert_eq!(parou, "");
            let mut esperado: Vec<_> = TUDO_DO_DIA.split_whitespace().collect();
            esperado.retain(|feito| !some.split(' ').any(|outro| outro == *feito));
            assert_eq!(feitos, esperado.join(" "), "{como} {qual}");
        }
        // As árvores dos amigos podem ser recusadas uma a uma: desiste na terceira, e o que já fez vale.
        let (partes, _, feitos) = rotina("arvore", &["estragar('recusa',199440)"]);
        assert_eq!(partes[1], "Árvore certo: Colhi o prêmio, reguei a sua, o jogo recusou o resto dos amigos");
        assert_eq!(feitos, "casa colhe:2 rega devolve rega:4 rega:2 rega:1");
        // Sem chegar em casa, só a atividade anda.
        for preparo in ["estragar('cala',26)", "naEquipe(0)"] {
            let (partes, _, feitos) = rotina(ROTINA, &[preparo]);
            assert_eq!(partes.iter().filter(|parte| parte.contains(" falhou: ")).count(), 6, "{partes:?}");
            assert!(feitos.ends_with("bau:2 bau:3") && !feitos.contains("sauda"), "{feitos}");
        }
    }

    /// Uma cobrança para tudo, mesmo escondida por um prêmio que veio antes ou por uma compra permitida.
    #[test]
    fn a_rotina_para_na_primeira_cobranca() {
        for (qual, ultimo) in [(260_873, "sauda"), (199_426, "envia:0:4"), (199_446, "rega"), (199_440, "rega:4"), (260_871, "compra:1"), (261_921, "bau:2")] {
            let (partes, parou, feitos) = rotina(ROTINA, &[&format!("estragar('cobra',{qual})")]);
            assert!(parou.contains("baixou 30 moedas"), "{qual}: {parou} {partes:?}");
            assert!(feitos.ends_with(ultimo), "{qual}: {feitos}");
        }
        // A segunda senha também: cada pedido novo abriria a janela outra vez.
        let (partes, _, feitos) = rotina(ROTINA, &["estragar('senha',199427)"]);
        assert!(partes[2].contains("segunda senha") && partes[3..].iter().all(|parte| parte.contains(" faltou: ")), "{partes:?}");
        assert!(feitos.ends_with("recebe:0"), "{feitos}");
    }

    #[test]
    fn uma_luta_no_meio_da_rotina_larga_tudo() {
        for parada in (0..200).step_by(7) {
            let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
            let mut player = player.lock().unwrap();
            let mut aplicar = Aplicar::rotina(ROTINA);
            let agora = Instant::now();
            for vez in 0..parada + 4 {
                if vez == parada && !aplicar.acabou() {
                    assert!(aplicar.interrompida().unwrap().starts_with("A rotina parou"));
                }
                aplicar.andar(&mut player, vez >= parada, agora);
                player.run_frame();
            }
            assert!(aplicar.acabou());
            assert_eq!(aplicar.relato()["partes"].as_array().unwrap().len(), 7);
            assert_eq!(player.read_texts("Principal", "ouvintes(0)").unwrap(), ["0"], "{parada} {:?}", aplicar.estado);
        }
    }

    /// Uma luta que abre no meio não deixa ouvintes para trás.
    #[test]
    fn uma_luta_no_meio_do_resto_larga_tudo() {
        for parada in (30..330).step_by(10) {
            let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/aplicar/aplicar.abc"));
            let mut player = player.lock().unwrap();
            let mut aplicar = Aplicar::novo(Onde::Normal, NOVO.to_vec(), etapas(Onde::Normal, RESTO));
            let agora = Instant::now();
            for vez in 0..parada + 4 {
                aplicar.andar(&mut player, vez >= parada, agora);
                player.run_frame();
            }
            assert!(aplicar.acabou());
            assert_eq!(player.read_texts("Principal", "ouvintes(0)").unwrap(), ["0"], "{parada} {:?}", aplicar.estado);
        }
    }
}
