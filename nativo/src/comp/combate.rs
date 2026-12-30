//! O autocombate: quando o jogador liga, usa as esotéricas por ele em cada luta dele. Fora de uma luta não faz nada.
//!
//! Só aperta as teclas que o jogo já oferece para isso (Q, W, E e R), uma por vez, e só quando o botão está livre.
//! Antes marca no jogo o inimigo que mais segura a comp do outro lado, e fica nele até cair. O alvo vai junto com cada
//! esotérica; o ataque padrão não o recebe, e continua com o jogo.
//! O valor de cada esotérica vem das fichas, corrigido pelo que ela rendeu nas lutas dele: veja `aprendizado.rs`.

use super::aprendizado::{Aprendizado, Rodada};
use super::*;
use ruffle_core::events::{KeyDescriptor, KeyLocation, LogicalKey, PhysicalKey};
use ruffle_core::{Player, PlayerEvent};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const LUTA: &str = "com.tencent.morefun.naruto.plugin.battle.view::BattleView";
/// Cada luta cria o seu gerente de ninjas e o deixa aqui, em `ninjaMgr`; o `NinjaManager.singleton` está sempre vazio.
const NINJAS_NA_LUTA: &str = "com.tencent.morefun.naruto.plugin.motion.manager::FightManagerCenter";
const DADOS: &str = "com.tencent.morefun.naruto.plugin.battle.data::BattleData";
const TECLAS: [(PhysicalKey, char); 4] =
    [(PhysicalKey::KeyQ, 'q'), (PhysicalKey::KeyW, 'w'), (PhysicalKey::KeyE, 'e'), (PhysicalKey::KeyR, 'r')];
/// Entre uma tecla e outra: mais rápido que uma pessoa o servidor poderia estranhar.
const RITMO: Duration = Duration::from_secs(1);
/// Quanto o servidor pode levar para responder a uma esotérica.
const RESPOSTA: Duration = Duration::from_secs(3);
/// Depois disto sem resposta, a esotérica fica de fora até o fim da luta.
const TENTATIVAS: u32 = 3;
/// Leituras seguidas sem resposta antes de desistir.
const FALHAS: u32 = 5;
/// Quanto esperar a iniciativa de todos antes de dizer que não dá para saber quem começa.
const ESPERA_DA_INICIATIVA: Duration = Duration::from_secs(5);
/// O chakra que volta a cada rodada.
const CHAKRA_POR_RODADA: i32 = 20;

/// Os pesos abaixo estão em golpes padrão. Uma vida inteira vale quatro, como nas lutas simuladas.
const UMA_VIDA: f64 = 4.0;
const UM_TRAVADO: f64 = 1.5;
/// Cada ponto de chakra: o que não rende nem isto fica guardado.
const UM_CHAKRA: f64 = 0.01;
/// O que fica para a rodada seguinte pode não acontecer.
const DEPOIS: f64 = 0.8;
/// Quem espera a vez pode ser derrubado ou travado antes.
const RISCO: f64 = 0.3;

/// O que faz trocar de alvo com o primeiro ainda de pé: dividir o dano não derruba ninguém.
const VALE_TROCAR_O_ALVO: f64 = 1.6;
/// Na conta do alvo, a parte da vida que pesa mesmo em quem está quase caindo.
const VIDA_MINIMA: f64 = 0.35;

/// O que as fichas dizem das esotéricas e do papel de cada ninja.
#[derive(Default)]
pub struct Golpes {
    esotericas: HashMap<u32, Habilidade>,
    papeis: HashMap<u32, Papel>,
}

/// O que um time perde sem este ninja.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Papel {
    /// Dano, controle, cura e escudo, em golpes padrão por rodada.
    peso: f64,
    causa: u8,
    persegue: u8,
}

impl Papel {
    fn novo<'a>(habilidades: impl Iterator<Item = &'a Habilidade>) -> Self {
        habilidades.fold(Self::default(), |papel, h| {
            // A esotérica não sai em toda rodada.
            let vezes = if h.tipo == 2 { 0.5 } else { 1.0 };
            let apoio = &h.apoio;
            let socorro = UMA_VIDA * [apoio.cura, apoio.escudo].iter().map(|um| um.quanto * um.quantos as f64).sum::<f64>();
            let controle = UM_TRAVADO * apoio.trava * h.alvos.min(TAMANHO_DO_TIME) as f64;
            let peso = papel.peso + vezes * (h.rende[Aba::Pvp.indice()] + socorro + controle);
            Self { peso, causa: papel.causa | h.causa, persegue: papel.persegue | h.persegue }
        })
    }
}

