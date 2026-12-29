//! Os Assist Links: quatro cartas por ninja, e cada carta em um ninja só. Primeiro entram as do
//! elemento em que o ninja é mais fraco (terra recebe relâmpago, fogo recebe água), e depois vale a força.
//! Quem age primeiro escolhe primeiro.
//! Só duas mensagens, ler e pôr ou tirar: as vizinhas gastam itens (196803) ou limpam os outros ninjas (196805).

use super::encaixe::{Encaixe, feito, iguais, proximo};
use super::mensagem::{Carta, Ouvinte, Resposta, SEGUNDA_SENHA, pediu_senha, tela_aberta};
use super::{Etapa, PRAZO, Vez, respondeu};
use ruffle_core::{Argument, HeldObject, Player};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Instant;

const LER: f64 = 196_800.0;
const MUDAR: f64 = 196_801.0;
const QUAIS: &[f64] = &[LER, MUDAR];
/// `PROTO_HUD_TYPE_ASSIST_CARD`.
const LIBERADO: (&str, &str) = ("hud.utils::HudUtils", "isHudOpened(139)");
const POR_NINJA: usize = 4;
/// O que uma carta soma em cada nível, com a vida pela metade: `NinjaAssistCardEffectCFG.xml`.
const FORCA_DO_NIVEL: [f64; 10] = [0.0, 30.0, 110.0, 159.0, 249.0, 349.0, 520.0, 671.0, 809.0, 987.0];
/// A soma dos níveis que dá cada degrau, com os quatro lugares cheios: em cada um, cada carta soma 1% de resistência ao
/// elemento dela (`NinjaAssistElementPropertyCFG.xml`). E a soma que libera a habilidade conjunta.
const DEGRAUS: [u32; 3] = [16, 24, 32];
const NIVEL_DA_CONJUNTA: f64 = 25.0;
/// As melhores por nível e as melhores por grau de ligação que entram na conta.
const CANDIDATAS: usize = 14;
/// E as de cada elemento em que ele é fraco.
const DO_ELEMENTO: usize = 10;
/// A porcentagem de resistência a cada elemento, na ordem dos números das cartas: água, fogo, vento, relâmpago e terra.
type Resistencias = [f64; 5];
const VER_DETALHES: &str = "ninja.command::RequestNinjaDetailCommand";
const DETALHES: [&str; 6] = ["sequence", "detail.waterResist", "detail.fireResist", "detail.windResist", "detail.thunderResist", "detail.earthResist"];
/// Cada um dos 16 lugares pede até três: esvaziar, soltar a carta e pôr. Na ida e na volta, com folga para as recusas.
const MUDANCAS_NO_MAXIMO: usize = 120;
const RECUSAS_NO_MAXIMO: usize = 3;

/// Uma carta que o jogador tem, vista por um ninja: o grau de ligação é de cada par.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Link {
    id: u64,
    nivel: u32,
    ligacao: f64,
    /// A posição em `Resistencias`; nada se a carta não está na tabela.
    elemento: Option<usize>,
}

/// O que se soma com o grau de ligação e o nível: os dois mínimos e a porcentagem.
type Faixa = (f64, f64, f64);

/// De cada carta: a série que o jogo compara, a de verdade, os ninjas dela e o elemento.
struct Dados {
    serie: u32,
    de_verdade: u32,
    ninjas: Vec<u32>,
    elemento: usize,
}

/// Tirado de `NinjaAssistCardCFG.xml` e `NinjaInfoCFG.xml`: muitas cartas dizem série 0 e são de um ninja que tem uma.
fn dados_da(carta: u64) -> Option<&'static Dados> {
    static TABELA: OnceLock<HashMap<u64, Dados>> = OnceLock::new();
    let ler = |linha: &str| {
        let mut partes = linha.split(' ');
        let id = partes.next()?.parse().ok()?;
        let (serie, de_verdade) = (partes.next()?.parse().ok()?, partes.next()?.parse().ok()?);
        let ninjas = partes.next()?.split(',').filter_map(|id| id.parse().ok()).collect();
        Some((id, Dados { serie, de_verdade, ninjas, elemento: partes.next()?.parse::<usize>().ok()?.checked_sub(1)? }))
    };
    TABELA.get_or_init(|| include_str!("links.txt").lines().filter_map(ler).collect()).get(&carta)
}

