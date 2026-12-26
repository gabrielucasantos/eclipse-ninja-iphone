//! Pede ao servidor, com os comandos do próprio jogo, o que a melhor comp precisa e o jogo só carregaria ao
//! abrir as telas dele. São só consultas, uma de cada vez.

use crate::comp::{NIVEL_DA_AJUDA, NIVEL_DAS_TATICAS, TimeDoRanking, principal};
use crate::jogo::{
    DADOS_DA_AJUDA, DADOS_DO_NINJA, LISTA_DAS_TATICAS, LISTA_DOS_NINJAS, MODELO_DAS_TATICAS, MODELO_DOS_NINJAS,
    MODELO_DOS_TALENTOS, NINJAS_DO_JOGADOR, ajudas_liberadas,
};
use ruffle_core::{Argument, HeldObject, Player};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Quanto esperar por uma resposta, e quando o jogo antes precisa baixar o plugin (ajuda ninja e ranking).
const PRAZO: Duration = Duration::from_secs(6);
const PRAZO_DO_PLUGIN: Duration = Duration::from_secs(20);
/// Quantos ninjas pedir de uma vez.
const NINJAS_POR_PEDIDO: usize = 20;

const PLUGIN_DO_RANKING: &str = "com.tencent.morefun.naruto.plugin.rank.command::RequestRankInfoCommand";
/// `RankTypeDef.RANK_BATTLE`, a Batalha de Ranking, entre os jogadores do mesmo servidor.
const RANKING: [Argument; 2] = [Argument::Number(30.0), Argument::Text("RANK.CURRENT_SERVER")];
const MELHORES: f64 = 10.0;
/// Quantos dos que estão logo acima do jogador.
const ACIMA: f64 = 3.0;
/// `ProtoGetOtherPlayerInfoType.DETAIL`: a mesma consulta de quando se abre o time de outro jogador.
const VER_O_TIME: f64 = 2.0;
/// Com menos times que isso, o uso não diz nada.
const TIMES_NO_MINIMO: usize = 3;

/// Os dados de um ninja, na ordem de `DADOS_DO_NINJA`.
pub type Dados = Vec<Vec<f64>>;

#[derive(Clone, Debug, PartialEq)]
enum Passo {
    Ninjas,
    /// Os atributos dos que vieram sem eles, pelo número de cada um na conta.
    Detalhes(Vec<f64>),
    Taticas,
    Talentos,
    Ajuda,
    PluginDoRanking,
    Ranking,
    /// O time de um jogador do ranking.
    Time([f64; 3]),
}

impl Passo {
    fn do_ranking(&self) -> bool {
        matches!(self, Self::PluginDoRanking | Self::Ranking | Self::Time(_))
    }
}

enum Inicio {
    /// Não precisa: o jogo já tem.
    Pulou,
    Pediu(Option<HeldObject>),
    Falhou,
}

struct Atual {
    passo: Passo,
    pedido: Option<HeldObject>,
    desde: Instant,
}

pub struct Pedidos {
    fila: VecDeque<Passo>,
    atual: Option<Atual>,
    /// O nível do personagem principal; nada enquanto os ninjas não chegam.
    nivel: Option<u32>,
    pub detalhes: HashMap<u32, Dados>,
    pub ajudas: Option<Vec<(u32, u32)>>,
    times: Vec<TimeDoRanking>,
    /// Se tudo o que é da conta do jogador respondeu.
    pub completo: bool,
}

impl Pedidos {
    pub fn novo(da_conta: bool, do_ranking: bool) -> Self {
        let mut fila = VecDeque::new();
        if da_conta {
            fila.extend([Passo::Ninjas, Passo::Taticas, Passo::Talentos, Passo::Ajuda]);
        }
        if do_ranking {
            fila.extend([Passo::PluginDoRanking, Passo::Ranking]);
        }
        Self {
            fila,
            atual: None,
            nivel: None,
            detalhes: HashMap::new(),
            ajudas: None,
            times: Vec::new(),
            completo: da_conta,
        }
    }