impl Golpes {
    pub fn ler(habilidades: &[u8], dos_ninjas: &[u8]) -> Result<Self, String> {
        let mut todas = HashMap::new();
        linhas(habilidades, |linha| {
            let habilidade = ler_habilidade(linha);
            todas.insert(habilidade.id, habilidade);
        })?;
        let mut papeis = HashMap::new();
        linhas(dos_ninjas, |linha| {
            papeis.insert(numero(linha, "id"), Papel::novo(do_ninja(linha).iter().filter_map(|id| todas.get(id))));
        })?;
        todas.retain(|_, habilidade| habilidade.tipo == 2);
        let vazio = todas.is_empty() || papeis.is_empty();
        if vazio { Err("as fichas mudaram de formato".into()) } else { Ok(Self { esotericas: todas, papeis }) }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Corpo {
    pos: i32,
    id: u32,
    /// Quanta vida ainda tem, na unidade do jogo.
    resta: f64,
    /// Invocação ou clone.
    invocado: bool,
    /// Está marcado como alvo no jogo.
    marcado: bool,
    /// De 0 a 1.
    vida: f64,
    iniciativa: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Botao {
    tecla: usize,
    livre: bool,
    /// Livre se houvesse chakra.
    falta_chakra: bool,
    travado: bool,
    habilidade: u32,
    dono: i32,
    chakra: i32,
}

/// Uma rodada como o jogador a vê. Só os de pé.
#[derive(Clone, Debug, Default)]
struct Cena {
    chakra: i32,
    no_maximo: i32,
    botoes: Vec<Botao>,
    meus: Vec<Corpo>,
    deles: Vec<Corpo>,
    /// Por quanto multiplicar o valor de cada esotérica, pelo que já se aprendeu.
    fatores: HashMap<u32, f64>,
}

impl Cena {
    /// Quantas vidas inteiras o jogador tem a mais que o inimigo.
    fn vantagem(&self) -> f64 {
        let vidas = |corpos: &[Corpo]| corpos.iter().filter(|corpo| !corpo.invocado).map(|corpo| corpo.vida).sum::<f64>();
        vidas(&self.meus) - vidas(&self.deles)
    }

    /// Se o primeiro a agir é do jogador. Nada se o jogo não disse a iniciativa ou se empatou.
    fn comeco(&self) -> Option<bool> {
        let maior = |corpos: &[Corpo]| corpos.iter().map(|corpo| corpo.iniciativa).collect::<Option<Vec<_>>>()?.into_iter().reduce(f64::max);
        let (minha, dele) = (maior(&self.meus)?, maior(&self.deles)?);
        (minha != dele).then_some(minha > dele)
    }

    /// Que parte dos inimigos age depois de quem está em `pos`.
    fn agem_depois(&self, pos: i32) -> f64 {
        let minha = self.meus.iter().find(|corpo| corpo.pos == pos).and_then(|corpo| corpo.iniciativa);
        let depois = |corpo: &Corpo| match (minha, corpo.iniciativa) {
            (Some(minha), Some(dele)) => f64::from(minha > dele),
            _ => 0.5,
        };
        self.deles.iter().map(depois).sum::<f64>() / self.deles.len().max(1) as f64
    }

    /// Quanto da vida de até `quantos` a cura devolve de verdade, começando pelos mais feridos.
    fn curado(&self, cura: duelo::Socorro) -> f64 {
        let mut faltas: Vec<_> = self.meus.iter().map(|corpo| 1.0 - corpo.vida).collect();
        faltas.sort_by(|a, b| b.total_cmp(a));
        faltas.iter().take(cura.quantos).map(|falta| falta.min(cura.quanto)).sum()
    }

    /// Quem derrubar primeiro: o que mais faz falta ao outro time pelo que ainda custa derrubar.
    fn alvo(&self, golpes: &Golpes, atual: Option<i32>) -> Option<i32> {
        let ninjas: Vec<_> = self.deles.iter().filter(|corpo| !corpo.invocado).collect();
        let conhecidos: Vec<_> = ninjas.iter().map(|corpo| golpes.papeis.get(&corpo.id).copied().filter(|_| principal(corpo.id).is_none())).collect();
        // Os talentos do principal inimigo não aparecem: vale a média dos outros.
        let soma: f64 = conhecidos.iter().flatten().map(|papel| papel.peso).sum();
        let media = Papel { peso: (soma / conhecidos.iter().flatten().count().max(1) as f64).max(1.0), ..Papel::default() };
        let papeis: Vec<Papel> = conhecidos.into_iter().map(|papel| papel.unwrap_or(media)).collect();
        let vida = ninjas.iter().map(|corpo| corpo.resta / corpo.vida.max(0.01)).sum::<f64>() / ninjas.len().max(1) as f64;
        let mais_rapido = ninjas.iter().filter_map(|corpo| corpo.iniciativa).fold(0.0, f64::max);
        let nota = |i: usize| {
            // Cada elo da corrente que passa por ele se quebra junto.
            let outros = papeis.iter().enumerate().filter(|(j, _)| *j != i);
            let elos = outros.map(|(_, outro)| u8::from(papeis[i].causa & outro.persegue != 0) + u8::from(outro.causa & papeis[i].persegue != 0)).sum::<u8>();
            let cedo = if ninjas[i].iniciativa.is_some_and(|dele| dele >= mais_rapido) { 1.2 } else { 1.0 };
            (papeis[i].peso + f64::from(elos)) * cedo / (VIDA_MINIMA + ninjas[i].resta / vida.max(1.0))
        };
        let melhor = (0..ninjas.len()).max_by(|a, b| nota(*a).total_cmp(&nota(*b)))?;
        let mantem = ninjas.iter().position(|corpo| Some(corpo.pos) == atual).filter(|i| nota(*i) * VALE_TROCAR_O_ALVO >= nota(melhor));
        Some(ninjas[mantem.unwrap_or(melhor)].pos)
    }

    fn vale(&self, botao: &Botao, golpes: &Golpes) -> f64 {
        // A que as fichas não conhecem vale um golpe em um só.
        let Some(h) = golpes.esotericas.get(&botao.habilidade) else { return 1.0 };
        let atinge = h.alvos.min(self.deles.len()) as f64;
        // A da vez do dono só atrapalha quem ainda vai agir.
        let ainda = if h.imediata { 1.0 } else { self.agem_depois(botao.dono) };
        let por_alvo = h.rende[Aba::Pvp.indice()] / h.alvos.clamp(1, TAMANHO_DO_TIME) as f64;
        let apoio = &h.apoio;
        // O controle costuma durar até a rodada seguinte: nunca vale nada.
        let controle = UM_TRAVADO * apoio.trava * atinge * (0.5 + ainda / 2.0);
        let travados = self.botoes.iter().filter(|botao| botao.travado).count();
        let socorro = UMA_VIDA * (self.curado(apoio.cura) + apoio.escudo.quanto * apoio.escudo.quantos.min(self.meus.len()) as f64 * ainda);
        let extras = [apoio.barreira, apoio.suprime, apoio.ataque_extra].iter().filter(|tem| **tem).count() + h.ataques_a_mais;
        let total = por_alvo * atinge + controle + socorro + apoio.limpa.min(travados) as f64 + extras as f64;
        // A que não é imediata toma o lugar de um ataque padrão e espera a vez.
        if h.imediata { total } else { total * (1.0 - RISCO * (1.0 - ainda)) - 1.0 }
    }

    /// A próxima tecla. Compara tudo o que cabe no chakra de agora mais o que caberia na rodada seguinte: às vezes
    /// vale guardar para uma melhor.
    fn escolher(&self, golpes: &Golpes, evitar: &dyn Fn(u32) -> bool) -> Option<&Botao> {
        if self.deles.is_empty() {
            return None;
        }
        let vales: Vec<f64> = self.botoes.iter().map(|botao| self.fatores.get(&botao.habilidade).unwrap_or(&1.0) * self.vale(botao, golpes) - UM_CHAKRA * f64::from(botao.chakra)).collect();
        let serve = |i: usize| vales[i] > 0.0 && !evitar(self.botoes[i].habilidade);
        let agora = |i: usize| serve(i) && self.botoes[i].livre;
        let depois = |i: usize| serve(i) && (self.botoes[i].livre || self.botoes[i].falta_chakra);
        // Todos os grupos de botões, em bits, com quanto custam e quanto valem.
        let grupos = |pode: &dyn Fn(usize) -> bool, chakra: i32| -> Vec<(u32, i32, f64)> {
            (0..1u32 << self.botoes.len()).filter_map(|grupo| {
                let dentro = || (0..self.botoes.len()).filter(|i| grupo >> i & 1 == 1);
                let custo = dentro().map(|i| self.botoes[i].chakra).sum();
                (custo <= chakra && dentro().all(pode)).then(|| (grupo, custo, dentro().map(|i| vales[i]).sum()))
            }).collect()
        };
        let com_o_resto = |&(grupo, custo, vale): &(u32, i32, f64)| {
            let chakra = (self.chakra - custo + CHAKRA_POR_RODADA).min(self.no_maximo);
            let resto = grupos(&|i| depois(i) && grupo >> i & 1 == 0, chakra);
            vale + DEPOIS * resto.iter().map(|resto| resto.2).fold(0.0, f64::max)
        };
        let agora = grupos(&agora, self.chakra);
        let melhor = agora.iter().map(|grupo| (grupo.0, com_o_resto(grupo))).reduce(|a, b| if b.1 > a.1 + 1e-9 { b } else { a })?.0;
        // Primeiro as imediatas, e delas as que travam: impedem o inimigo de agir antes de ele começar.
        let ordem = |i: &usize| {
            let h = golpes.esotericas.get(&self.botoes[*i].habilidade);
            let trava = h.map_or(0.0, |h| h.apoio.trava + f64::from(u8::from(h.apoio.suprime || h.apoio.barreira)));
            (h.is_some_and(|h| h.imediata), trava, vales[*i])
        };
        let dentro = (0..self.botoes.len()).filter(|i| melhor >> i & 1 == 1);
        let primeiro = dentro.max_by(|a, b| ordem(a).partial_cmp(&ordem(b)).unwrap_or(std::cmp::Ordering::Equal))?;
        Some(&self.botoes[primeiro])
    }
}

/// O que o jogo diz da luta que está na tela.
struct Luta {
    tipo: i32,
    /// Já está na tela do resultado.
    terminou: bool,
    /// O automático do jogo está ligado.
    automatico: bool,
    /// O número da rodada, se o jogo diz.
    rodada: Option<i32>,
}

/// A luta do jogador, se há uma: assistir não é lutar. Nada se o jogo mudou e ela não pode mais ser lida.
fn ver_a_luta(player: &mut Player) -> Option<Option<Luta>> {
    let numero = |lido: &[Vec<Vec<f64>>], i: usize| lido.first().and_then(|dados| dados[i].first()).copied();
    let sim = |lido: &[Vec<Vec<f64>>], i: usize| numero(lido, i).is_some_and(|valor| valor > 0.0);
    if !player.is_on_stage(LUTA) {
        return Some(None);
    }
    let dados = player.read_list(DADOS, "singleton", &["fightType", "isReplay", "isSharedReplaying"])?;
    let assiste = player.read_list("base::ApplicationData", "singleton.getModel('battleStart')", &["isWatch"]).unwrap_or_default();
    if sim(&dados, 1) || sim(&dados, 2) || sim(&assiste, 0) {
        return Some(None);
    }
    let tela = player.read_list_on_stage(LUTA, "", &["#autoFightBtn.selected"])?;
    let resultado = player.read_list_on_stage(LUTA, "#fightOverView", &[])?;
    let rodada = player.read_list(DADOS, "singleton", &["curRound"]).and_then(|lido| numero(&lido, 0)).filter(|rodada| *rodada > 0.0);
    let rodada = rodada.map(|rodada| rodada as i32);
    Some(Some(Luta { rodada, tipo: numero(&dados, 0)? as i32, terminou: !resultado.is_empty(), automatico: sim(&tela, 0) }))
}

/// A luta que está na tela.
#[derive(Debug, Default)]
struct Andamento {
    /// Quando os dois times apareceram.
    desde: Option<Instant>,
    /// Já disse quem começa.
    avisou: bool,
    /// O alvo que o app marcou.
    alvo: Option<i32>,
    /// A última tecla: qual esotérica, e quando.
    ultima: Option<(u32, Instant)>,
    /// Quantas vezes cada uma foi apertada sem resposta.
    sem_resposta: HashMap<u32, u32>,
    /// Quando começou, em segundos desde 1970.
    quando: u64,
    fatores: HashMap<u32, f64>,
    /// A rodada de agora: o número, a vantagem no começo dela e o que foi usado, com o valor das fichas.
    rodada: Option<(i32, f64, Vec<(u32, f64)>)>,
}

impl Andamento {
    /// Ao mudar a rodada, o que a anterior usou e quanto a vantagem mudou nela. Nada se pulou alguma. A que acaba com
    /// a luta fica de fora: quem cai com pouca vida esconde quanto o golpe valia.
    fn virou(&mut self, numero: i32, vantagem: f64) -> Option<(Vec<(u32, f64)>, f64)> {
        if self.rodada.as_ref().is_some_and(|rodada| rodada.0 == numero) {
            return None;
        }
        let (anterior, antes, usadas) = self.rodada.replace((numero, vantagem, Vec::new()))?;
        (anterior + 1 == numero).then(|| (usadas, vantagem - antes))
    }
}

#[derive(Default)]
pub struct Combate {
    pub ligado: bool,
    /// Chegam da rede, depois de ligar.
    pub golpes: Arc<OnceLock<Golpes>>,
    pub aprendizado: Aprendizado,
    luta: Option<Andamento>,
    falhas: u32,
    aviso: Option<String>,
}

impl Combate {
    pub fn ligar(&mut self, sim: bool) {
        (self.ligado, self.luta, self.falhas, self.aviso) = (sim, None, 0, None);
    }

    /// O que dizer ao jogador, uma vez só.
    pub fn aviso(&mut self) -> Option<String> {
        self.aviso.take()
    }

    pub fn andar(&mut self, player: &mut Player, agora: Instant) {
        if !self.ligado || self.falhas >= FALHAS {
            return;
        }
        let Some(visao) = ver_a_luta(player) else { return self.falhou() };
        let Some(luta) = visao.filter(|luta| !luta.terminou) else {
            self.luta = None;
            return;
        };
        let contra_jogador = registro::contra_jogador(luta.tipo);
        let andamento = self.luta.get_or_insert_with(|| {
            let fatores = self.aprendizado.fatores(contra_jogador);
            tracing::warn!("Autocombate: luta do tipo {}, com {} rodadas aprendidas: {fatores:.2?}", luta.tipo, self.aprendizado.quantas(contra_jogador));
            Andamento { quando: registro::agora(), fatores, ..Andamento::default() }
        });
        // Com o automático do jogo ligado, quem escolhe é o servidor.
        if luta.automatico {
            if !std::mem::replace(&mut andamento.avisou, true) {
                self.aviso = Some("O automático do jogo está ligado nesta luta. Desligue para o autocombate jogar.".into());
            }
            return;
        }
        let Some(golpes) = self.golpes.get() else { return };
        let Some(mut cena) = ler_cena(player) else { return self.falhou() };
        self.falhas = 0;
        cena.fatores.clone_from(&andamento.fatores);
        // As unidades ainda não entraram.
        if cena.meus.is_empty() || cena.deles.is_empty() {
            return;
        }
        if let Some(numero) = luta.rodada
            && let Some((usadas, vidas)) = andamento.virou(numero, cena.vantagem())
        {
            self.aprendizado.anotar(Rodada { luta: andamento.quando, contra_jogador, usadas, ganho: UMA_VIDA * vidas });
        }
        let desde = *andamento.desde.get_or_insert(agora);
        let sabe = cena.meus.iter().chain(&cena.deles).all(|corpo| corpo.iniciativa.is_some());
        if (sabe || agora - desde >= ESPERA_DA_INICIATIVA) && !std::mem::replace(&mut andamento.avisou, true) {
            let comeco = cena.comeco().map(|meu| if meu { "seu time bate primeiro." } else { "o inimigo bate primeiro: controle e escudo valem mais." });
            tracing::warn!("Autocombate: {} {:?} contra {:?}", comeco.unwrap_or("não dá para saber quem bate primeiro."), cena.meus, cena.deles);
            // Sem saber, não há o que dizer ao jogador.
            let aprendeu = match self.aprendizado.quantas(contra_jogador) {
                0 => String::new(),
                rodadas => format!(" Já aprendeu com {rodadas} rodadas."),
            };
            self.aviso = comeco.map(|comeco| format!("Autocombate: {comeco}{aprendeu}"));
        }
        // Um inimigo que o jogador marcou na mão vale mais que a conta, até cair.
        let marcado = cena.deles.iter().find(|corpo| corpo.marcado).map(|corpo| corpo.pos);
        let na_mao = marcado.filter(|_| marcado != andamento.alvo);
        let alvo = na_mao.or_else(|| cena.alvo(golpes, andamento.alvo));
        if let Some(pos) = alvo.filter(|_| alvo != marcado) {
            // Se o jogo não marcar, tenta de novo a cada passo, mas só anota a primeira.
            if alvo != andamento.alvo {
                tracing::warn!("Autocombate: alvo {:?}", cena.deles.iter().find(|corpo| corpo.pos == pos));
            }
            player.read_list(NINJAS_NA_LUTA, &format!("ninjaMgr.getNinjaByPos({pos}).setMouseSelected(true)"), &[]);
            andamento.alvo = Some(pos);
        }
        if let Some((habilidade, quando)) = andamento.ultima {
            let pendente = cena.botoes.iter().any(|botao| botao.livre && botao.habilidade == habilidade);
            if agora - quando < if pendente { RESPOSTA } else { RITMO } {
                return;
            }
            if pendente {
                *andamento.sem_resposta.entry(habilidade).or_default() += 1;
                if let Some((.., usadas)) = &mut andamento.rodada {
                    usadas.retain(|(outra, _)| *outra != habilidade);
                }
            } else {
                andamento.sem_resposta.remove(&habilidade);
            }
            andamento.ultima = None;
        }
        let desistiu = |habilidade: u32| andamento.sem_resposta.get(&habilidade).is_some_and(|vezes| *vezes >= TENTATIVAS);
        let Some(botao) = cena.escolher(golpes, &desistiu) else { return };
        let nome = golpes.esotericas.get(&botao.habilidade).map_or("desconhecida", |esoterica| &esoterica.nome);
        tracing::warn!("Autocombate: {nome} ({}), {} de {} de chakra", botao.habilidade, botao.chakra, cena.chakra);
        andamento.ultima = Some((botao.habilidade, agora));
        if let Some((.., usadas)) = &mut andamento.rodada {
            usadas.push((botao.habilidade, cena.vale(botao, golpes)));
        }
        apertar(player, botao.tecla);
    }

    fn falhou(&mut self) {
        self.falhas += 1;
        if self.falhas == FALHAS {
            tracing::warn!("Autocombate: não deu para ler a luta");
            self.aviso = Some("O autocombate não conseguiu ler a luta e parou.".into());
        }
    }
}

fn apertar(player: &mut Player, tecla: usize) {
    let (physical_key, letra) = TECLAS[tecla];
    let key = KeyDescriptor { physical_key, logical_key: LogicalKey::Character(letra), key_location: KeyLocation::Standard };
    player.handle_event(PlayerEvent::KeyDown { key });
    player.handle_event(PlayerEvent::KeyUp { key });
}

/// Nada se o jogo mudou e a tela não pode mais ser lida.
fn ler_cena(player: &mut Player) -> Option<Cena> {
    let campo = |item: &[Vec<f64>], i: usize| item.get(i).and_then(|valores| valores.first()).copied().unwrap_or_default();
    let campos = ["visible", "mouseEnabled", "disabled", "#_cd", "#_lock", "#_lackSp", "#_died", "#_controlled", "#_lackMp", "skillId", "ninjaPos", "#_mp"];
    let botoes = player.read_list_on_stage(LUTA, "#skillBtns", &campos)?;
    let eu = player.read_list_on_stage(LUTA, "#uiData.self", &["mp", "mpMax"])?;
    let eu = eu.first()?;
    let mut lado = |qual: &str| -> Option<Vec<Corpo>> {
        let lidos = player.read_list_on_stage(LUTA, &format!("#uiData.{qual}.ninjas"), &["pos", "hp", "hpMax", "id", "isPetNinja"])?;
        let de_pe = lidos.iter().filter(|ninja| campo(ninja, 1) > 0.0).map(|ninja| {
            let pos = campo(ninja, 0) as i32;
            let lida = player.read_list(NINJAS_NA_LUTA, &format!("ninjaMgr.getNinjaInfoByPos({pos})"), &["speed"]);
            let iniciativa = lida.and_then(|lida| Some(campo(lida.first()?, 0))).filter(|iniciativa| *iniciativa > 0.0);
            let marcado = player.read_list(NINJAS_NA_LUTA, &format!("ninjaMgr.getNinjaByPos({pos})"), &["isSelected"]);
            Corpo {
                pos,
                id: campo(ninja, 3) as u32,
                resta: campo(ninja, 1),
                invocado: campo(ninja, 4) > 0.0,
                marcado: marcado.is_some_and(|marcado| marcado.first().is_some_and(|marcado| campo(marcado, 0) > 0.0)),
                vida: (campo(ninja, 1) / campo(ninja, 2).max(1.0)).min(1.0),
                iniciativa,
            }
        });
        Some(de_pe.collect())
    };
    let (meus, deles) = (lado("ours")?, lado("theirs")?);
    let botoes = botoes.iter().take(TECLAS.len()).enumerate().filter(|(_, botao)| campo(botao, 0) > 0.0 && campo(botao, 9) > 0.0).map(|(tecla, botao)| {
        let sim = |i: usize| campo(botao, i) > 0.0;
        Botao {
            tecla,
            livre: sim(1) && !sim(2),
            falta_chakra: sim(8) && !(3..8).any(sim),
            travado: sim(7),
            habilidade: campo(botao, 9) as u32,
            dono: campo(botao, 10) as i32,
            chakra: campo(botao, 11) as i32,
        }
    });
    Some(Cena { chakra: campo(eu, 0) as i32, no_maximo: campo(eu, 1) as i32, botoes: botoes.collect(), meus, deles, fatores: HashMap::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn golpe(id: u32, imediata: bool, alvos: usize, apoio: duelo::Apoio) -> (u32, Habilidade) {
        let rende = [alvos as f64; REGRAS.len()];
        (id, Habilidade { id, tipo: 2, imediata, alvos, rende, apoio, ..Habilidade::default() })
    }

    fn golpes() -> Golpes {
        let apoio = duelo::Apoio::default;
        let cura = duelo::Socorro { quanto: 0.4, quantos: 4, ..Default::default() };
        let esotericas = [
            golpe(1, true, 1, apoio()),
            golpe(2, true, 1, duelo::Apoio { trava: 1.0, ..apoio() }),
            golpe(3, false, 4, apoio()),
            golpe(4, true, 0, duelo::Apoio { cura, ..apoio() }),
        ];
        // O 11_000_002 começa a corrente que os outros dois perseguem.
        let papel = |peso, causa, persegue| Papel { peso, causa, persegue };
        let papeis = [(11_000_001, papel(3.0, 0, BAIXA)), (11_000_002, papel(3.0, BAIXA, 0)), (11_000_003, papel(3.0, 0, BAIXA))];
        Golpes { esotericas: esotericas.into(), papeis: papeis.into() }
    }

    fn corpos(comeco: i32, iniciativas: [f64; 4]) -> Vec<Corpo> {
        (comeco..).zip(iniciativas).map(|(pos, iniciativa)| Corpo { pos, vida: 1.0, resta: 100.0, iniciativa: Some(iniciativa), ..Corpo::default() }).collect()
    }

    fn cena(chakra: i32, botoes: &[(u32, i32)]) -> Cena {
        let botoes = botoes.iter().enumerate().map(|(tecla, &(habilidade, custo))| {
            Botao { tecla, livre: custo <= chakra, falta_chakra: custo > chakra, travado: false, habilidade, dono: 1, chakra: custo }
        });
        Cena { chakra, no_maximo: 100, botoes: botoes.collect(), meus: corpos(1, [10.0; 4]), deles: corpos(101, [5.0; 4]), fatores: HashMap::new() }
    }

    fn escolhe(cena: &Cena) -> Option<u32> {
        cena.escolher(&golpes(), &|_| false).map(|botao| botao.habilidade)
    }

    #[test]
    fn trava_antes_de_bater_e_guarda_a_cura() {
        assert_eq!(escolhe(&cena(60, &[(1, 20), (2, 20)])), Some(2));
        // Sem ninguém ferido a cura fica guardada.
        assert_eq!(escolhe(&cena(60, &[(4, 20)])), None);
        let mut ferido = cena(20, &[(1, 20), (4, 20)]);
        ferido.meus.iter_mut().for_each(|corpo| corpo.vida = 0.3);
        assert_eq!(escolhe(&ferido), Some(4));
        // Sem inimigo na tela não há o que fazer, e a que não responde fica de fora.
        assert_eq!(escolhe(&Cena { deles: Vec::new(), ..cena(60, &[(1, 20)]) }), None);
        assert_eq!(cena(60, &[(1, 20)]).escolher(&golpes(), &|_| true), None);
    }

    #[test]
    fn guarda_chakra_para_uma_bem_melhor() {
        // Gastar os 20 agora deixaria a que pega os quatro para daqui a duas rodadas.
        assert_eq!(escolhe(&cena(40, &[(1, 20), (3, 60)])), None);
        assert_eq!(escolhe(&cena(60, &[(1, 20), (3, 60)])), Some(3));
        // Contra um só ela não compensa.
        let mut um = cena(40, &[(1, 20), (3, 60)]);
        um.deles.truncate(1);
        assert_eq!(escolhe(&um), Some(1));
        // A que as lutas mostraram render bem mais passa na frente; a cura sem ninguém ferido continua sem valer.
        let mut sabe = cena(20, &[(1, 20), (2, 20), (4, 20)]);
        assert_eq!(escolhe(&sabe), Some(2));
        sabe.fatores = [(1, 2.0), (2, 0.5), (4, 2.0)].into();
        assert_eq!(escolhe(&sabe), Some(1));
    }

    #[test]
    fn foca_quem_segura_a_comp_ate_cair() {
        let mut cena = cena(0, &[]);
        for (corpo, id) in cena.deles.iter_mut().zip([11_000_001, 11_000_002, 11_000_003, 10_000_101]) {
            corpo.id = id;
        }
        // Sem quem começa a corrente, os outros dois não perseguem.
        assert_eq!(cena.alvo(&golpes(), None), Some(102));
        // Um golpe em outro não faz trocar, mas um quase caindo sim.
        cena.deles[0].resta = 70.0;
        assert_eq!(cena.alvo(&golpes(), Some(102)), Some(102));
        cena.deles[0].resta = 5.0;
        assert_eq!(cena.alvo(&golpes(), Some(102)), Some(101));
        // Caiu: passa ao próximo. Invocação nunca é alvo.
        cena.deles.remove(0);
        cena.deles[0].invocado = true;
        cena.deles[1].resta = 80.0;
        assert_eq!(cena.alvo(&golpes(), Some(101)), Some(103));
        cena.deles.iter_mut().for_each(|corpo| corpo.invocado = true);
        assert_eq!(cena.alvo(&golpes(), None), None);
    }

    #[test]
    fn sabe_quem_comeca() {
        let mut cena = cena(0, &[]);
        assert_eq!(cena.comeco(), Some(true));
        assert_eq!((cena.agem_depois(1), cena.agem_depois(99)), (1.0, 0.5));
        cena.deles[2].iniciativa = Some(50.0);
        assert_eq!((cena.comeco(), cena.agem_depois(1)), (Some(false), 0.75));
        cena.deles[2].iniciativa = None;
        assert_eq!(cena.comeco(), None);
    }

    /// Com as classes imitadas: só joga na luta dele, uma tecla por vez, e respeita o automático do jogo.
    #[test]
    fn joga_so_dentro_da_luta() {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../../tests/combate/combate.abc"));
        let mut player = player.lock().unwrap();
        let mut modo = Combate::default();
        assert!(modo.golpes.set(golpes()).is_ok());
        let mut agora = Instant::now();
        let mut passar = |modo: &mut Combate, player: &mut Player, segundos: u64| {
            for _ in 0..segundos {
                agora += Duration::from_secs(1);
                modo.andar(player, agora);
                player.run_frame();
            }
        };
        let chamar = |player: &mut Player, o_que: &str| player.read_texts("Principal", o_que).unwrap().remove(0);
        chamar(&mut player, "lutar(5)");
        passar(&mut modo, &mut player, 5);
        assert_eq!(chamar(&mut player, "usadas(0)"), "");
        modo.ligar(true);
        passar(&mut modo, &mut player, 9);
        // A segunda trava, por isso vai antes da primeira; a terceira está em recarga.
        assert_eq!(chamar(&mut player, "usadas(0)"), "2 1");
        assert_eq!(chamar(&mut player, "marcados(0)"), "102");
        assert_eq!(modo.aviso().as_deref(), Some("Autocombate: seu time bate primeiro."));
        // Na rodada seguinte aprende com a que passou: cada um dos quatro inimigos perdeu metade da vida.
        assert_eq!(modo.aprendizado.quantas(false), 0);
        chamar(&mut player, "virar(0)");
        passar(&mut modo, &mut player, 1);
        assert_eq!(modo.aprendizado.quantas(false), 1);
        let ultima = modo.aprendizado.ultima().unwrap();
        assert_eq!((ultima.usadas.iter().map(|(id, _)| *id).collect::<Vec<_>>(), ultima.ganho), (vec![2, 1], 8.0));
        chamar(&mut player, "vencer(0)");
        chamar(&mut player, "rodada(0)");
        passar(&mut modo, &mut player, 5);
        assert_eq!(chamar(&mut player, "usadas(0)"), "2 1");
        // O alvo que o jogador marca na mão fica.
        chamar(&mut player, "lutar(5)");
        passar(&mut modo, &mut player, 2);
        chamar(&mut player, "marcar(104)");
        passar(&mut modo, &mut player, 5);
        assert_eq!(chamar(&mut player, "marcados(0)"), "102 102 104");
        assert_eq!(chamar(&mut player, "usadas(0)"), "2 1 2 1");
        // O servidor não responde: tenta três vezes cada uma e para.
        chamar(&mut player, "lutar(5)");
        chamar(&mut player, "calar(0)");
        passar(&mut modo, &mut player, 60);
        assert_eq!(chamar(&mut player, "usadas(0)"), "2 1 2 1 2 2 2 1 1 1");
        assert_eq!(modo.falhas, 0);
        // Com o automático do jogo ligado, avisa e não joga.
        chamar(&mut player, "fechar(0)");
        passar(&mut modo, &mut player, 1);
        chamar(&mut player, "lutar(5)");
        chamar(&mut player, "automatico(0)");
        modo.aviso();
        passar(&mut modo, &mut player, 5);
        assert!(modo.aviso().unwrap().starts_with("O automático do jogo está ligado"));
        assert_eq!(chamar(&mut player, "usadas(0)"), "2 1 2 1 2 2 2 1 1 1");
        // Assistir não é lutar.
        chamar(&mut player, "lutar(5)");
        chamar(&mut player, "assistir(0)");
        passar(&mut modo, &mut player, 5);
        assert_eq!(chamar(&mut player, "usadas(0)"), "2 1 2 1 2 2 2 1 1 1");
    }
}