/// A regra do jogo: a carta não pode ser da série do ninja, nem as duas sem série. As outras duas são cautela.
fn pode(carta: u64, vez: &Vez) -> bool {
    let (Some(dados), Some(serie)) = (dados_da(carta), vez.serie) else { return false };
    dados.serie != serie && (serie == 0 || dados.de_verdade != serie) && !dados.ninjas.contains(&vez.id)
}

fn degrau(cartas: &[Link]) -> usize {
    let nivel: u32 = cartas.iter().map(|link| link.nivel).sum();
    DEGRAUS.iter().filter(|degrau| cartas.len() == POR_NINJA && nivel >= **degrau).count()
}

/// Quanto as cartas somam a cada elemento.
fn protege(cartas: &[Link]) -> Resistencias {
    let mut soma = Resistencias::default();
    for elemento in cartas.iter().filter_map(|link| link.elemento) {
        soma[elemento] += degrau(cartas) as f64;
    }
    soma
}

/// O quanto ele continua fraco. Ao quadrado, para a maior fraqueza vir antes das menores.
fn fraqueza(sem: &Resistencias, cartas: &[Link]) -> f64 {
    sem.iter().zip(protege(cartas)).map(|(sem, soma)| (sem + soma).min(0.0).powi(2)).sum()
}

/// O elemento em que ele é mais fraco; nada se não é fraco em nenhum.
fn mais_fraco(sem: &Resistencias) -> Option<usize> {
    (0..sem.len()).filter(|elemento| sem[*elemento] < 0.0).min_by(|a, b| sem[*a].total_cmp(&sem[*b]))
}

/// Quantas são do elemento em que ele é mais fraco, o quanto cobrem as fraquezas e a força, nesta ordem.
type Nota = (usize, f64, f64);

/// O jogador quer as do elemento sempre, mesmo as de nível baixo, que ainda não somam resistência.
fn nota(cartas: &[Link], faixas: &[Faixa], sem: &Resistencias) -> Nota {
    let do_fraco = mais_fraco(sem).map_or(0, |fraco| cartas.iter().filter(|link| link.elemento == Some(fraco)).count());
    let ligacao: f64 = cartas.iter().map(|link| link.ligacao).sum();
    let nivel = f64::from(cartas.iter().map(|link| link.nivel).sum::<u32>());
    let extra = faixas.iter().filter(|faixa| ligacao >= faixa.0 && nivel >= faixa.1).map(|faixa| faixa.2).fold(0.0, f64::max);
    let forca: f64 = cartas.iter().map(|link| FORCA_DO_NIVEL[(link.nivel as usize).min(FORCA_DO_NIVEL.len() - 1)]).sum();
    // O degrau e a ligação só desempatam.
    let forca = (forca * (1.0 + extra / 100.0)).round() + degrau(cartas) as f64 / 10.0 + ligacao.min(1e6) / 1e8;
    (do_fraco, -fraqueza(sem, cartas), forca)
}

/// As melhores cartas para um ninja entre as `livres`. Fica com as de hoje se nenhuma troca soma nada.
fn melhores(livres: &[Link], hoje: &[u64], faixas: &[Faixa], sem: &Resistencias) -> Vec<u64> {
    let mut por_nivel = livres.to_vec();
    let tem = |link: &Link| hoje.contains(&link.id);
    por_nivel.sort_by(|a, b| (b.nivel, tem(b)).cmp(&(a.nivel, tem(a))).then(b.ligacao.total_cmp(&a.ligacao)).then(a.id.cmp(&b.id)));
    let mut por_ligacao = por_nivel.clone();
    por_ligacao.sort_by(|a, b| b.ligacao.total_cmp(&a.ligacao));
    let mut candidatas: Vec<Link> = por_nivel.iter().take(CANDIDATAS).copied().collect();
    let fracos = (0..sem.len()).filter(|elemento| sem[*elemento] < 0.0);
    let dos_fracos = fracos.flat_map(|elemento| por_nivel.iter().filter(move |link| link.elemento == Some(elemento)).take(DO_ELEMENTO));
    for link in por_ligacao.iter().take(CANDIDATAS).chain(dos_fracos).chain(livres.iter().filter(|link| tem(link))) {
        if !candidatas.contains(link) {
            candidatas.push(*link);
        }
    }
    let de_agora: Vec<Link> = livres.iter().filter(|link| tem(link)).copied().collect();
    let mut melhor = (nota(&de_agora, faixas, sem), de_agora);
    let mut escolhidas = Vec::new();
    tentar(&candidatas, 0, &mut escolhidas, faixas, sem, &mut melhor);
    melhor.1.iter().map(|link| link.id).collect()
}