    pub fn andamento(&self) -> &'static str {
        match self.atual.as_ref().map(|atual| &atual.passo).or(self.fila.front()) {
            Some(passo) if passo.do_ranking() => "Vendo os times do ranking…",
            Some(Passo::Taticas | Passo::Talentos | Passo::Ajuda) => "Pedindo táticas, talentos e ajuda ninja…",
            _ => "Pedindo seus ninjas ao jogo…",
        }
    }

    pub fn times(&mut self) -> Option<Vec<TimeDoRanking>> {
        (self.times.len() >= TIMES_NO_MINIMO).then(|| std::mem::take(&mut self.times))
    }

    /// Dá um passo, e diz se acabou. Quem chama espera um pouco entre um e outro, o que também espaça os pedidos.
    pub fn andar(&mut self, player: &mut Player, agora: Instant) -> bool {
        if let Some(atual) = self.atual.take() {
            match self.respondeu(player, &atual) {
                Some(true) => self.guardar(player, &atual),
                Some(false) => self.falhou(&atual.passo, "o jogo recusou"),
                None => {
                    let baixa = matches!(atual.passo, Passo::PluginDoRanking | Passo::Ajuda);
                    let prazo = if baixa { PRAZO_DO_PLUGIN } else { PRAZO };
                    if agora.duration_since(atual.desde) < prazo {
                        self.atual = Some(atual);
                        return false;
                    }
                    self.falhou(&atual.passo, "sem resposta");
                    // Sem um, os outros times também não devem vir.
                    if atual.passo.do_ranking() {
                        self.fila.clear();
                    }
                }
            }
            return self.fila.is_empty();
        }
        while let Some(passo) = self.fila.pop_front() {
            match self.comecar(player, &passo) {
                Inicio::Pulou => {}
                Inicio::Pediu(pedido) => {
                    self.atual = Some(Atual { passo, pedido, desde: agora });
                    return false;
                }
                Inicio::Falhou => {
                    self.falhou(&passo, "o jogo não aceitou o pedido");
                    if matches!(passo, Passo::Ninjas | Passo::PluginDoRanking | Passo::Ranking) {
                        self.fila.clear();
                    }
                }
            }
        }
        true
    }

    /// Sem saber o nível, pede mesmo assim: a falta de um dado não pode esconder os outros.
    fn abaixo(&self, nivel: u32) -> bool {
        self.nivel.is_some_and(|meu| meu < nivel)
    }

    fn falhou(&mut self, passo: &Passo, motivo: &str) {
        // A identificação de outro jogador não vai para o relatório.
        let qual = if let Passo::Time(_) = passo { "Time".into() } else { format!("{passo:?}") };
        tracing::warn!("Pedido da comp: {qual}: {motivo}");
        self.completo &= passo.do_ranking();
    }

    fn comecar(&mut self, player: &mut Player, passo: &Passo) -> Inicio {
        let numero = Argument::Number;
        match passo {
            Passo::Ninjas => {
                if !no_mundo(player) {
                    return Inicio::Falhou;
                }
                // Mesmo se o jogo diz que já tem: um aviso do servidor sobre um ninja só também marca a lista
                // como pronta. Todos (`NinjaListTypeDef.ALL`), do servidor.
                let todos = [numero(1.0), Argument::Bool(true)];
                pedir(player, "ninja.command::RequestNinjaListCommand", &todos)
            }
            Passo::Detalhes(ninjas) => {
                pedir(player, "ninja.command::RequestNinjaDetailCommand", &[Argument::Numbers(ninjas)])
            }
            Passo::Taticas => {
                let tem = |player: &mut Player| {
                    let taticas = player.read_list(MODELO_DAS_TATICAS, LISTA_DAS_TATICAS, &["level"]);
                    taticas.is_some_and(|taticas| !taticas.is_empty())
                };
                if self.abaixo(NIVEL_DAS_TATICAS) || tem(player) {
                    return Inicio::Pulou;
                }
                pedir(player, "tactic.command::TacticQueryCommand", &[numero(1.0)])
            }
            // O próprio jogo decide se os que ele tem ainda valem.
            Passo::Talentos => match player.read_list(MODELO_DOS_TALENTOS, "instance.getTalentAndListen(1,null,true)", &[]) {
                Some(_) => Inicio::Pediu(None),
                None => Inicio::Falhou,
            },
            Passo::Ajuda if self.abaixo(NIVEL_DA_AJUDA) => Inicio::Pulou,
            Passo::Ajuda => pedir(player, "ninjaAid.commands::QueryNinjaAidCommand", &[numero(1.0)]),
            Passo::PluginDoRanking => {
                if tem_o_plugin(player) {
                    return Inicio::Pulou;
                }
                // Com o tipo 0 o jogo baixa o plugin e não pede nada ao servidor.
                pedir(player, "rank.command::RequestRankDataCommand", &[numero(0.0), RANKING[1]])
            }
            Passo::Ranking => pedir(player, PLUGIN_DO_RANKING, &RANKING),
            Passo::Time([uin, personagem, servidor]) => {
                let jogador = [numero(*uin), numero(*personagem), numero(*servidor), numero(VER_O_TIME)];
                pedir(player, "user.command::GetOtherUserInfoCommand", &jogador)
            }
        }
    }

    /// Nada enquanto a resposta não chega; depois, se deu certo.
    fn respondeu(&self, player: &mut Player, atual: &Atual) -> Option<bool> {
        match (&atual.passo, &atual.pedido) {
            (Passo::Talentos, _) => tem_os_talentos(player).then_some(true),
            (Passo::PluginDoRanking, _) => tem_o_plugin(player).then_some(true),
            (_, Some(pedido)) => {
                let lido = player.read_held(pedido, "", &["isFinish()", "ecode"]).unwrap_or_default();
                let valor = |i: usize| lido.first().and_then(|dados: &Dados| dados[i].first()).copied();
                (valor(0)? > 0.0).then(|| valor(1).unwrap_or(0.0) == 0.0)
            }
            (_, None) => Some(false),
        }
    }

    fn guardar(&mut self, player: &mut Player, atual: &Atual) {
        let Some(pedido) = &atual.pedido else {
            return;
        };
        let mut ler = |lista: &str, dados: &[&str]| player.read_held(pedido, lista, dados).unwrap_or_default();
        match &atual.passo {
            Passo::Ninjas => self.ver_ninjas(player),
            Passo::Detalhes(_) => {
                let numeros = ler("ninjaInfos", &["sequence"]);
                let numeros = numeros.iter().filter_map(|dados| dados[0].first()).map(|numero| *numero as u32);
                self.detalhes.extend(numeros.zip(ler("ninjaInfos", &DADOS_DO_NINJA)));
            }
            Passo::Ajuda => {
                let lista = ler("rsp.ninjaList", &DADOS_DA_AJUDA);
                self.ajudas = (!lista.is_empty()).then(|| ajudas_liberadas(&lista));
            }
            Passo::Ranking => {
                let lista = ler("model.list", &["order", "key.uin", "key.roleId", "key.svrId"]);
                let meu = ler("model.rank", &["order"]);
                let meu = meu.first().and_then(|dados| dados[0].first()).copied().unwrap_or(0.0);
                self.fila.extend(quem_ver(&lista, meu).into_iter().map(Passo::Time));
            }
            Passo::Time(_) => {
                let ninjas = ler("data.ninjaInfos", &["id", "sequence"]);
                let casas = ler("data.formationInfo.arranges", &["sequence", "location"]);
                let formacao = ler("data.formationInfo", &["id"]);
                let formacao = formacao.first().and_then(|dados| dados[0].first()).map_or(0, |id| *id as u32);
                let mut time = do_time(&ninjas, &casas, formacao);
                let talentos = ler("data", &["roleTalentAwakenSkill", "roleTalentCommonSkill", "roleTalentSkill"]);
                time.talentos = talentos.into_iter().flatten().flatten().map(|id| id as u32).filter(|id| *id > 0).collect();
                if !time.ninjas.is_empty() {
                    self.times.push(time);
                }
            }
            Passo::Taticas | Passo::Talentos | Passo::PluginDoRanking => {}
        }
    }

    /// Descobre o nível do jogador e pede os atributos que faltam.
    fn ver_ninjas(&mut self, player: &mut Player) {
        let lista = player.read_list(MODELO_DOS_NINJAS, LISTA_DOS_NINJAS, &["id", "level", "sequence", "detail.attack.value"]);
        let mut faltam = Vec::new();
        for dados in lista.unwrap_or_default() {
            let numero = |i: usize| dados[i].first().copied().unwrap_or(0.0);
            if principal(numero(0) as u32).is_some() {
                self.nivel = Some(numero(1) as u32);
            }
            if numero(2) > 0.0 && numero(3) <= 0.0 {
                faltam.push(numero(2));
            }
        }
        for parte in faltam.chunks(NINJAS_POR_PEDIDO).rev() {
            self.fila.push_front(Passo::Detalhes(parte.to_vec()));
        }
    }
}

