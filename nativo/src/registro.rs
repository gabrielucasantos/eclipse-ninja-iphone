//! As lutas do jogador no PvP e no Teste do Ápice. Cada uma é anotada sozinha quando a tela do resultado abre, e
//! `comp.rs` e `comp/apice.rs` usam o que elas ensinam para sugerir um time só.
//!
//! Uma derrota não diz qual ninja foi mal, só que aquele time perdeu. Por isso há duas contas: quanto cada time
//! inteiro vence, e quanto cada ninja ajuda, que só aparece comparando as lutas com e sem ele, dos dois lados.

use crate::jogo::formacao_normal;
use ruffle_core::Player;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Quantas lutas guardar de cada campo: as antigas saem quando entram novas.
const POR_CAMPO: usize = 40;
/// Depois disso os times que se enfrentam já mudaram, em segundos.
const VALIDADE: u64 = 30 * DIA;
const DIA: u64 = 24 * 3600;
/// Um time começa valendo como quem venceu 6 de 8 (75%): uma derrota só não o condena, e uma vitória só não o consagra.
const VITORIAS_DE_SAIDA: f64 = 6.0;
const LUTAS_DE_SAIDA: f64 = 8.0;
/// Abaixo disto é hora de trocar o time. Quem fica acima continua.
const APROVADO: f64 = 0.65;
/// Quantas lutas neutras cada ninja tem de saída, e quantas voltas a conta dá até parar de mudar.
const CAUTELA: f64 = 4.0;
const VOLTAS: usize = 60;
/// Com menos lutas que isto não dá para falar de um ninja.
const PARA_FALAR: usize = 3;

const LUTA: &str = "com.tencent.morefun.naruto.plugin.battle.view::BattleView";
const DADOS: &str = "com.tencent.morefun.naruto.plugin.battle.data::BattleData";
const APLICACAO: &str = "base::ApplicationData";
const SITUACAO: &str = "singleton.getModel('battleStart')";
/// No jogo a patente vai de 1 (Genin) a 6 (Sábio).
const EVENTO: &str = "singleton.getModel('arena.IArena').arena_theme_info";
const PATENTES: usize = 6;
/// Os `FightStartType` do Ápice (`ARENA_THEME`) e do PvP de um contra um: `PVP_LEISURE_ARENA`, `PVP_ARENA`,
/// `RANK_BATTLE` e `FAIR_PK`, a Ranked Battle. O servidor também manda o Ápice com um dos tipos do PvP: `do_apice` separa.
const DO_APICE: i32 = 67;
const DO_PVP: [i32; 4] = [10, 11, 15, 71];
/// Se é uma luta contra outro jogador, e não contra monstros.
pub fn contra_jogador(tipo: i32) -> bool {
    tipo == DO_APICE || DO_PVP.contains(&tipo)
}
/// O campo das lutas de PvP: os menores são as patentes do Ápice. A build 28 separava em dois modos, acima deste.
pub const PVP: usize = PATENTES;
/// De quantas lutas é o placar recente, e quantos times o histórico mostra.
const RECENTES: usize = 10;
const TIMES_NO_HISTORICO: usize = 5;
/// Os números dos ninjas: abaixo ficam os personagens principais, e acima as invocações.
const NINJAS: std::ops::Range<u32> = 11_000_000..20_000_000;

/// Os três ninjas, em ordem crescente: o principal vai em todos os times.
pub type Tres = [u32; 3];