/// Duas do mesmo personagem o jogo pode recusar.
fn combinam(cartas: &[Link]) -> bool {
    let series: Vec<u32> = cartas.iter().filter_map(|link| Some(dados_da(link.id)?.de_verdade)).filter(|serie| *serie > 0).collect();
    (1..series.len()).all(|i| !series[..i].contains(&series[i]))
}

fn tentar(candidatas: &[Link], de: usize, escolhidas: &mut Vec<Link>, faixas: &[Faixa], sem: &Resistencias, melhor: &mut (Nota, Vec<Link>)) {
    if !combinam(escolhidas) {
        return;
    }
    let nota = nota(escolhidas, faixas, sem);
    if nota > melhor.0 {
        *melhor = (nota, escolhidas.clone());
    }
    if escolhidas.len() == POR_NINJA {
        return;
    }
    for i in de..candidatas.len() {
        escolhidas.push(candidatas[i]);
        tentar(candidatas, i + 1, escolhidas, faixas, sem, melhor);
        escolhidas.pop();
    }
}

#[derive(Default)]
struct Leitura {
    /// As cartas de cada ninja do time, na ordem de ação.
    links: Vec<Vec<Link>>,
    /// Quem está com a habilidade conjunta ligada.
    conjuntas: HashSet<u32>,
    faixas: Vec<Faixa>,
    postos: Vec<Encaixe>,
}

enum Fase {
    Comecar,
    /// As resistências do time.
    Vendo(Option<(HeldObject, Instant)>),
    /// Lê para cada ninja; `true` é a leitura do fim.
    Lendo(Option<Carta>, Leitura, bool),
    /// Só as cartas de todos, depois de uma resposta perdida.
    Relendo(Option<Carta>, (bool, Encaixe)),
    Mudando(Option<(Carta, (bool, Encaixe))>),
}

pub struct Links {
    fase: Fase,
    ouvinte: Option<Ouvinte>,
    leitura: Leitura,
    antes: Vec<Encaixe>,
    agora: Vec<Encaixe>,
    alvo: Vec<Encaixe>,
    /// O ninja e a carta que o servidor não aceitou.
    recusadas: Vec<(u32, u64)>,
    mudancas: usize,
    voltando: Option<String>,
    /// As de cada um da ordem; depois da primeira leitura, sem o que as cartas de antes somavam.
    resistencias: Vec<Resistencias>,
}

impl Links {
    pub fn novos() -> Self {
        let (antes, agora, alvo) = (Vec::new(), Vec::new(), Vec::new());
        Self { fase: Fase::Comecar, ouvinte: None, leitura: Leitura::default(), antes, agora, alvo, recusadas: Vec::new(), mudancas: 0, voltando: None, resistencias: Vec::new() }
    }

    fn pedir(&self, player: &mut Player, quem: u32, agora: Instant) -> Option<Carta> {
        let campos = [("ninjaSeq", Argument::Number(f64::from(quem)))];
        let pedido = ("serverProto.assistCard::ProtoAssistCardFormReq", &campos[..]);
        self.ouvinte.as_ref()?.enviar(player, LER, pedido, ("serverProto.assistCard::ProtoAssistCardFormRsp", "ret"), Argument::Null, agora)
    }

    fn sem_leitura(&self) -> String {
        if self.mudancas == 0 {
            "o jogo não mostrou os Assist Links, e não mexi neles".into()
        } else {
            "o jogo parou de mostrar os Assist Links no meio da troca: confira no jogo".into()
        }
    }

