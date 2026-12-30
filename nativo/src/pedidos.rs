//! Pede ao servidor, com os comandos do próprio jogo, o que a melhor comp precisa e o jogo só carregaria ao
//! abrir as telas dele. São só consultas, uma de cada vez.

use crate::aplicar::{PAGINA_DO_APICE, VER};
use crate::comp::alocar::extras::{DADOS_DA_PECA, Invocacao, Peca};
use crate::comp::alocar::{Assistente, Recursos};
use crate::comp::{NIVEL_DA_AJUDA, NIVEL_DAS_TATICAS, Ninja, TimeDoRanking, principal};
use crate::jogo::{
    BOLSA, DADOS_DA_AJUDA, DADOS_DO_NINJA, DADOS_DOS_NOS, LISTA_DAS_TATICAS, LISTA_DOS_NINJAS, MODELO_DAS_TATICAS, MODELO_DOS_NINJAS,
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
const NO_SERVIDOR: Argument = Argument::Text("RANK.CURRENT_SERVER");
/// `RankTypeDef.RANK_BATTLE`, a Batalha de Ranking, entre os jogadores do mesmo servidor.
const RANKING: [Argument; 2] = [Argument::Number(30.0), NO_SERVIDOR];
/// `RankTypeDef.COMBAT_0`, o "Overall Rankings": todos do servidor, pelo poder.
const GERAL: [Argument; 2] = [Argument::Number(10.0), NO_SERVIDOR];
/// Com os do nível do jogador dá 50. Se a lista vier mais curta, valem os que vierem.
const MELHORES: f64 = 45.0;
/// Quantos do nível do jogador, além dos melhores, e até quantos níveis de diferença.
const DO_NIVEL: usize = 5;
const NIVEIS_DE_DIFERENCA: f64 = 5.0;
/// Quantos logo acima do jogador, no geral, servem de objetivo para ele.
const ACIMA: f64 = 10.0;
/// `ProtoGetOtherPlayerInfoType.DETAIL`: a mesma consulta de quando se abre o time de outro jogador.
const VER_O_TIME: f64 = 2.0;
/// `NinjaSourceType.ARENA_THEME`: os ninjas que o Teste do Ápice empresta.
const DO_APICE: f64 = 24.0;
/// O time e o depósito, sem a formação.
const APICE: [Argument; 3] = [Argument::Number(DO_APICE), Argument::Number(3.0), Argument::Number(-1.0)];
/// O servidor manda o preço em fichas no tempo de teste do ninja: um dia, em milésimos, por ficha.
const UMA_FICHA: f64 = 86_400_000.0;

/// O jogo guarda a hora em que o teste acaba, no relógio dele, e mostra só os dias inteiros que faltam. Arredondar
/// cobraria uma ficha a mais por ninja.
fn fichas_do_tempo(acaba: f64, agora: f64) -> u32 {
    ((acaba - agora) / UMA_FICHA).max(0.0) as u32
}

/// Onde o jogo guarda o treino de cada invocação que já consultou.
const TREINOS: &str = "singleton.getModel('throughTheBeastModel').beastDevInfoDic";

/// Com menos times que isso, o uso não diz nada.
const TIMES_NO_MINIMO: usize = 3;

/// Os dados de um ninja, na ordem de `DADOS_DO_NINJA`.
pub type Dados = Vec<Vec<f64>>;

#[derive(Clone, Debug, PartialEq)]
enum Passo {
    /// Os ninjas emprestados no Teste do Ápice e o preço de cada um.
    Apice,
    Ninjas,
    /// Os atributos dos que vieram sem eles, pelo número de cada um na conta.
    Detalhes(Vec<f64>),
    Taticas,
    Talentos,
    /// Os do Teste do Ápice, que tem uma página só dele.
    TalentosDoApice,
    Ajuda,
    /// Os pacotes, os fragmentos e os materiais, para as abas Evoluir e Stack.
    Bolsa,
    /// O que os ninjas usam, e as joias e runas da bolsa, para a aba Stack.
    Pecas,
    Joias,
    /// Em que casa está cada um da formação normal.
    Casas,
    /// As invocações do jogador, e o treino de uma delas.
    Invocacoes,
    Treino(f64),
    PluginDoRanking,
    /// Quem está logo acima do jogador em poder.
    Geral,
    Ranking,
    /// O time de um jogador do ranking: a posição dele e a identificação.
    Time([f64; 4]),
}

impl Passo {
    fn do_ranking(&self) -> bool {
        matches!(self, Self::PluginDoRanking | Self::Geral | Self::Ranking | Self::Time(_))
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
    /// Os mesmos, com os nós de atributos.
    pub nos: Option<Vec<Assistente>>,
    pub pecas: Option<Vec<Peca>>,
    pub joias: Option<Vec<(u32, u32, u32)>>,
    pub invocacoes: Vec<Invocacao>,
    /// Os números das que o jogador tem, e se é para pedir também o treino de cada uma.
    pub minhas: Option<Vec<u32>>,
    treinos: bool,
    pub casas: Option<Vec<(u32, usize)>>,
    /// Os logo acima do jogador no geral: a posição lá e a identificação.
    acima: Vec<[f64; 4]>,
    times: Vec<TimeDoRanking>,
    pub apice: Option<Vec<(Ninja, u32)>>,
}

impl Pedidos {
    pub fn novo(da_conta: bool, da_bolsa: bool, do_ranking: bool, do_apice: bool) -> Self {
        let mut fila = VecDeque::new();
        if da_conta {
            fila.extend([Passo::Ninjas, Passo::Taticas, Passo::Talentos, Passo::Ajuda]);
        }
        if da_bolsa {
            fila.push_back(Passo::Bolsa);
        }
        if do_ranking {
            fila.extend([Passo::PluginDoRanking, Passo::Geral, Passo::Ranking]);
        }
        if do_apice {
            fila.push_front(Passo::Apice);
            fila.push_back(Passo::TalentosDoApice);
        }
        Self {
            fila,
            atual: None,
            nivel: None,
            detalhes: HashMap::new(),
            ajudas: None,
            nos: None,
            pecas: None,
            joias: None,
            invocacoes: Vec::new(),
            minhas: None,
            treinos: false,
            casas: None,
            acima: Vec::new(),
            times: Vec::new(),
            apice: None,
        }
    }

    /// Pede também o que só a aba Stack usa.
    pub fn com_stack(mut self) -> Self {
        self.fila.extend([Passo::Pecas, Passo::Joias, Passo::Casas, Passo::Invocacoes]);
        self.treinos = true;
        self
    }

    /// Pede também quais invocações ele tem, para a aba Evoluir.
    pub fn com_invocacoes(mut self) -> Self {
        self.fila.push_back(Passo::Invocacoes);
        self
    }

    pub fn andamento(&self) -> String {
        // São dezenas de times, um por vez: quem espera precisa ver que anda.
        if let Some(Atual { passo: Passo::Time(_), .. }) = self.atual {
            let faltam = self.fila.iter().filter(|passo| matches!(passo, Passo::Time(_))).count();
            return format!("Vendo os times do ranking… faltam {}.", faltam + 1);
        }
        let texto = match self.atual.as_ref().map(|atual| &atual.passo).or(self.fila.front()) {
            Some(passo) if passo.do_ranking() => "Vendo os times do ranking…",
            Some(Passo::Bolsa | Passo::Joias) => "Vendo a sua bolsa…",
            Some(Passo::Pecas | Passo::Casas) => "Vendo seus equipamentos…",
            Some(Passo::Invocacoes | Passo::Treino(_)) => "Vendo suas invocações…",
            Some(Passo::Apice) => "Vendo os ninjas do Teste do Ápice…",
            Some(Passo::Taticas | Passo::Talentos | Passo::TalentosDoApice | Passo::Ajuda) => "Pedindo táticas, talentos e ajuda ninja…",
            _ => "Pedindo seus ninjas ao jogo…",
        };
        texto.to_owned()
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
                    let baixa = matches!(atual.passo, Passo::PluginDoRanking | Passo::Ajuda | Passo::Invocacoes);
                    let prazo = if baixa { PRAZO_DO_PLUGIN } else { PRAZO };
                    if agora.duration_since(atual.desde) < prazo {
                        self.atual = Some(atual);
                        return false;
                    }
                    self.falhou(&atual.passo, "sem resposta");
                    // Sem um, os outros times também não devem vir. O geral é outra lista: sem ele a do PvP ainda pode vir.
                    if atual.passo.do_ranking() && atual.passo != Passo::Geral {
                        self.fila.clear();
                    } else if let Passo::Treino(_) = atual.passo {
                        self.fila.retain(|passo| !matches!(passo, Passo::Treino(_)));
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
            Passo::Talentos | Passo::TalentosDoApice => {
                let origem = if *passo == Passo::Talentos { 1.0 } else { DO_APICE };
                match player.read_list(MODELO_DOS_TALENTOS, &format!("instance.getTalentAndListen({origem},null,true)"), &[]) {
                    Some(_) => Inicio::Pediu(None),
                    None => Inicio::Falhou,
                }
            }
            Passo::Ajuda if self.abaixo(NIVEL_DA_AJUDA) => Inicio::Pulou,
            Passo::Ajuda => pedir(player, "ninjaAid.commands::QueryNinjaAidCommand", &[numero(1.0)]),
            // Sem a bolsa, ler os itens faz o próprio jogo pedir ao servidor.
            Passo::Bolsa if tem_a_bolsa(player) => Inicio::Pulou,
            Passo::Bolsa => match player.read_list(MODELO_DOS_NINJAS, &format!("{BOLSA}.items"), &[]) {
                Some(_) => Inicio::Pediu(None),
                None => Inicio::Falhou,
            },
            Passo::Pecas => pedir(player, "ninja.command::RequestNinjaPackageCommand", &[numero(1.0)]),
            // O 4 são as joias e runas; do servidor.
            Passo::Joias => pedir(player, "bag.command::GetBagTabDataCommand", &[numero(4.0), Argument::Bool(true)]),
            Passo::Casas => pedir(player, VER, &[numero(0.0)]),
            Passo::Invocacoes => pedir(player, "throughTheBeast.command::ProtoGetAllSummonMonsterCmd", &[]),
            Passo::Treino(qual) => {
                pedir(player, "throughTheBeast.command::BeastDevQueryCommand", &[numero(*qual), Argument::Bool(false)])
            }
            Passo::PluginDoRanking => {
                if tem_o_plugin(player) {
                    return Inicio::Pulou;
                }
                // Com o tipo 0 o jogo baixa o plugin e não pede nada ao servidor.
                pedir(player, "rank.command::RequestRankDataCommand", &[numero(0.0), NO_SERVIDOR])
            }
            Passo::Apice => pedir(player, "ninja.command::RequestFormationTroopCommand", &APICE),
            Passo::Geral => pedir(player, PLUGIN_DO_RANKING, &GERAL),
            Passo::Ranking => pedir(player, PLUGIN_DO_RANKING, &RANKING),
            Passo::Time([_, uin, personagem, servidor]) => {
                let jogador = [numero(*uin), numero(*personagem), numero(*servidor), numero(VER_O_TIME)];
                pedir(player, "user.command::GetOtherUserInfoCommand", &jogador)
            }
        }
    }

    /// Nada enquanto a resposta não chega; depois, se deu certo.
    fn respondeu(&self, player: &mut Player, atual: &Atual) -> Option<bool> {
        match (&atual.passo, &atual.pedido) {
            (Passo::Talentos, _) => {
                let pagina = pagina_dos_talentos(player);
                tem_os_talentos(player, pagina).then_some(true)
            }
            (Passo::TalentosDoApice, _) => tem_os_talentos(player, PAGINA_DO_APICE).then_some(true),
            (Passo::Bolsa, _) => tem_a_bolsa(player).then_some(true),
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
        // O mesmo que o `getTimer` do jogo.
        let agora = player.mutate_with_update_context(|contexto| contexto.start_time.elapsed().as_millis() as f64);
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
                self.nos = self.ajudas.as_ref().map(|_| Recursos::da_ajuda(&ler("rsp.ninjaList", &DADOS_DOS_NOS)));
            }
            Passo::Pecas => {
                let donos = ler("ninjas", &["id", "equipments.id"]);
                self.pecas = pecas_de(&donos, &ler("ninjas.equipments", &DADOS_DA_PECA));
            }
            Passo::Casas => {
                let casas = ler("formation.arranges", &["ninjaId", "location"]);
                let casas = casas.iter().filter_map(|dados| Some((*dados[0].first()? as u32, *dados[1].first()? as usize))).collect::<Vec<_>>();
                self.casas = Some(casas).filter(|casas| !casas.is_empty());
            }
            Passo::Joias => {
                let numero = |dados: &Dados, i: usize| dados[i].first().map_or(0, |valor| *valor as u32);
                let lista = ler("data", &["id", "exp", "num"]);
                self.joias = Some(lista.iter().map(|dados| (numero(dados, 0), numero(dados, 1), numero(dados, 2))).collect());
            }
            Passo::Invocacoes => {
                let lista = ler("result.summonMonsterList.summonMonsterInfo", &["summonMonsterId", "haveSummonMonster"]);
                let tem = lista.iter().filter(|dados| dados[1].first().is_some_and(|tem| *tem > 0.0));
                let minhas: Vec<u32> = tem.filter_map(|dados| dados[0].first()).map(|id| *id as u32).collect();
                if self.treinos {
                    self.fila.extend(minhas.iter().map(|id| Passo::Treino(f64::from(*id))));
                }
                // Uma lista vazia de tudo é o jogo que mudou, e não quem não tem nenhuma.
                self.minhas = (!lista.is_empty()).then_some(minhas);
            }
            Passo::Treino(qual) => {
                let campos = ["level", "blockList.block.blockId", "blockList.block.unlockFlag", "blockList.block.canUnlock"];
                let lido = player.read_list(MODELO_DOS_NINJAS, &format!("{TREINOS}.{}", *qual as u32), &campos).unwrap_or_default();
                if let Some(dados) = lido.first().filter(|dados| dados[1].len() == dados[2].len() && dados[1].len() == dados[3].len()) {
                    let casas = |quais: &dyn Fn(usize) -> bool| dados[1].iter().enumerate().filter(|(i, _)| quais(*i)).map(|(_, id)| *id as u32).collect();
                    self.invocacoes.push(Invocacao {
                        id: *qual as u32,
                        livro: dados[0].first().map_or(0, |livro| *livro as u32),
                        feitas: casas(&|i| dados[2][i] > 0.0),
                        prontas: casas(&|i| dados[2][i] <= 0.0 && dados[3][i] > 0.0),
                    });
                }
            }
            Passo::Geral | Passo::Ranking => {
                let lista = ler("model.list", &["order", "key.uin", "key.roleId", "key.svrId", "level"]);
                let meu = ler("model.rank", &["order"]);
                let meu = meu.first().and_then(|dados| dados[0].first()).copied().unwrap_or(0.0);
                if atual.passo == Passo::Geral {
                    self.acima = logo_acima(&lista, meu);
                    return;
                }
                // Sem a resposta dos ninjas, o nível ainda não foi lido.
                let nivel = self.nivel.or_else(|| nivel_do_jogador(player)).map_or(0.0, f64::from);
                self.fila.extend(quem_ver(&lista, meu, nivel, &self.acima).into_iter().map(Passo::Time));
            }
            Passo::Time(quem) => {
                let ninjas = ler("data.ninjaInfos", &["id", "sequence"]);
                let fichas = ler("data.ninjaInfos", &DADOS_DO_NINJA);
                let casas = ler("data.formationInfo.arranges", &["sequence", "location"]);
                let formacao = ler("data.formationInfo", &["id"]);
                let formacao = formacao.first().and_then(|dados| dados[0].first()).map_or(0, |id| *id as u32);
                let mut time = do_time(&ninjas, &casas, formacao);
                time.posicao = quem[0] as u32;
                time.fichas = fichas.iter().filter_map(|dados| Ninja::do_jogo(dados)).filter(|ninja| ninja.id > 0).collect();
                let talentos = ler("data", &["roleTalentAwakenSkill", "roleTalentCommonSkill", "roleTalentSkill"]);
                time.talentos = talentos.into_iter().flatten().flatten().map(|id| id as u32).filter(|id| *id > 0).collect();
                time.no_geral = self.acima.iter().find(|outro| outro[1..] == quem[1..]).map_or(0, |outro| outro[0] as u32);
                if time.no_geral > 0 {
                    let donos = ler("data.ninjaInfos", &["id", "equipments.id"]);
                    time.pecas = pecas_de(&donos, &ler("data.ninjaInfos.equipments", &DADOS_DA_PECA)).unwrap_or_default();
                    let no_time = |id: u32| principal(id).is_some() || time.ninjas.iter().any(|(outro, _)| *outro == id);
                    time.pecas.retain(|peca| no_time(peca.ninja));
                }
                if !time.ninjas.is_empty() {
                    self.times.push(time);
                }
            }
            Passo::Apice => {
                let mut todos: Vec<(Ninja, u32)> = Vec::new();
                for lista in ["packageNinjas", "storageNinjas"] {
                    let precos = ler(lista, &["tryOutLeftCd"]);
                    for (dados, preco) in ler(lista, &DADOS_DO_NINJA).iter().zip(&precos) {
                        let fichas = fichas_do_tempo(preco[0].first().copied().unwrap_or(0.0), agora);
                        if let Some(ninja) = Ninja::do_jogo(dados)
                            && todos.iter().all(|(outro, _)| outro.id != ninja.id)
                        {
                            todos.push((ninja, fichas));
                        }
                    }
                }
                self.apice = (!todos.is_empty()).then_some(todos);
            }
            Passo::Taticas | Passo::Talentos | Passo::TalentosDoApice | Passo::Bolsa | Passo::PluginDoRanking => {}
        }
    }

    /// Descobre o nível do jogador e pede os atributos que faltam.
    fn ver_ninjas(&mut self, player: &mut Player) {
        self.nivel = nivel_do_jogador(player);
        let lista = player.read_list(MODELO_DOS_NINJAS, LISTA_DOS_NINJAS, &["id", "sequence", "detail.attack.value"]);
        let mut faltam = Vec::new();
        for dados in lista.unwrap_or_default() {
            let numero = |i: usize| dados[i].first().copied().unwrap_or(0.0);
            if numero(1) > 0.0 && numero(2) <= 0.0 {
                faltam.push(numero(1));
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

/// Lê o campo guardado: a leitura comum pediria de novo ao servidor a cada vez.
fn tem_a_bolsa(player: &mut Player) -> bool {
    player.read_list(MODELO_DOS_NINJAS, &format!("{BOLSA}.#_items"), &[]).is_some_and(|itens| !itens.is_empty())
}

/// Se o jogo já criou a lista de ninjas do jogador, mesmo vazia.
fn no_mundo(player: &mut Player) -> bool {
    player.read_list(MODELO_DOS_NINJAS, NINJAS_DO_JOGADOR, &[]).is_some_and(|lidos| !lidos.is_empty())
}

/// Cada página guarda uma escolha de talentos; esta é a que vale fora dos outros modos.
pub fn pagina_dos_talentos(player: &mut Player) -> f64 {
    let pagina = player.read_list(MODELO_DOS_TALENTOS, "instance", &["currentTalentPage"]);
    pagina.and_then(|lidos| lidos.first()?[0].first().copied()).unwrap_or(0.0).max(0.0)
}

pub fn tem_os_talentos(player: &mut Player, pagina: f64) -> bool {
    let lista = format!("instance.talentDict.{pagina}.talentPageData.specialGroupData.skillDatas");
    player.read_list(MODELO_DOS_TALENTOS, &lista, &[]).is_some_and(|talentos| !talentos.is_empty())
}

fn tem_o_plugin(player: &mut Player) -> bool {
    player.read_list(PLUGIN_DO_RANKING, "", &[]).is_some()
}

/// O nível do personagem principal, que é o da conta.
fn nivel_do_jogador(player: &mut Player) -> Option<u32> {
    let lista = player.read_list(MODELO_DOS_NINJAS, LISTA_DOS_NINJAS, &["id", "level"])?;
    let dados = lista.iter().find(|dados| dados[0].first().is_some_and(|id| principal(*id as u32).is_some()))?;
    dados[1].first().map(|nivel| *nivel as u32)
}

/// `dados` é a posição, a identificação e o nível, como o ranking manda.
fn numero_de(dados: &Dados, i: usize) -> f64 {
    dados.get(i).and_then(|valores| valores.first()).copied().unwrap_or(0.0)
}

/// A posição e a identificação, sem o próprio jogador, que está em `meu`.
fn os_outros(lista: &[Dados], meu: f64) -> impl Iterator<Item = &Dados> {
    lista.iter().filter(move |dados| numero_de(dados, 0) >= 1.0 && numero_de(dados, 0) != meu && numero_de(dados, 1) > 0.0)
}

fn da_lista(dados: &Dados) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| numero_de(dados, i))
}

fn logo_acima(lista: &[Dados], meu: f64) -> Vec<[f64; 4]> {
    let ultimo = lista.iter().map(|dados| numero_de(dados, 0)).fold(0.0, f64::max);
    os_outros(lista, meu).filter(|dados| perto(numero_de(dados, 0), meu, ultimo)).map(da_lista).collect()
}

/// Se a posição é uma das `ACIMA` antes da do jogador, que fica em `meu`; 0 é fora do ranking, e aí valem as últimas da
/// lista. Quem já está no topo se compara com o topo.
fn perto(posicao: f64, meu: f64, ultimo: f64) -> bool {
    let meu = if meu < 1.0 { ultimo + 1.0 } else { meu.min(ultimo + 1.0) };
    let primeira = (meu - ACIMA).max(1.0);
    posicao != meu && (primeira..=primeira + ACIMA).contains(&posicao)
}

/// As peças de cada um; `donos` traz o ninja e o número das peças dele. Nada se as listas não casam.
fn pecas_de(donos: &[Dados], pecas: &[Dados]) -> Option<Vec<Peca>> {
    let donos: Vec<u32> = donos.iter().flat_map(|dados| {
        let id = dados[0].first().map_or(0, |id| *id as u32);
        std::iter::repeat_n(id, dados[1].len())
    }).collect();
    if donos.len() != pecas.len() {
        tracing::warn!("Pedido da comp: {} peças para {} donos", pecas.len(), donos.len());
        return None;
    }
    let pecas = donos.into_iter().zip(pecas).map(|(dono, dados)| Peca::do_jogo(dono, dados));
    Some(pecas.filter(|peca| (1..=5).contains(&peca.lugar)).collect())
}

/// Os primeiros do ranking, alguns do `nivel` do jogador e os `acima` dele no geral. Destes, quem não está entre os
/// outros vai com a posição 0: a do geral é de outra lista.
fn quem_ver(lista: &[Dados], meu: f64, nivel: f64, acima: &[[f64; 4]]) -> Vec<[f64; 4]> {
    let (mut quem, mut resto): (Vec<_>, Vec<_>) = os_outros(lista, meu).partition(|dados| numero_de(dados, 0) <= MELHORES);
    let da_posicao = |dados: &Dados| (numero_de(dados, 0) - meu).abs();
    if nivel > 0.0 && lista.iter().any(|dados| numero_de(dados, 4) > 0.0) {
        let diferenca = |dados: &Dados| (numero_de(dados, 4) - nivel).abs();
        resto.retain(|dados| diferenca(dados) <= NIVEIS_DE_DIFERENCA);
        resto.sort_by(|a, b| diferenca(a).total_cmp(&diferenca(b)).then(da_posicao(a).total_cmp(&da_posicao(b))));
    } else {
        resto.clear();
    }
    quem.extend(resto.into_iter().take(DO_NIVEL));
    let mut quem: Vec<[f64; 4]> = quem.into_iter().map(da_lista).collect();
    for [_, uin, personagem, servidor] in acima {
        if !quem.iter().any(|outro| outro[1..] == [*uin, *personagem, *servidor]) {
            quem.push([0.0, *uin, *personagem, *servidor]);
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
    use crate::jogo::{DADOS_DA_TATICA, DADOS_DOS_TALENTOS, ler_a_bolsa};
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

    /// A tela do jogo mostra os dias inteiros que faltam: 5 dias e meio são 5 fichas, e não 6.
    #[test]
    fn o_preco_e_o_que_a_tela_mostra() {
        let aberto_ha = 90_000.0;
        assert_eq!(fichas_do_tempo(5.5 * UMA_FICHA + aberto_ha, aberto_ha), 5);
        assert_eq!(fichas_do_tempo(5.999 * UMA_FICHA + aberto_ha, aberto_ha), 5);
        assert_eq!(fichas_do_tempo(0.0, aberto_ha), 0);
    }

    #[test]
    fn pede_tudo_sem_abrir_nenhuma_tela() {
        let player = jogo();
        let mut player = player.lock().unwrap();
        let mut pedidos = Pedidos::novo(true, false, true, false);
        tudo(&mut pedidos, &mut player, RAPIDO);
        let registro = chamar(&mut player, "registro(0)");
        let (conta, times) = registro.split_once(" ranking:10:RANK.CURRENT_SERVER ranking:30:RANK.CURRENT_SERVER ").expect(&registro);
        assert_eq!(conta, "ninjas:1:true detalhes:20 detalhes:5 taticas:1 talentos ajuda:1");
        // Todos os trinta da lista, sem o próprio jogador, que é o vigésimo.
        let esperados = (1..=30).filter(|i| *i != 20).map(|i| format!("{i}/1/7/2")).collect::<Vec<_>>();
        assert_eq!(times, esperados.join(" "));
        assert_eq!(pedidos.detalhes.len(), 25);
        assert_eq!(pedidos.detalhes[&27][2], [1027.0]);
        assert_eq!(pedidos.ajudas, Some(vec![(11, 4)]));
        // O terceiro recusou; o principal e quem está fora do time não contam.
        let times = pedidos.times().unwrap();
        assert_eq!(times.len(), 28);
        assert_eq!((times[0].posicao, times[2].posicao, times[27].posicao), (1, 4, 30));
        // O jogador é o vigésimo também no geral: os de perto são os dez antes dele.
        assert_eq!(times.iter().map(|time| time.no_geral).filter(|posicao| *posicao > 0).collect::<Vec<_>>(), (10..20).collect::<Vec<_>>());
        assert_eq!(times[0].fichas.iter().map(|ninja| ninja.id).collect::<Vec<_>>(), [10_000_201, 20, 30, 101, 99]);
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
    fn enfrenta_gente_do_nivel_do_jogador() {
        let lista = |niveis: fn(i32) -> f64| -> Vec<Dados> {
            (1..=80).map(|i| vec![vec![f64::from(i)], vec![f64::from(100 + i)], vec![1.0], vec![7.0], vec![niveis(i)]]).collect()
        };
        let extras = |lista: &[Dados], meu, nivel| -> Vec<f64> {
            let quem = quem_ver(lista, meu, nivel, &[]);
            let topo: Vec<f64> = quem.iter().map(|dados| dados[0]).filter(|posicao| *posicao <= MELHORES).collect();
            assert_eq!(topo, (1..=45).map(f64::from).filter(|posicao| *posicao != meu).collect::<Vec<_>>());
            assert!(quem.iter().all(|dados| dados[1] == dados[0] + 100.0));
            quem[topo.len()..].iter().map(|dados| dados[0]).collect()
        };
        // Os do nível dele estão espalhados.
        let mistura = lista(|i| match i { 50 | 65 => 69.0, 75 => 71.0, 78 => 64.0, 55 => 75.0, _ => 45.0 });
        assert_eq!(extras(&mistura, 70.0, 69.0), [65.0, 50.0, 75.0, 78.0]);
        // Fora do ranking também vale, e nunca passam de cinco.
        assert_eq!(extras(&lista(|_| 69.0), 0.0, 69.0), [46.0, 47.0, 48.0, 49.0, 50.0]);
        assert!(extras(&lista(|_| 0.0), 70.0, 69.0).is_empty());

        // Os dez logo acima no geral; fora dele, os dez últimos; no topo, os outros do topo.
        let geral = lista(|_| 0.0);
        let posicoes = |meu| logo_acima(&geral, meu).iter().map(|dados| dados[0]).collect::<Vec<_>>();
        assert_eq!(posicoes(70.0), (60..70).map(f64::from).collect::<Vec<_>>());
        assert_eq!(posicoes(0.0), (71..=80).map(f64::from).collect::<Vec<_>>());
        // Quem já veio pela Batalha de Ranking não é pedido duas vezes; os outros vão sem a posição do geral.
        let quem = quem_ver(&geral, 0.0, 0.0, &[[60.0, 103.0, 1.0, 7.0], [61.0, 999.0, 1.0, 7.0]]);
        assert_eq!((quem.len(), quem[2], quem[45]), (46, [3.0, 103.0, 1.0, 7.0], [0.0, 999.0, 1.0, 7.0]));
        assert_eq!((1..=80).filter(|i| perto(f64::from(*i), 3.0, 80.0)).collect::<Vec<_>>(), [1, 2, 4, 5, 6, 7, 8, 9, 10, 11]);
    }

    #[test]
    fn nao_pede_o_que_o_jogo_ja_tem_nem_o_que_o_nivel_nao_libera() {
        let player = jogo();
        let mut player = player.lock().unwrap();
        // Já há dois ninjas e a lista se diz pronta, mas faltam os outros.
        chamar(&mut player, "abrir(39)");
        let mut pedidos = Pedidos::novo(true, false, false, false);
        tudo(&mut pedidos, &mut player, RAPIDO);
        assert_eq!(chamar(&mut player, "registro(0)"), "ninjas:1:true detalhes:20 detalhes:5 talentos");
        assert!(pedidos.ajudas.is_none() && pedidos.detalhes.len() == 25);
        tudo(&mut Pedidos::novo(true, false, false, false), &mut player, RAPIDO);
        assert!(chamar(&mut player, "registro(0)").ends_with("detalhes:5 talentos ninjas:1:true detalhes:20 detalhes:5"));
    }

    #[test]
    fn no_apice_pede_tambem_os_talentos_de_la() {
        let player = jogo();
        let mut player = player.lock().unwrap();
        assert!(!tem_os_talentos(&mut player, PAGINA_DO_APICE));
        tudo(&mut Pedidos::novo(false, false, false, true), &mut player, RAPIDO);
        assert!(tem_os_talentos(&mut player, PAGINA_DO_APICE) && !tem_os_talentos(&mut player, 0.0));
    }

    #[test]
    fn pede_a_bolsa_uma_vez_so() {
        let player = jogo();
        let mut player = player.lock().unwrap();
        assert_eq!(ler_a_bolsa(&mut player), None);
        let mut pedidos = Pedidos::novo(false, true, false, false);
        tudo(&mut pedidos, &mut player, RAPIDO);
        let bolsa = ler_a_bolsa(&mut player).unwrap();
        assert_eq!(bolsa.itens, [(10_110_387, 3, "Pacote da Sorte".into()), (7, 1, "Bolinho".into())]);
        assert_eq!(bolsa.cartas, [(20_400_283, 25)]);
        // O jogo mantém a bolsa em dia sozinho: da segunda vez não há o que pedir.
        tudo(&mut Pedidos::novo(false, true, false, false), &mut player, RAPIDO);
        assert_eq!(chamar(&mut player, "registro(0)"), "bolsa");
    }

    #[test]
    fn desiste_de_quem_nao_responde() {
        // O servidor para de responder no segundo time.
        let player = jogo();
        let mut player = player.lock().unwrap();
        chamar(&mut player, "calar(9)");
        let mut pedidos = Pedidos::novo(true, false, true, false);
        let levou = tudo(&mut pedidos, &mut player, RAPIDO);
        assert!(levou > PRAZO && levou < PRAZO * 2, "{levou:?}");
        assert!(pedidos.ajudas.is_some());
        assert_eq!(pedidos.times(), None);

        // Sem nenhuma resposta, não fica preso.
        let player = jogo();
        let mut player = player.lock().unwrap();
        chamar(&mut player, "calar(0)");
        let mut pedidos = Pedidos::novo(true, false, false, false);
        assert!(tudo(&mut pedidos, &mut player, RAPIDO) < PRAZO * 4 + PRAZO_DO_PLUGIN);
    }
}