pub fn tres(mut ninjas: Tres) -> Tres {
    ninjas.sort_unstable();
    ninjas
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Luta {
    /// A patente do Ápice, de 0 a 5, ou `PVP`; nada se o jogo não disse a patente, e aí a luta conta em todas.
    campo: Option<usize>,
    meus: Tres,
    /// Quem não chegou a aparecer falta.
    deles: Vec<u32>,
    venceu: bool,
    /// Em segundos desde 1970.
    quando: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Registro {
    /// Da mais antiga à mais nova.
    lutas: Vec<Luta>,
}

impl Registro {
    fn anotar(&mut self, luta: Luta) {
        let agora = luta.quando;
        self.lutas.push(luta);
        self.limpar(agora);
    }

    /// As lutas que a build 28 separou em modos.
    fn juntar_o_pvp(&mut self) {
        self.lutas.iter_mut().for_each(|luta| luta.campo = luta.campo.map(|campo| campo.min(PVP)));
    }

    fn limpar(&mut self, agora: u64) {
        let mut de_cada: HashMap<Option<usize>, usize> = HashMap::new();
        let mut lutas = std::mem::take(&mut self.lutas);
        lutas.reverse();
        lutas.retain(|luta| {
            let quantas = de_cada.entry(luta.campo).or_default();
            *quantas += 1;
            *quantas <= POR_CAMPO && agora.saturating_sub(luta.quando) < VALIDADE
        });
        lutas.reverse();
        self.lutas = lutas;
    }

    /// Cada edição do Ápice muda os ninjas e os rivais: as lutas de antes desta saem, e as do PvP ficam.
    fn nova_edicao(&mut self, inicio: u64) {
        self.lutas.retain(|luta| luta.campo.is_some_and(|campo| campo >= PVP) || luta.quando >= inicio);
    }

    fn do_campo(&self, campo: usize) -> impl Iterator<Item = &Luta> {
        self.lutas.iter().filter(move |luta| luta.campo.map_or(campo < PATENTES, |outro| outro == campo))
    }

    /// Todas as do Ápice, ou todas as do PvP.
    fn do_mesmo_jogo(&self, campo: usize) -> impl Iterator<Item = &Luta> {
        self.lutas.iter().filter(move |luta| luta.campo.is_some_and(|outro| outro >= PVP) == (campo >= PVP))
    }

    /// Quantas venceu das últimas, e quantas foram.
    pub fn recentes(&self, campo: usize) -> [usize; 2] {
        let mut lutas: Vec<_> = self.do_campo(campo).map(|luta| luta.venceu).collect();
        lutas.drain(..lutas.len().saturating_sub(RECENTES));
        [lutas.iter().filter(|venceu| **venceu).count(), lutas.len()]
    }

    /// Os últimos times que usou no campo, do mais novo ao mais antigo, com quantas venceu e quantas lutou com cada um.
    pub fn historico(&self, campo: usize) -> Vec<(Tres, [usize; 2])> {
        let times = self.times(campo).into_iter().take(TIMES_NO_HISTORICO);
        times.map(|(time, _)| (time, <[usize; 2]>::from(self.placar(campo, time)))).collect()
    }

    /// Quantas venceu e quantas lutou com este time na patente.
    pub fn placar(&self, campo: usize, time: Tres) -> (usize, usize) {
        let lutas = self.do_campo(campo).filter(|luta| luta.meus == time);
        lutas.fold((0, 0), |(vitorias, total), luta| (vitorias + usize::from(luta.venceu), total + 1))
    }

    /// Os times que lutaram na patente, sem repetir, com quanto se espera que cada um vença.
    fn times(&self, campo: usize) -> Vec<(Tres, f64)> {
        let mut times: Vec<(Tres, f64)> = Vec::new();
        // Do mais novo ao mais antigo: num empate vale o que ele usa agora.
        for luta in self.do_campo(campo).collect::<Vec<_>>().into_iter().rev() {
            if times.iter().all(|(time, _)| *time != luta.meus) {
                let (vitorias, total) = self.placar(campo, luta.meus);
                times.push((luta.meus, (vitorias as f64 + VITORIAS_DE_SAIDA) / (total as f64 + LUTAS_DE_SAIDA)));
            }
        }
        times
    }

    /// Os que já venceram na patente e continuam vencendo o bastante, do melhor ao pior.
    pub fn aprovados(&self, campo: usize) -> Vec<Tres> {
        let mut times = self.times(campo);
        times.retain(|(time, espera)| *espera >= APROVADO && self.placar(campo, *time).0 > 0);
        times.sort_by(|a, b| b.1.total_cmp(&a.1));
        times.into_iter().map(|(time, _)| time).collect()
    }

    /// Os que perderam demais na patente para serem sugeridos de novo.
    pub fn reprovados(&self, campo: usize) -> Vec<Tres> {
        self.times(campo).into_iter().filter(|(_, espera)| *espera < APROVADO).map(|(time, _)| time).collect()
    }

    /// Quanto cada ninja muda a chance de vencer: positivo ajuda, negativo atrapalha. Cada luta se divide entre os dois
    /// lados, então quem perde junto de um ninja que costuma vencer leva mais da culpa que ele. Vale entre patentes,
    /// mas não do Ápice para o PvP: lá os ninjas são emprestados e iguais.
    pub fn ajuda_de_cada(&self, campo: usize) -> HashMap<u32, f64> {
        let mut ajuda: HashMap<u32, f64> = HashMap::new();
        let lados = |luta: &Luta| -> Vec<(u32, f64)> {
            luta.meus.iter().map(|id| (*id, 1.0)).chain(luta.deles.iter().map(|id| (*id, -1.0))).collect()
        };
        let lutas: Vec<(Vec<(u32, f64)>, f64)> =
            self.do_mesmo_jogo(campo).map(|luta| (lados(luta), if luta.venceu { 0.5 } else { -0.5 })).collect();
        let mut ids: Vec<u32> = lutas.iter().flat_map(|(quem, _)| quem.iter().map(|(id, _)| *id)).collect();
        ids.sort_unstable();
        ids.dedup();
        for _ in 0..VOLTAS {
            for &id in &ids {
                let (mut soma, mut peso) = (0.0, CAUTELA);
                for (quem, resultado) in &lutas {
                    // Um ninja que está dos dois lados não explica a luta.
                    let lado: f64 = quem.iter().filter(|(outro, _)| *outro == id).map(|(_, lado)| lado).sum();
                    if lado != 0.0 {
                        let outros: f64 = quem.iter().filter(|(outro, _)| *outro != id).map(|(outro, lado)| lado * ajuda.get(outro).copied().unwrap_or(0.0)).sum();
                        soma += lado * (resultado - outros);
                        peso += lado * lado;
                    }
                }
                ajuda.insert(id, soma / peso);
            }
        }
        ajuda
    }

    /// Entre os ninjas que ele usou o bastante, quem mais ajudou e quem mais atrapalhou, se der para dizer.
    pub fn extremos(&self, campo: usize) -> (Option<u32>, Option<u32>) {
        let ajuda = self.ajuda_de_cada(campo);
        let mut usados: Vec<u32> = self.do_mesmo_jogo(campo).flat_map(|luta| luta.meus).collect();
        usados.sort_unstable();
        let vezes = |id: u32| usados.iter().filter(|outro| **outro == id).count();
        let mut quem: Vec<(u32, f64)> = usados.iter().filter(|id| vezes(**id) >= PARA_FALAR).map(|id| (*id, ajuda[id])).collect();
        quem.dedup();
        quem.sort_by(|a, b| b.1.total_cmp(&a.1));
        // Três que só lutaram juntos têm o mesmo número: não dá para separar um deles.
        let so_ele = |i: usize, vizinho: usize| quem.get(vizinho).is_none_or(|outro| (outro.1 - quem[i].1).abs() > 1e-6);
        let melhor = quem.first().filter(|(_, valor)| *valor > 0.0 && so_ele(0, 1)).map(|(id, _)| *id);
        let ultimo = quem.len().saturating_sub(1);
        let pior = quem.last().filter(|(_, valor)| *valor < 0.0 && so_ele(ultimo, ultimo.wrapping_sub(1))).map(|(id, _)| *id);
        (melhor, pior)
    }

    #[cfg(test)]
    pub fn de_teste(lutas: &[(usize, Tres, &[u32], bool)]) -> Self {
        let luta = |(campo, meus, deles, venceu): &(usize, Tres, &[u32], bool)| Luta { campo: Some(*campo), meus: tres(*meus), deles: deles.to_vec(), venceu: *venceu, quando: 1 };
        Self { lutas: lutas.iter().map(luta).collect() }
    }
}

/// O que a tela da luta mostra agora.
struct Vista {
    /// Muda a cada luta.
    numero: f64,
    tipo: i32,
    meus: Vec<u32>,
    deles: Vec<u32>,
    /// Se venceu, com a tela do resultado aberta.
    resultado: Option<bool>,
}

fn numeros(lido: Option<Vec<Vec<Vec<f64>>>>) -> Vec<Option<f64>> {
    let campos = lido.and_then(|itens| itens.into_iter().next()).unwrap_or_default();
    campos.into_iter().map(|campo| campo.first().copied()).collect()
}

/// Em que campo contar a luta deste time.
fn campo(player: &mut Player, tipo: i32, meus: &[u32]) -> Option<usize> {
    let patente = numeros(player.read_list(APLICACAO, EVENTO, &["level"])).first().copied().flatten();
    let patente = patente.and_then(|patente| (patente as usize).checked_sub(1)).filter(|patente| *patente < PATENTES);
    if tipo == DO_APICE || (patente.is_some() && do_apice(player, meus)) { patente } else { Some(PVP) }
}

/// O Ápice tem uma formação só dele: um time que não é o da formação normal veio de lá.
fn do_apice(player: &mut Player, meus: &[u32]) -> bool {
    let normal = formacao_normal(player);
    !normal.is_empty() && !meus.iter().all(|id| normal.contains(id))
}

/// Quando a edição do Ápice que está aberta começou. Datas que não são de uma edição (zero, de um dia só ou que não
/// incluem agora) não valem: apagariam lutas à toa.
fn inicio_da_edicao(player: &mut Player, agora: u64) -> Option<u64> {
    let datas = numeros(player.read_list(APLICACAO, EVENTO, &["beginTime", "endTime"]));
    let [Some(inicio), Some(fim)] = datas[..] else { return None };
    let (inicio, fim) = (inicio as u64, fim as u64);
    (inicio > 0 && fim > inicio + DIA && (inicio..=fim).contains(&agora)).then_some(inicio)
}

fn ver(player: &mut Player) -> Option<Vista> {
    let dados = numeros(player.read_list(DADOS, "singleton", &["fightType", "isReplay", "isSharedReplaying"]));
    let [Some(tipo), repete, repete_outro] = dados[..] else { return None };
    let sim = |valor: Option<f64>| valor.is_some_and(|valor| valor > 0.0);
    let tipo = tipo as i32;
    if !contra_jogador(tipo) || sim(repete) || sim(repete_outro) {
        return None;
    }
    let situacao = numeros(player.read_list(APLICACAO, SITUACAO, &["startTime", "isWatch", "isWin"]));
    let [Some(numero), assiste, venceu] = situacao[..] else { return None };
    if sim(assiste) {
        return None;
    }
    let mut lado = |qual: &str| {
        let ninjas = player.read_list_on_stage(LUTA, &format!("#uiData.{qual}.ninjas"), &["id", "isPetNinja"]).unwrap_or_default();
        let ninjas = ninjas.into_iter().filter(|dados| !sim(dados[1].first().copied()));
        ninjas.filter_map(|dados| dados[0].first().map(|id| *id as u32)).filter(|id| NINJAS.contains(id)).collect::<Vec<_>>()
    };
    let (meus, deles) = (lado("ours"), lado("theirs"));
    let acabou = player.read_list_on_stage(LUTA, "#fightOverView", &[]).is_some_and(|tela| !tela.is_empty());
    Some(Vista { numero, tipo, meus, deles, resultado: acabou.then(|| sim(venceu)) })
}

/// Uma luta que está acontecendo.
#[derive(Default)]
struct Atual {
    numero: f64,
    campo: Option<usize>,
    meus: Vec<u32>,
    deles: Vec<u32>,
    anotada: bool,
}

/// Guarda os três primeiros de cada lado: quem entra depois é invocado no meio da luta, e quem cai sai da lista.
fn juntar(time: &mut Vec<u32>, vistos: Vec<u32>) {
    for id in vistos {
        if time.len() < 3 && !time.contains(&id) {
            time.push(id);
        }
    }
}

pub struct Anotador {
    arquivo: PathBuf,
    pub registro: Registro,
    atual: Option<Atual>,
}

impl Anotador {
    pub fn novo(arquivo: PathBuf) -> Self {
        let mut registro: Registro = std::fs::read(&arquivo).ok().and_then(|dados| serde_json::from_slice(&dados).ok()).unwrap_or_default();
        registro.juntar_o_pvp();
        registro.limpar(agora());
        Self { arquivo, registro, atual: None }
    }

    /// Esquece as lutas das edições passadas do Ápice, se o jogo disser quando esta começou.
    pub fn esquecer_as_passadas(&mut self, player: &mut Player) {
        let Some(inicio) = inicio_da_edicao(player, agora()) else { return };
        let antes = self.registro.lutas.len();
        self.registro.nova_edicao(inicio);
        let sairam = antes - self.registro.lutas.len();
        if sairam > 0 {
            tracing::warn!("Lutas: edição nova do Ápice, {sairam} lutas das passadas saíram");
            self.guardar();
        }
    }

    fn guardar(&self) {
        if let Err(e) = std::fs::write(&self.arquivo, serde_json::json!(self.registro).to_string()) {
            tracing::error!("Não guardou as lutas: {e}");
        }
    }

    /// Chamar algumas vezes por segundo enquanto a tela da luta está aberta.
    pub fn olhar(&mut self, player: &mut Player) {
        // Sem número a luta já acabou e a tela dela ainda não saiu: o jogo também esqueceu se era só para assistir.
        let Some(vista) = ver(player).filter(|vista| vista.numero >= 0.0) else { return };
        if self.atual.as_ref().is_some_and(|atual| atual.numero != vista.numero) {
            self.fechou(player);
        }
        let atual = self.atual.get_or_insert_with(|| Atual { numero: vista.numero, ..Atual::default() });
        juntar(&mut atual.meus, vista.meus);
        juntar(&mut atual.deles, vista.deles);
        // Ao vencer ele pode subir: vale a patente em que a luta começou.
        if atual.campo.is_none() && atual.meus.len() == 3 {
            atual.campo = campo(player, vista.tipo, &atual.meus);
        }
        if let Some(venceu) = vista.resultado {
            self.anotar(venceu);
        }
    }

    fn anotar(&mut self, venceu: bool) {
        let Some(atual) = self.atual.as_mut().filter(|atual| !atual.anotada) else { return };
        atual.anotada = true;
        let Ok(meus) = Tres::try_from(atual.meus.clone()) else {
            tracing::warn!("Lutas: não anotou a luta, só viu {:?} do time", atual.meus);
            return;
        };
        let luta = Luta { campo: atual.campo, meus: tres(meus), deles: atual.deles.clone(), venceu, quando: agora() };
        tracing::warn!("Lutas: anotou {luta:?}");
        self.registro.anotar(luta);
        self.guardar();
    }

    /// A tela da luta fechou. O servidor pode mandar não abrir a do resultado, e no Ápice quem o mostra é a tela da arena:
    /// aí vale o que o jogo guardou.
    pub fn fechou(&mut self, player: &mut Player) {
        if self.atual.as_ref().is_some_and(|atual| !atual.anotada) {
            let lido = player.read_list(APLICACAO, SITUACAO, &["isWin", "faildReason"]).and_then(|lido| lido.into_iter().next());
            let valor = |i: usize| lido.as_ref().and_then(|dados| dados[i].first()).copied();
            match (valor(0), valor(1).unwrap_or(0.0)) {
                (Some(venceu), 0.0) => {
                    tracing::warn!("Lutas: fechou sem a tela do resultado");
                    self.anotar(venceu > 0.0);
                }
                _ => tracing::warn!("Lutas: a luta foi interrompida, e não foi anotada"),
            }
        }
        self.atual = None;
    }
}

pub fn agora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |passou| passou.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Tres = [1, 2, 3];
    const B: Tres = [4, 5, 6];

    fn com(resultados: &str) -> Registro {
        let lutas: Vec<_> = resultados.chars().map(|letra| (1, A, &[7, 8, 9][..], letra == 'v')).collect();
        Registro::de_teste(&lutas)
    }

    #[test]
    fn troca_quem_perde_e_mantem_quem_vence() {
        for fica in ["v", "vd", "dv", "vvd", "ddvv", "vvvd", "vvvvvvdddd"] {
            assert_eq!((com(fica).aprovados(1), com(fica).reprovados(1)), (vec![A], vec![]), "{fica}");
        }
        for sai in ["dd", "vdd", "vvvddd", "vvvvvddddd"] {
            assert_eq!((com(sai).aprovados(1), com(sai).reprovados(1)), (vec![], vec![A]), "{sai}");
        }
        // Uma derrota só não reprova, mas também não segura o time.
        assert_eq!((com("d").aprovados(1), com("d").reprovados(1)), (vec![], vec![]));
        // Cada patente tem o seu placar.
        assert!(com("vv").aprovados(0).is_empty());
        let dois = Registro::de_teste(&[(1, A, &[], true), (1, A, &[], false), (1, B, &[], true), (1, B, &[], true)]);
        assert_eq!(dois.aprovados(1), [B, A]);
        assert_eq!(dois.placar(1, A), (1, 2));
    }

    #[test]
    fn descobre_quem_atrapalha() {
        // O 3 perde com qualquer colega; o 1 e o 2 vencem sem ele.
        let registro = Registro::de_teste(&[
            (1, [1, 2, 3], &[20, 21, 22], false),
            (1, [1, 2, 3], &[23, 24, 25], false),
            (1, [1, 2, 4], &[26, 27, 28], true),
            (1, [1, 2, 4], &[29, 30, 31], true),
            (1, [1, 5, 3], &[32, 33, 34], false),
            (1, [1, 2, 6], &[35, 36, 37], true),
        ]);
        let ajuda = registro.ajuda_de_cada(1);
        assert!(ajuda[&3] < -0.1 && ajuda[&3] < ajuda[&5] && ajuda[&2] > 0.0, "{ajuda:?}");
        // Quem me venceu vale mais do que quem eu venci.
        assert!(ajuda[&20] > 0.0 && ajuda[&26] < 0.0);
        assert_eq!(registro.extremos(1), (Some(2), Some(3)));
        // Três que só lutaram juntos: não dá para dizer qual foi mal.
        assert_eq!(com("dddd").extremos(1), (None, None));
    }

    #[test]
    fn o_pvp_e_um_so() {
        // 7 e 8 são os modos da build 28.
        let mut registro = Registro::de_teste(&[(PVP, A, &[], true), (7, A, &[], false), (8, B, &[], true), (0, A, &[], true)]);
        registro.juntar_o_pvp();
        assert_eq!(registro.historico(PVP), [(B, [1, 1]), (A, [1, 2])]);
        assert_eq!((registro.recentes(PVP), registro.recentes(0)), ([2, 3], [1, 1]));
        assert_eq!((registro.do_mesmo_jogo(PVP).count(), registro.do_mesmo_jogo(3).count()), (3, 1));
        registro.lutas.extend(Registro::de_teste(&[(PVP, B, &[][..], false); RECENTES]).lutas);
        assert_eq!(registro.recentes(PVP), [0, RECENTES]);
    }

    #[test]
    fn se_limpa_sozinho() {
        let mut registro = Registro::default();
        let luta = |campo, quando| Luta { campo: Some(campo), meus: A, deles: vec![7, 8, 9], venceu: true, quando };
        registro.anotar(luta(0, 100));
        for quando in 0..500 {
            registro.anotar(luta(1, 100 + quando));
        }
        // Lutar muito em uma patente não apaga as outras.
        assert_eq!(registro.lutas.len(), POR_CAMPO + 1);
        assert_eq!((registro.lutas[0].campo, registro.lutas[1].quando), (Some(0), 560));
        assert!(serde_json::json!(registro).to_string().len() < 5000);
        registro.anotar(luta(2, 100 + VALIDADE));
        assert_eq!(registro.lutas.first().unwrap().quando, 560);
        registro.anotar(luta(2, 10_000 + VALIDADE));
        assert_eq!(registro.lutas.len(), 2);
    }

    /// Com as classes imitadas: anota uma vez cada luta do Ápice, e nenhuma outra.
    #[test]
    fn anota_as_lutas_do_jogo() {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/registro/registro.abc"));
        let mut player = player.lock().unwrap();
        let pasta = std::env::temp_dir().join(format!("registro-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let arquivo = pasta.join("lutas.json");
        let mut anotador = Anotador::novo(arquivo.clone());
        let chamar = |player: &mut Player, o_que: &str| _ = player.read_texts("Principal", o_que).unwrap();
        let olhar = |anotador: &mut Anotador, player: &mut Player| {
            for _ in 0..3 {
                anotador.olhar(player);
                player.run_frame();
            }
        };
        chamar(&mut player, "lutar(67,2)");
        olhar(&mut anotador, &mut player);
        // No meio um dos meus cai e entra um clone.
        chamar(&mut player, "cair(0)");
        olhar(&mut anotador, &mut player);
        assert!(anotador.registro.lutas.is_empty());
        chamar(&mut player, "acabar(true)");
        olhar(&mut anotador, &mut player);
        let primeira = &anotador.registro.lutas[..];
        assert_eq!(primeira.len(), 1);
        assert_eq!((primeira[0].campo, primeira[0].meus, primeira[0].venceu), (Some(1), [11_000_001, 11_000_002, 11_000_003], true));
        assert_eq!(primeira[0].deles, [11_000_011, 11_000_012, 11_000_013]);
        chamar(&mut player, "fechar(0)");
        anotador.fechou(&mut player);
        // A seguinte começa com a vitória da anterior ainda na memória do jogo.
        chamar(&mut player, "lutar(67,6)");
        olhar(&mut anotador, &mut player);
        assert_eq!(anotador.registro.lutas.len(), 1);
        chamar(&mut player, "acabar(false)");
        olhar(&mut anotador, &mut player);
        assert_eq!(anotador.registro.lutas.len(), 2);
        assert_eq!((anotador.registro.lutas[1].campo, anotador.registro.lutas[1].venceu), (Some(5), false));
        // Outro tipo de luta, um replay e assistir não contam.
        for (tipo, antes) in [(5, ""), (67, "repetir(0)"), (67, "assistir(0)")] {
            chamar(&mut player, "fechar(0)");
            chamar(&mut player, &format!("lutar({tipo},2)"));
            if !antes.is_empty() {
                chamar(&mut player, antes);
            }
            chamar(&mut player, "acabar(true)");
            olhar(&mut anotador, &mut player);
        }
        assert_eq!(anotador.registro.lutas.len(), 2);
        // A Ranked Battle conta, no campo dela, e não se mistura com o Ápice.
        chamar(&mut player, "fechar(0)");
        chamar(&mut player, "lutar(71,2)");
        chamar(&mut player, "acabar(true)");
        olhar(&mut anotador, &mut player);
        let registro = &anotador.registro;
        assert_eq!((registro.lutas.len(), registro.lutas[2].campo), (3, Some(PVP)));
        let time = [11_000_001, 11_000_002, 11_000_003];
        assert_eq!((registro.placar(PVP, time), registro.placar(1, time)), ((1, 1), (1, 1)));
        assert!(registro.ajuda_de_cada(PVP)[&11_000_001] > registro.ajuda_de_cada(1)[&11_000_001]);
        // A do ranking, em que a força conta, vai para outro campo.
        anotador.fechou(&mut player);
        chamar(&mut player, "fechar(0)");
        chamar(&mut player, "lutar(15,2)");
        chamar(&mut player, "acabar(false)");
        olhar(&mut anotador, &mut player);
        assert_eq!(anotador.registro.lutas[3].campo, Some(PVP));
        // O Ápice não abre a tela do resultado: a luta perde o número, a tela sai e vale o que o jogo guardou.
        anotador.fechou(&mut player);
        for venceu in [true, false] {
            chamar(&mut player, "fechar(0)");
            chamar(&mut player, "lutar(67,3)");
            olhar(&mut anotador, &mut player);
            chamar(&mut player, &format!("encerrar({venceu})"));
            olhar(&mut anotador, &mut player);
            anotador.fechou(&mut player);
            let ultima = anotador.registro.lutas.last().unwrap();
            assert_eq!((ultima.campo, ultima.meus, ultima.venceu, ultima.deles.len()), (Some(2), time, venceu, 3));
        }
        assert_eq!(anotador.registro.lutas.len(), 6);
        // Quem só assistiu não lutou, mesmo depois de o jogo esquecer disso.
        chamar(&mut player, "fechar(0)");
        chamar(&mut player, "lutar(67,3)");
        chamar(&mut player, "assistir(0)");
        olhar(&mut anotador, &mut player);
        chamar(&mut player, "encerrar(true)");
        olhar(&mut anotador, &mut player);
        anotador.fechou(&mut player);
        assert_eq!(anotador.registro.lutas.len(), 6);
        // O servidor manda o Ápice com o tipo do PvP: o time que não é o da formação normal veio de lá.
        for (tipo, formacao, campo) in [(71, 11_000_020, Some(3)), (71, 11_000_000, Some(PVP)), (67, 11_000_000, Some(3))] {
            chamar(&mut player, "fechar(0)");
            chamar(&mut player, &format!("formar({formacao})"));
            chamar(&mut player, &format!("lutar({tipo},4)"));
            olhar(&mut anotador, &mut player);
            chamar(&mut player, "acabar(true)");
            olhar(&mut anotador, &mut player);
            assert_eq!(anotador.registro.lutas.last().unwrap().campo, campo, "{tipo} {formacao}");
        }
        assert_eq!(anotador.registro.lutas.len(), 9);
        // Continua na próxima vez que o app abrir.
        assert_eq!(Anotador::novo(arquivo.clone()).registro, anotador.registro);
        // Datas que não são de uma edição não apagam nada.
        let hoje = agora();
        for (inicio, fim) in [(0, 0), (hoje - 60, hoje + 3600), (hoje + DIA, hoje + 9 * DIA)] {
            chamar(&mut player, &format!("edicao({inicio},{fim})"));
            anotador.esquecer_as_passadas(&mut player);
            assert_eq!(anotador.registro.lutas.len(), 9);
        }
        // Uma edição nova leva as lutas da anterior, e só as do Ápice.
        anotador.registro.lutas.iter_mut().for_each(|luta| luta.quando -= 3 * DIA);
        chamar(&mut player, &format!("edicao({},{})", hoje - DIA, hoje + 5 * DIA));
        anotador.esquecer_as_passadas(&mut player);
        assert!(anotador.registro.lutas.len() == 3 && anotador.registro.lutas.iter().all(|luta| luta.campo == Some(PVP)));
        assert_eq!(Anotador::novo(arquivo).registro, anotador.registro);
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