    fn planejar(&mut self, ordem: &[Vez]) {
        let mut usadas: HashSet<u64> = HashSet::new();
        let de = |quem: u32| self.agora.iter().filter(move |encaixe| encaixe.0 == quem);
        // A habilidade conjunta pede cartas que o jogo só diz pelo nome: quem a tem ligada fica como está.
        for vez in ordem.iter().filter(|vez| self.leitura.conjuntas.contains(&vez.quem)) {
            usadas.extend(de(vez.quem).map(|encaixe| encaixe.2));
        }
        let mut alvo: Vec<Encaixe> = Vec::new();
        // Quem é fraco em algo escolhe antes: para os outros uma carta forte de qualquer elemento serve igual.
        let sem = |i: usize| self.resistencias.get(i).copied().unwrap_or_default();
        let mut fila: Vec<usize> = (0..ordem.len().min(self.leitura.links.len())).collect();
        fila.sort_by_key(|i| sem(*i).iter().all(|resiste| *resiste >= 0.0));
        for i in fila {
            let (vez, links) = (&ordem[i], &self.leitura.links[i]);
            let hoje: Vec<Encaixe> = de(vez.quem).copied().collect();
            if self.leitura.conjuntas.contains(&vez.quem) {
                alvo.extend(hoje);
                continue;
            }
            // A que ele já usa o jogo aceitou, mesmo que não esteja na tabela.
            let dele = |link: &Link| hoje.iter().any(|encaixe| encaixe.2 == link.id);
            let serve = |link: &&Link| {
                !usadas.contains(&link.id) && (dele(link) || pode(link.id, vez)) && !self.recusadas.contains(&(vez.quem, link.id))
            };
            let livres: Vec<Link> = links.iter().filter(serve).copied().collect();
            let escolhidas = melhores(&livres, &hoje.iter().map(|encaixe| encaixe.2).collect::<Vec<_>>(), &self.leitura.faixas, &sem(i));
            usadas.extend(&escolhidas);
            // As que ficam não mudam de lugar.
            let mut dele: Vec<Encaixe> = hoje.into_iter().filter(|encaixe| escolhidas.contains(&encaixe.2)).collect();
            for carta in escolhidas {
                if dele.iter().all(|encaixe| encaixe.2 != carta) {
                    let livre = (0..POR_NINJA as u32).find(|lugar| dele.iter().all(|encaixe| encaixe.1 != *lugar));
                    dele.extend(livre.map(|lugar| (vez.quem, lugar, carta)));
                }
            }
            alvo.extend(dele);
        }
        // Pelo que tinham antes: se a carta que um cedeu foi recusada, ela volta para ele.
        let de_fora = self.antes.iter().filter(|encaixe| {
            let livre = !usadas.contains(&encaixe.2) && !self.recusadas.contains(&(encaixe.0, encaixe.2));
            livre && ordem.iter().all(|vez| vez.quem != encaixe.0)
        });
        alvo.extend(de_fora.copied().collect::<Vec<_>>());
        self.alvo = alvo;
    }

    fn recusada(&mut self, (por, encaixe): (bool, Encaixe), texto: String, ordem: &[Vez]) -> Option<Result<String, String>> {
        tracing::warn!("Aplicar: link {encaixe:?}, pôr {por}: {texto}");
        if self.voltando.is_some() {
            return Some(Err(format!("o jogo recusou um Assist Link e também a volta ({texto}): confira os Assist Links no jogo")));
        }
        self.recusadas.push((encaixe.0, encaixe.2));
        if !por || self.recusadas.len() > RECUSAS_NO_MAXIMO {
            self.voltando = Some(format!("o jogo recusou os Assist Links: {texto}"));
            self.alvo.clone_from(&self.antes);
        } else {
            self.planejar(ordem);
        }
        self.fase = Fase::Mudando(None);
        None
    }

