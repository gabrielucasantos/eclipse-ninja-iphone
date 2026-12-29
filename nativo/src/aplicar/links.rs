//! Os Assist Links: quatro cartas por ninja, e cada carta em um ninja só. Quem age primeiro escolhe primeiro.
//! Só duas mensagens, ler e pôr ou tirar: as vizinhas gastam itens (196803) ou limpam os outros ninjas (196805).

use super::encaixe::{Encaixe, feito, iguais, proximo};
use super::mensagem::{Carta, Ouvinte, Resposta, SEGUNDA_SENHA, pediu_senha, tela_aberta};
use super::{Etapa, Vez};
use ruffle_core::{Argument, Player};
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
/// A soma dos níveis que dá cada degrau de resistência, e a que libera a habilidade conjunta.
const DEGRAUS: [u32; 3] = [16, 24, 32];
const NIVEL_DA_CONJUNTA: f64 = 25.0;
/// As melhores por nível e as melhores por grau de ligação que entram na conta.
const CANDIDATAS: usize = 14;
/// Cada um dos 16 lugares pede até três: esvaziar, soltar a carta e pôr. Na ida e na volta, com folga para as recusas.
const MUDANCAS_NO_MAXIMO: usize = 120;
const RECUSAS_NO_MAXIMO: usize = 3;

/// Uma carta que o jogador tem, vista por um ninja: o grau de ligação é de cada par.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Link {
    id: u64,
    nivel: u32,
    ligacao: f64,
}

/// O que se soma com o grau de ligação e o nível: os dois mínimos e a porcentagem.
type Faixa = (f64, f64, f64);

/// De cada carta: a série que o jogo compara, a de verdade e os ninjas dela.
struct Dados {
    serie: u32,
    de_verdade: u32,
    ninjas: Vec<u32>,
}

/// Tirado de `NinjaAssistCardCFG.xml` e `NinjaInfoCFG.xml`: muitas cartas dizem série 0 e são de um ninja que tem uma.
fn dados_da(carta: u64) -> Option<&'static Dados> {
    static TABELA: OnceLock<HashMap<u64, Dados>> = OnceLock::new();
    let ler = |linha: &str| {
        let mut partes = linha.split(' ');
        let id = partes.next()?.parse().ok()?;
        let (serie, de_verdade) = (partes.next()?.parse().ok()?, partes.next()?.parse().ok()?);
        Some((id, Dados { serie, de_verdade, ninjas: partes.next()?.split(',').filter_map(|id| id.parse().ok()).collect() }))
    };
    TABELA.get_or_init(|| include_str!("links.txt").lines().filter_map(ler).collect()).get(&carta)
}

/// A regra do jogo: a carta não pode ser da série do ninja, nem as duas sem série. As outras duas são cautela.
fn pode(carta: u64, vez: &Vez) -> bool {
    let (Some(dados), Some(serie)) = (dados_da(carta), vez.serie) else { return false };
    dados.serie != serie && (serie == 0 || dados.de_verdade != serie) && !dados.ninjas.contains(&vez.id)
}

fn nota(cartas: &[Link], faixas: &[Faixa]) -> f64 {
    let ligacao: f64 = cartas.iter().map(|link| link.ligacao).sum();
    let nivel = f64::from(cartas.iter().map(|link| link.nivel).sum::<u32>());
    let extra = faixas.iter().filter(|faixa| ligacao >= faixa.0 && nivel >= faixa.1).map(|faixa| faixa.2).fold(0.0, f64::max);
    let forca: f64 = cartas.iter().map(|link| FORCA_DO_NIVEL[(link.nivel as usize).min(FORCA_DO_NIVEL.len() - 1)]).sum();
    let degrau = DEGRAUS.iter().filter(|degrau| cartas.len() == POR_NINJA && nivel >= f64::from(**degrau)).count();
    // O degrau e a ligação só desempatam.
    (forca * (1.0 + extra / 100.0)).round() + degrau as f64 / 10.0 + ligacao.min(1e6) / 1e8
}