fn pedir(player: &mut Player, classe: &str, argumentos: &[Argument]) -> Inicio {
    let pedido = player.create_and_call(classe, argumentos, "call");
    pedido.map_or(Inicio::Falhou, |pedido| Inicio::Pediu(Some(pedido)))
}

/// Se o jogo já criou a lista de ninjas do jogador, mesmo vazia.
fn no_mundo(player: &mut Player) -> bool {
    player.read_list(MODELO_DOS_NINJAS, NINJAS_DO_JOGADOR, &[]).is_some_and(|lidos| !lidos.is_empty())
}

fn tem_os_talentos(player: &mut Player) -> bool {
    let pagina = player.read_list(MODELO_DOS_TALENTOS, "instance", &["currentTalentPage"]);
    let pagina = pagina.and_then(|lidos| lidos.first()?[0].first().copied()).unwrap_or(0.0).max(0.0);
    let lista = format!("instance.talentDict.{pagina}.talentPageData.specialGroupData.skillDatas");
    player.read_list(MODELO_DOS_TALENTOS, &lista, &[]).is_some_and(|talentos| !talentos.is_empty())
}

fn tem_o_plugin(player: &mut Player) -> bool {
    player.read_list(PLUGIN_DO_RANKING, "", &[]).is_some()
}