    fn leu(&mut self, leitura: Leitura, no_fim: bool, ordem: &[Vez]) -> Option<Result<String, String>> {
        self.agora.clone_from(&leitura.postos);
        if !no_fim {
            self.antes.clone_from(&leitura.postos);
            for ((vez, links), resiste) in ordem.iter().zip(&leitura.links).zip(&mut self.resistencias) {
                let dele = |link: &&Link| leitura.postos.iter().any(|encaixe| (encaixe.0, encaixe.2) == (vez.quem, link.id));
                let soma = protege(&links.iter().filter(dele).copied().collect::<Vec<_>>());
                resiste.iter_mut().zip(soma).for_each(|(resiste, soma)| *resiste -= soma);
            }
            tracing::warn!("Aplicar: resistências sem as cartas, de {ordem:?}: {:?}", self.resistencias);
            self.leitura = leitura;
            self.planejar(ordem);
            if iguais(&self.agora, &self.alvo) {
                return Some(Ok("os Assist Links já eram os melhores".into()));
            }
            self.fase = Fase::Mudando(None);
            return None;
        }
        if !iguais(&self.agora, &self.alvo) {
            tracing::warn!("Aplicar: links: era para ser {:?} e está {:?}", self.alvo, self.agora);
            return Some(Err("troquei os Assist Links e o jogo não confirmou todos: confira no jogo".into()));
        }
        if let Some(motivo) = &self.voltando {
            return Some(Err(format!("{motivo}, e devolvi os que estavam")));
        }
        let fora: HashSet<u32> = self.antes.iter().filter(|antes| !self.agora.contains(antes)).map(|encaixe| encaixe.0).collect();
        let fora = fora.iter().filter(|quem| ordem.iter().all(|vez| vez.quem != **quem)).count();
        let fraco = self.resistencias.iter().flatten().any(|resiste| *resiste < 0.0);
        let como = match (self.resistencias.is_empty(), fraco) {
            (true, _) => ", só pela força: o jogo não mostrou as resistências",
            (_, true) => ", para proteger cada um do elemento em que é mais fraco",
            _ => "",
        };
        Some(Ok(match fora {
            0 => format!("os Assist Links também{como}"),
            1 => format!("os Assist Links também{como} (1 ninja de fora do time cedeu cartas)"),
            _ => format!("os Assist Links também{como} ({fora} ninjas de fora do time cederam cartas)"),
        }))
    }