/// As melhores cartas para um ninja entre as `livres`. Fica com as de hoje se nenhuma troca soma nada.
fn melhores(livres: &[Link], hoje: &[u64], faixas: &[Faixa]) -> Vec<u64> {
    let mut por_nivel = livres.to_vec();
    let tem = |link: &Link| hoje.contains(&link.id);
    por_nivel.sort_by(|a, b| (b.nivel, tem(b)).cmp(&(a.nivel, tem(a))).then(b.ligacao.total_cmp(&a.ligacao)).then(a.id.cmp(&b.id)));
    let mut por_ligacao = por_nivel.clone();
    por_ligacao.sort_by(|a, b| b.ligacao.total_cmp(&a.ligacao));
    let mut candidatas: Vec<Link> = por_nivel.iter().take(CANDIDATAS).copied().collect();
    for link in por_ligacao.iter().take(CANDIDATAS).chain(livres.iter().filter(|link| tem(link))) {
        if !candidatas.contains(link) {
            candidatas.push(*link);
        }
    }
    let de_agora: Vec<Link> = livres.iter().filter(|link| tem(link)).copied().collect();
    let mut melhor = (nota(&de_agora, faixas), de_agora);
    let mut escolhidas = Vec::new();
    tentar(&candidatas, 0, &mut escolhidas, faixas, &mut melhor);
    melhor.1.iter().map(|link| link.id).collect()
}

/// Duas do mesmo personagem o jogo pode recusar.
fn combinam(cartas: &[Link]) -> bool {
    let series: Vec<u32> = cartas.iter().filter_map(|link| Some(dados_da(link.id)?.de_verdade)).filter(|serie| *serie > 0).collect();
    (1..series.len()).all(|i| !series[..i].contains(&series[i]))
}

fn tentar(candidatas: &[Link], de: usize, escolhidas: &mut Vec<Link>, faixas: &[Faixa], melhor: &mut (f64, Vec<Link>)) {
    if !combinam(escolhidas) {
        return;
    }
    let nota = nota(escolhidas, faixas);
    if nota > melhor.0 {
        *melhor = (nota, escolhidas.clone());
    }
    if escolhidas.len() == POR_NINJA {
        return;
    }
    for i in de..candidatas.len() {
        escolhidas.push(candidatas[i]);
        tentar(candidatas, i + 1, escolhidas, faixas, melhor);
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
}

impl Links {
    pub fn novos() -> Self {
        let (antes, agora, alvo) = (Vec::new(), Vec::new(), Vec::new());
        Self { fase: Fase::Comecar, ouvinte: None, leitura: Leitura::default(), antes, agora, alvo, recusadas: Vec::new(), mudancas: 0, voltando: None }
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
        for (vez, links) in ordem.iter().zip(&self.leitura.links) {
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
            let escolhidas = melhores(&livres, &hoje.iter().map(|encaixe| encaixe.2).collect::<Vec<_>>(), &self.leitura.faixas);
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
        Some(Ok(match fora {
            0 => "os Assist Links também".into(),
            1 => "os Assist Links também (1 ninja de fora do time cedeu cartas)".into(),
            _ => format!("os Assist Links também ({fora} ninjas de fora do time cederam cartas)"),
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
                    return Some(Err("não mexi nos Assist Links porque a janela deles está aberta: feche e aplique de novo".into()));
                }
                self.ouvinte = Ouvinte::novo(player, QUAIS);
                if self.ouvinte.is_none() {
                    return Some(Err(self.sem_leitura()));
                }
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
        Some(Link { id: numero(dados, 0)? as u64, nivel: numero(dados, 1)? as u32, ligacao: numero(dados, 2).unwrap_or(0.0) })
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
        Link { id, nivel, ligacao }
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
        let mut sem = melhores(&livres, &[], &[]);
        sem.sort_unstable();
        assert_eq!(sem, [14_700_001, 14_700_002, 14_700_003, 14_700_004]);
        // Com 20% a mais a partir de 80 de ligação, a mais fraca entra.
        assert!(melhores(&livres, &[], &[(80.0, 0.0, 20.0)]).contains(&14_700_005));
        assert!(!melhores(&livres, &[], &[(80.0, 40.0, 20.0)]).contains(&14_700_005));
        // Iguais às de hoje: não troca.
        let iguais = [1, 2, 3, 4, 5].map(|i| link(14_700_000 + i, 3, 1.0));
        let hoje = [14_700_002, 14_700_003, 14_700_004, 14_700_005];
        let mut fica = melhores(&iguais, &hoje, &[]);
        fica.sort_unstable();
        assert_eq!(fica, hoje);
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