/// Os primeiros do ranking e os que estão logo acima do jogador, que fica em `meu`; 0 é fora do ranking.
fn quem_ver(lista: &[Dados], meu: f64) -> Vec<[f64; 3]> {
    let mut quem = Vec::new();
    for dados in lista {
        let [posicao, uin, personagem, servidor] = [0, 1, 2, 3].map(|i| dados[i].first().copied().unwrap_or(0.0));
        let perto = posicao < meu && posicao >= meu - ACIMA;
        if uin > 0.0 && posicao >= 1.0 && posicao != meu && (posicao <= MELHORES || perto) {
            quem.push([uin, personagem, servidor]);
        }
    }
    quem
}

/// Os ninjas que estão em uma casa; se as casas não vieram, todos. `ninjas` traz o ninja e o número dele na conta;
/// `casas`, esse número, que no principal é 0, e a casa.
fn do_time(ninjas: &[Dados], casas: &[Dados], formacao: u32) -> TimeDoRanking {
    let numero = |dados: &Dados, i: usize| dados.get(i)?.first().map(|valor| *valor as i64);
    let casa = |dados: &Dados| {
        let achada = casas.iter().find(|casa| numero(casa, 0).is_some() && numero(casa, 0) == numero(dados, 1))?;
        Some(numero(achada, 1).and_then(|casa| usize::try_from(casa).ok()).filter(|casa| *casa < 9))
    };
    let ha_casas = ninjas.iter().any(|dados| casa(dados).is_some());
    let mut time = TimeDoRanking { formacao, ..TimeDoRanking::default() };
    for dados in ninjas {
        let id = numero(dados, 0).unwrap_or_default() as u32;
        let casa = casa(dados);
        if id == 0 || ha_casas && casa.is_none() {
            continue;
        }
        let casa = casa.flatten();
        match principal(id) {
            Some(classe) => time.principal = Some((classe, casa)),
            None => time.ninjas.push((id, casa)),
        }
    }
    time
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::comp::{Talentos, Tatica};
    use crate::jogo::{DADOS_DA_TATICA, DADOS_DOS_TALENTOS};
    use ruffle_core::{PlayerBuilder, tag_utils::SwfMovieData};
    use std::sync::{Arc, Mutex};
    use swf::{DoAbc2, DoAbc2Flag, FileAttributes, Header, SymbolClassLink, Tag};

    /// Feito de `Pedidos.as` com o `asc.jar` do Ruffle, como o de `esquecidos.rs`.
    const CODIGO: &[u8] = include_bytes!("../tests/pedidos/pedidos.abc");

    fn jogo() -> Arc<Mutex<Player>> {
        jogo_com(CODIGO)
    }

    pub fn jogo_com(codigo: &[u8]) -> Arc<Mutex<Player>> {
        let codigo = DoAbc2 { flags: DoAbc2Flag::empty(), name: "".into(), data: codigo };
        let partes = [
            Tag::FileAttributes(FileAttributes::IS_ACTION_SCRIPT_3),
            Tag::DoAbc2(codigo),
            Tag::SymbolClass(vec![SymbolClassLink { id: 0, class_name: "Principal".into() }]),
            Tag::ShowFrame,
        ];
        let mut swf = Vec::new();
        swf::write_swf(&Header::default_with_swf_version(20), &partes, &mut swf).unwrap();
        let filme = SwfMovieData::from_data(&swf, "file:///pedidos.swf".into(), None, None).unwrap();
        let player = PlayerBuilder::new().with_movie(filme).with_autoplay(true).build();
        for _ in 0..3 {
            player.lock().unwrap().run_frame();
        }
        player
    }

    fn chamar(player: &mut Player, o_que: &str) -> String {
        player.read_texts("Principal", o_que).unwrap().remove(0)
    }

    /// Anda até acabar, com um quadro do jogo e `intervalo` entre um passo e outro. Devolve quanto tempo levou.
    fn tudo(pedidos: &mut Pedidos, player: &mut Player, intervalo: Duration) -> Duration {
        let comeco = Instant::now();
        for vez in 0..500 {
            if pedidos.andar(player, comeco + intervalo * vez) {
                return intervalo * vez;
            }
            player.run_frame();
        }
        panic!("não acabou");
    }

    const RAPIDO: Duration = Duration::from_millis(200);

    #[test]
    fn pede_tudo_sem_abrir_nenhuma_tela() {
        let player = jogo();
        let mut player = player.lock().unwrap();
        let mut pedidos = Pedidos::novo(true, true);
        tudo(&mut pedidos, &mut player, RAPIDO);
        let registro = chamar(&mut player, "registro(0)");
        let (conta, times) = registro.split_once(" ranking:30:RANK.CURRENT_SERVER ").expect(&registro);
        assert_eq!(conta, "ninjas:1:true detalhes:20 detalhes:5 taticas:1 talentos ajuda:1");
        // Os dez primeiros e os três logo acima do vigésimo.
        let esperados = (1..=10).chain(17..=19).map(|i| format!("{i}/1/7/2")).collect::<Vec<_>>();
        assert_eq!(times, esperados.join(" "));
        assert!(pedidos.completo);
        assert_eq!(pedidos.detalhes.len(), 25);
        assert_eq!(pedidos.detalhes[&27][2], [1027.0]);
        assert_eq!(pedidos.ajudas, Some(vec![(11, 4)]));
        // O terceiro recusou; o principal e quem está fora do time não contam.
        let times = pedidos.times().unwrap();
        assert_eq!(times.len(), 12);
        assert_eq!(times[0].ninjas, [(20, Some(0)), (30, Some(4)), (101, Some(2))]);
        assert_eq!((times[0].principal, times[0].formacao), (Some((10_000_201, Some(8))), 9));
        assert_eq!(times[0].talentos, [111, 101, 116, 621]);
        // Sem as casas, valem todos.
        let ninjas = [vec![vec![20.0], vec![1.0]], vec![vec![30.0], vec![2.0]]];
        assert_eq!(do_time(&ninjas, &[], 0).ninjas, [(20, None), (30, None)]);

        let taticas = player.read_list(MODELO_DAS_TATICAS, LISTA_DAS_TATICAS, &DADOS_DA_TATICA).unwrap();
        assert!(Tatica::do_jogo("Lobo".into(), &taticas[0]).is_some());
        let talentos = player.read_list(MODELO_DOS_TALENTOS, "instance.talentDict.0", &DADOS_DOS_TALENTOS).unwrap();
        assert_eq!(Talentos::do_jogo(&talentos[0], 60).unwrap().linhas.len(), 5);
    }

    #[test]
    fn nao_pede_o_que_o_jogo_ja_tem_nem_o_que_o_nivel_nao_libera() {
        let player = jogo();
        let mut player = player.lock().unwrap();
        // Já há dois ninjas e a lista se diz pronta, mas faltam os outros.
        chamar(&mut player, "abrir(39)");
        let mut pedidos = Pedidos::novo(true, false);
        tudo(&mut pedidos, &mut player, RAPIDO);
        assert_eq!(chamar(&mut player, "registro(0)"), "ninjas:1:true detalhes:20 detalhes:5 talentos");
        assert!(pedidos.completo && pedidos.ajudas.is_none() && pedidos.detalhes.len() == 25);
        tudo(&mut Pedidos::novo(true, false), &mut player, RAPIDO);
        assert!(chamar(&mut player, "registro(0)").ends_with("detalhes:5 talentos ninjas:1:true detalhes:20 detalhes:5"));
    }

    #[test]
    fn desiste_de_quem_nao_responde() {
        // O servidor para de responder no segundo time.
        let player = jogo();
        let mut player = player.lock().unwrap();
        chamar(&mut player, "calar(8)");
        let mut pedidos = Pedidos::novo(true, true);
        let levou = tudo(&mut pedidos, &mut player, RAPIDO);
        assert!(levou > PRAZO && levou < PRAZO * 2, "{levou:?}");
        assert!(pedidos.completo && pedidos.ajudas.is_some());
        assert_eq!(pedidos.times(), None);

        // Sem nenhuma resposta, não fica preso.
        let player = jogo();
        let mut player = player.lock().unwrap();
        chamar(&mut player, "calar(0)");
        let mut pedidos = Pedidos::novo(true, false);
        assert!(tudo(&mut pedidos, &mut player, RAPIDO) < PRAZO * 4 + PRAZO_DO_PLUGIN);
        assert!(!pedidos.completo);
    }
}