    fn passo(&mut self, player: &mut Player, agora: Instant, ordem: &[Vez]) -> Option<Result<String, String>> {
        match std::mem::replace(&mut self.fase, Fase::Mudando(None)) {
            Fase::Comecar => {
                let liberado = player.read_list(LIBERADO.0, LIBERADO.1, &[""]);
                if liberado.and_then(|lido| lido.first()?[0].first().copied()) != Some(1.0) {
                    return Some(Ok("os Assist Links ainda não estão liberados na sua conta".into()));
                }
                if ordem.iter().any(|vez| vez.serie.is_none()) {
                    return Some(Err(self.sem_leitura()));
                }
                if tela_aberta(player, QUAIS) {
                    return Some(Err("não mexi nos Assist Links porque a janela deles está aberta: feche e tente de novo".into()));
                }
                self.ouvinte = Ouvinte::novo(player, QUAIS);
                if self.ouvinte.is_none() {
                    return Some(Err(self.sem_leitura()));
                }
                let quais: Vec<f64> = ordem.iter().map(|vez| f64::from(vez.quem)).collect();
                self.fase = Fase::Vendo(player.create_and_call(VER_DETALHES, &[Argument::Numbers(&quais)], "call").map(|pedido| (pedido, agora)));
            }
            Fase::Vendo(Some((pedido, desde))) if respondeu(player, &pedido).is_none() && agora.duration_since(desde) < PRAZO => {
                self.fase = Fase::Vendo(Some((pedido, desde)));
            }
            // Sem as resistências ainda dá para escolher pela força.
            Fase::Vendo(pedido) => {
                let lidas = pedido.and_then(|(pedido, _)| ler_resistencias(player, &pedido, ordem));
                if lidas.is_none() {
                    tracing::warn!("Aplicar: o jogo não mostrou as resistências do time");
                }
                self.resistencias = lidas.unwrap_or_default();
                self.fase = Fase::Lendo(None, Leitura::default(), false);
            }
            Fase::Lendo(None, leitura, no_fim) => {
                let Some(carta) = self.pedir(player, ordem[leitura.links.len()].quem, agora) else {
                    return Some(Err(self.sem_leitura()));
                };
                self.fase = Fase::Lendo(Some(carta), leitura, no_fim);
            }
            Fase::Lendo(Some(carta), mut leitura, no_fim) => match carta.chegou(player, agora) {
                Resposta::Esperando => self.fase = Fase::Lendo(Some(carta), leitura, no_fim),
                Resposta::Certo => {
                    let quem = ordem[leitura.links.len()].quem;
                    if ler(player, &carta, quem, &mut leitura).is_none() {
                        return Some(Err(self.sem_leitura()));
                    }
                    if leitura.links.len() == ordem.len() {
                        return self.leu(leitura, no_fim, ordem);
                    }
                    self.fase = Fase::Lendo(None, leitura, no_fim);
                }
                _ => return Some(Err(self.sem_leitura())),
            },
            Fase::Relendo(None, mudanca) => {
                let Some(carta) = self.pedir(player, ordem[0].quem, agora) else {
                    return Some(Err(self.sem_leitura()));
                };
                self.fase = Fase::Relendo(Some(carta), mudanca);
            }
            Fase::Relendo(Some(carta), mudanca) => match carta.chegou(player, agora) {
                Resposta::Esperando => self.fase = Fase::Relendo(Some(carta), mudanca),
                Resposta::Certo => {
                    let Some(postos) = ler_postos(player, &carta) else {
                        return Some(Err(self.sem_leitura()));
                    };
                    self.agora = postos;
                    if self.agora.contains(&mudanca.1) != mudanca.0 {
                        return self.recusada(mudanca, "sem resposta".into(), ordem);
                    }
                    self.fase = Fase::Mudando(None);
                }
                _ => return Some(Err(self.sem_leitura())),
            },
            Fase::Mudando(None) => {
                let Some((por, encaixe)) = proximo(&self.agora, &self.alvo) else {
                    self.fase = Fase::Lendo(None, Leitura::default(), true);
                    return None;
                };
                if self.mudancas >= MUDANCAS_NO_MAXIMO {
                    return Some(Err("parei nos Assist Links: o jogo não fazia o que respondia. Confira no jogo".into()));
                }
                self.mudancas += 1;
                let (quem, lugar, qual) = encaixe;
                let campos = [
                    ("ninjaSeq", Argument::Number(f64::from(quem))), ("formPos", Argument::Number(f64::from(lugar))),
                    ("positive", Argument::Bool(por)), ("cardId", Argument::Number(qual as f64)),
                ];
                let pedido = ("serverProto.assistCard::ProtoAssistCardFormDoReq", &campos[..]);
                let resposta = ("serverProto.assistCard::ProtoAssistCardFormDoRsp", "ret");
                self.fase = match self.ouvinte.as_ref().and_then(|ouvinte| ouvinte.enviar(player, MUDAR, pedido, resposta, Argument::Null, agora)) {
                    Some(carta) => Fase::Mudando(Some((carta, (por, encaixe)))),
                    None => Fase::Relendo(None, (por, encaixe)),
                };
            }
            Fase::Mudando(Some((carta, mudanca))) => match carta.chegou(player, agora) {
                Resposta::Esperando => self.fase = Fase::Mudando(Some((carta, mudanca))),
                Resposta::Certo => feito(&mut self.agora, mudanca),
                Resposta::Perdida => self.fase = Fase::Relendo(None, mudanca),
                Resposta::Recusado(SEGUNDA_SENHA, _) => return pediu_senha(self.nome()),
                Resposta::Recusado(codigo, texto) => return self.recusada(mudanca, format!("{texto} ({codigo})"), ordem),
            },
        }
        None
    }
}

impl Etapa for Links {
    fn nome(&self) -> &'static str {
        "os Assist Links"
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

/// Na ordem do time; nada se falta a de algum.
fn ler_resistencias(player: &mut Player, pedido: &HeldObject, ordem: &[Vez]) -> Option<Vec<Resistencias>> {
    let ninjas = player.read_held(pedido, "ninjaInfos", &DETALHES)?;
    let de = |vez: &Vez| {
        let dados = ninjas.iter().find(|dados| dados[0].first() == Some(&f64::from(vez.quem)))?;
        let mut resiste = Resistencias::default();
        for (valor, dado) in resiste.iter_mut().zip(&dados[1..]) {
            *valor = *dado.first()?;
        }
        Some(resiste)
    };
    ordem.iter().map(de).collect()
}

/// O nível e a ligação só estão certos na lista de cartas do jogador; a resposta é do ninja que foi perguntado.
fn ler(player: &mut Player, carta: &Carta, quem: u32, leitura: &mut Leitura) -> Option<()> {
    let numero = |dados: &[Vec<f64>], i: usize| dados[i].first().copied();
    let detalhe = player.read_held(&carta.resposta, "assistCardFormDetail", &["ninjaSeq", "assistLvl", "formSkillId"])?;
    let detalhe = detalhe.first()?;
    if numero(detalhe, 0)? as u32 != quem {
        return None;
    }
    if numero(detalhe, 2).unwrap_or(0.0) > 0.0 && numero(detalhe, 1).unwrap_or(0.0) >= NIVEL_DA_CONJUNTA {
        leitura.conjuntas.insert(quem);
    }
    let links = player.read_held(&carta.resposta, "ownCardList", &["id", "lvl", "yokerVal"])?;
    let links = links.iter().map(|dados| {
        let id = numero(dados, 0)? as u64;
        let elemento = dados_da(id).map(|dados| dados.elemento);
        Some(Link { id, nivel: numero(dados, 1)? as u32, ligacao: numero(dados, 2).unwrap_or(0.0), elemento })
    });
    leitura.links.push(links.collect::<Option<_>>()?);
    let faixas = player.read_held(&carta.resposta, "ratioList", &["yokeVal", "assistLvl", "ratio"])?;
    leitura.faixas = faixas.iter().filter_map(|dados| Some((numero(dados, 0)?, numero(dados, 1)?, numero(dados, 2)?))).collect();
    leitura.postos = ler_postos(player, carta)?;
    Some(())
}

/// As cartas de todos os ninjas da conta.
fn ler_postos(player: &mut Player, carta: &Carta) -> Option<Vec<Encaixe>> {
    let formas = player.read_held(&carta.resposta, "assistCardFormElemAttr", &["ninjaSeq", "assistList.id", "assistList.cardInfo.id"])?;
    let mut postos = Vec::new();
    for dados in &formas {
        let quem = *dados[0].first()? as u32;
        if dados[1].len() != dados[2].len() {
            return None;
        }
        postos.extend(dados[1].iter().zip(&dados[2]).map(|(lugar, qual)| (quem, *lugar as u32, *qual as u64)));
    }
    Some(postos)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(id: u64, nivel: u32, ligacao: f64) -> Link {
        Link { id, nivel, ligacao, elemento: dados_da(id).map(|dados| dados.elemento) }
    }

    #[test]
    fn respeita_a_regra_da_serie() {
        let vez = |id: u32, serie: u32| Vez { quem: 1, id, serie: Some(serie) };
        // A 14700001 é da série 1; a 14700304 diz 0 e é da 23.
        assert!(!pode(14_700_001, &vez(5, 1)) && pode(14_700_001, &vez(5, 0)) && !pode(14_700_001, &vez(11_000_101, 9)));
        assert!(!pode(14_700_304, &vez(5, 0)) && !pode(14_700_304, &vez(5, 23)) && pode(14_700_304, &vez(5, 1)));
        assert!(!pode(1, &vez(5, 1)));
        assert_eq!(include_str!("links.txt").lines().count(), 257);
        assert!(include_str!("links.txt").lines().all(|linha| dados_da(linha[..8].parse().unwrap()).is_some()));
    }

    #[test]
    fn escolhe_por_nivel_e_ligacao() {
        let livres = [link(14_700_001, 9, 0.0), link(14_700_002, 8, 0.0), link(14_700_003, 7, 0.0), link(14_700_004, 6, 0.0), link(14_700_005, 5, 90.0)];
        let mut sem = melhores(&livres, &[], &[], &Resistencias::default());
        sem.sort_unstable();
        assert_eq!(sem, [14_700_001, 14_700_002, 14_700_003, 14_700_004]);
        // Com 20% a mais a partir de 80 de ligação, a mais fraca entra.
        assert!(melhores(&livres, &[], &[(80.0, 0.0, 20.0)], &Resistencias::default()).contains(&14_700_005));
        assert!(!melhores(&livres, &[], &[(80.0, 40.0, 20.0)], &Resistencias::default()).contains(&14_700_005));
        // Iguais às de hoje: não troca.
        let iguais = [1, 2, 3, 4, 5].map(|i| link(14_700_000 + i, 3, 1.0));
        let hoje = [14_700_002, 14_700_003, 14_700_004, 14_700_005];
        let mut fica = melhores(&iguais, &hoje, &[], &Resistencias::default());
        fica.sort_unstable();
        assert_eq!(fica, hoje);
    }

    /// Com -17% de relâmpago entram as de relâmpago, mesmo mais fracas.
    #[test]
    fn cobre_a_maior_fraqueza() {
        let do_elemento = |elemento: usize, nivel: u32, quantas: usize| {
            let mut series = HashSet::new();
            let mut ids: Vec<u64> = include_str!("links.txt").lines().map(|linha| linha[..8].parse().unwrap()).collect();
            ids.retain(|id| dados_da(*id).is_some_and(|dados| dados.elemento == elemento && dados.de_verdade > 0 && series.insert(dados.de_verdade)));
            ids.into_iter().take(quantas).map(|id| link(id, nivel, 0.0)).collect::<Vec<_>>()
        };
        let elementos = |livres: &[Link], hoje: &[u64], sem: Resistencias| {
            let mut quais: Vec<_> = melhores(livres, hoje, &[], &sem).iter().map(|id| dados_da(*id).unwrap().elemento).collect();
            quais.sort_unstable();
            quais
        };
        let raio = [0.0, 0.0, 0.0, -17.0, 0.0];
        // A Sasuke é de relâmpago e a Naruto de vento.
        assert_eq!((dados_da(14_700_002).unwrap().elemento, dados_da(14_700_001).unwrap().elemento), (3, 2));
        let livres = [do_elemento(0, 9, 20), do_elemento(3, 8, 4)].concat();
        assert_eq!(elementos(&livres, &[], raio), [3, 3, 3, 3]);
        assert_eq!(elementos(&livres, &[], Resistencias::default()), [0, 0, 0, 0]);
        // Mesmo as que ainda não chegam ao primeiro degrau; só faltando é que entram outras.
        let fracas = [do_elemento(0, 9, 4), do_elemento(3, 3, 4)].concat();
        assert_eq!(elementos(&fracas, &[], raio), [3, 3, 3, 3]);
        assert_eq!(elementos(&fracas[..6], &[], raio), [0, 0, 3, 3]);
        // Duas fraquezas: vale a maior.
        let duas = [do_elemento(0, 8, 4), do_elemento(3, 8, 4)].concat();
        assert_eq!(elementos(&duas, &[], [-3.0, 0.0, 0.0, -20.0, 0.0]), [3, 3, 3, 3]);
        assert_eq!(elementos(&duas, &[], [-3.0, 0.0, 0.0, -9.0, 0.0]), [3, 3, 3, 3]);
        // Cada elemento recebe o que o vence: água, fogo, vento, relâmpago e terra.
        let de_tudo: Vec<Link> = (0..5).flat_map(|elemento| do_elemento(elemento, 5, 4)).collect();
        for fraco in 0..5 {
            let mut sem = [5.0; 5];
            sem[fraco] = -15.0;
            assert_eq!(elementos(&de_tudo, &[], sem), [fraco; 4]);
        }
        // O que as cartas de hoje já somam não esconde a fraqueza.
        let mut links = Links::novos();
        let hoje = do_elemento(3, 8, 4);
        let ordem = [Vez { quem: 1, id: 5, serie: Some(9999) }];
        let postos: Vec<Encaixe> = hoje.iter().zip(0..).map(|(link, lugar)| (1, lugar, link.id)).collect();
        links.resistencias = vec![[0.0, 0.0, 0.0, 2.0, 0.0]];
        let leitura = Leitura { links: vec![livres.clone()], postos, ..Leitura::default() };
        assert!(links.leu(leitura, false, &ordem).unwrap().unwrap().contains("já eram"));
        assert_eq!(links.resistencias, [[0.0, 0.0, 0.0, -10.0, 0.0]]);
    }

    #[test]
    fn nao_tira_a_carta_que_nao_conhece() {
        let mut links = Links::novos();
        links.agora = vec![(1, 0, 5)];
        links.leitura.links = vec![vec![link(5, 9, 0.0), link(6, 9, 0.0)]];
        links.planejar(&[Vez { quem: 1, id: 5, serie: Some(1) }]);
        assert_eq!(links.alvo, [(1, 0, 5)]);
    }
}
