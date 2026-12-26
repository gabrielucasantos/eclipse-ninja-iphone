//! O modo automático: em cada luta liga os dois botões que o próprio jogo oferece, o de lutar sozinho e o de
//! acelerar, só onde o jogador também poderia tocar neles. O jogo guarda o que está ligado e repete na luta
//! seguinte. Quando as lutas param, avisa.

use ruffle_core::{Argument, Player};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const LUTA: &str = "com.tencent.morefun.naruto.plugin.battle.view::BattleView";
const DADOS: &str = "com.tencent.morefun.naruto.plugin.battle.data::BattleData";
const REGRAS: &str = "com.tencent.morefun.naruto.plugin.battle.data::BattleTypeGroup";
const PEDIR_AUTOMATICO: &str = "com.tencent.morefun.naruto.plugin.battle.notice::RequestAutoFightNotice";
const PEDIR_VELOCIDADE: &str = "com.tencent.morefun.naruto.plugin.battle.notice::RequestSpeedUpNotice";
/// O que o jogo sabe da luta fora da tela dela, e que continua valendo entre as lutas emendadas do exame.
const SITUACAO: (&str, &str) = ("base::ApplicationData", "singleton.getModel('battleStart')");

/// Ao abrir a luta, o jogo repete sozinho o que estava ligado: é o tempo de a resposta chegar.
const ASSENTAR: Duration = Duration::from_secs(2);
/// O exame automático fica 3 segundos na tela da vitória e segue.
const PARADO: Duration = Duration::from_secs(8);
/// Quando o jogo diz que ainda há luta, mas a próxima não abre.
const PRESO: Duration = Duration::from_secs(40);
const CHEFE_MUNDIAL: i32 = 14;
/// Leituras seguidas sem resposta antes de desistir.
const FALHAS: u32 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Botao {
    /// O jogador conseguiria tocar nele agora.
    pode: bool,
    ligado: bool,
    /// O jogo já pediu para ligar, e a resposta não chegou.
    vem: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Luta {
    /// Muda a cada luta, quase sempre.
    numero: f64,
    tipo: i32,
    /// Na tela do resultado, se venceu.
    resultado: Option<bool>,
    automatico: Botao,
    veloz: Botao,
}

/// O que se vê do jogo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Visao {
    luta: Option<Luta>,
    /// O jogo ainda se considera lutando, mesmo sem a tela da luta.
    lutando: bool,
}

#[derive(Clone, Debug, Default)]
struct Controle {
    /// Nesta luta. Um segundo pedido poderia desfazer o primeiro: o servidor inverte, não liga.
    pediu: bool,
    /// Pediu para ligar e ainda não viu ligado.
    esperando: bool,
    visto: Option<bool>,
    /// Vale entre as lutas, até o jogador ligar de novo.
    jogador_desligou: bool,
    /// Foi o app que ligou: só isso ele desfaz.
    do_app: bool,
}

impl Controle {
    /// O que pedir para o botão, se for o caso.
    fn decidir(&mut self, botao: Botao, ligar: bool) -> Option<bool> {
        if !botao.pode {
            return None;
        }
        match self.visto.replace(botao.ligado) {
            Some(true) if !botao.ligado && ligar => (self.jogador_desligou, self.do_app) = (true, false),
            Some(false) if botao.ligado => {
                self.jogador_desligou = false;
                self.do_app |= std::mem::take(&mut self.esperando);
            }
            // Já está desligado: não sobrou nada para o app desfazer.
            _ if !ligar && !botao.ligado => self.do_app = false,
            _ => {}
        }
        let falta = if ligar {
            !botao.ligado && !botao.vem && !self.jogador_desligou
        } else {
            botao.ligado && self.do_app
        };
        if !falta || self.pediu {
            return None;
        }
        (self.pediu, self.esperando) = (true, ligar);
        if !ligar {
            self.do_app = false;
        }
        Some(ligar)
    }

    fn outra_luta(&mut self) {
        (self.pediu, self.esperando, self.visto) = (false, false, None);
    }

    fn pendente(&self) -> bool {
        self.do_app || self.esperando
    }
}

#[derive(Debug, PartialEq)]
enum Acao {
    Automatico(bool),
    Velocidade(bool),
}

#[derive(Debug, Default)]
pub struct Automatico {
    ligado: bool,
    automatico: Controle,
    /// O jogo guarda o acelerar por grupo de tipos de luta. O tipo basta: o app só desfaz onde ele mesmo ligou.
    veloz: HashMap<i32, Controle>,
    numero: Option<f64>,
    desde: Option<Instant>,
    /// Desde quando não há o que esperar das lutas.
    parado: Option<Instant>,
    lutas: u32,
    vitorias: u32,
    derrotas: u32,
    contou: bool,
    /// A luta que estava na tela já tinha resultado.
    acabou: bool,
    falhas: u32,
    aviso: Option<String>,
}

impl Automatico {
    /// Desligar também desfaz o que o app ligou, assim que houver uma luta em que isso seja possível.
    pub fn ligar(&mut self, sim: bool) {
        self.ligado = sim;
        for controle in self.veloz.values_mut().chain([&mut self.automatico]) {
            controle.pediu = false;
            controle.jogador_desligou &= !sim;
        }
        if sim {
            self.falhas = 0;
            // A luta em andamento conta como a primeira.
            (self.numero, self.desde) = (None, None);
        }
        self.recontar();
        self.aviso = None;
    }

    /// O que dizer ao jogador, uma vez só.
    pub fn aviso(&mut self) -> Option<String> {
        self.aviso.take()
    }

    fn recontar(&mut self) {
        (self.lutas, self.vitorias, self.derrotas, self.contou, self.parado) = (0, 0, 0, false, None);
    }

    pub fn andar(&mut self, player: &mut Player, agora: Instant) {
        let pendente = self.automatico.pendente() || self.veloz.values().any(Controle::pendente);
        if !self.ligado && !pendente || self.falhas >= FALHAS {
            return;
        }
        let Some(visao) = ver(player) else {
            self.falhas += 1;
            if self.falhas == FALHAS {
                tracing::warn!("Modo automático: não deu para ler a luta");
                self.aviso = self.ligado.then(|| "O modo automático não conseguiu ler a luta e parou.".into());
            }
            return;
        };
        self.falhas = 0;
        for acao in self.decidir(visao, agora) {
            let (classe, sim) = match acao {
                Acao::Automatico(sim) => (PEDIR_AUTOMATICO, sim),
                Acao::Velocidade(sim) => (PEDIR_VELOCIDADE, sim),
            };
            let foi = player.create_and_call(classe, &[Argument::Bool(sim)], "send").is_some();
            tracing::warn!("Modo automático: {acao:?}{}", if foi { "" } else { ", mas o jogo não aceitou" });
        }
    }

    fn decidir(&mut self, visao: Visao, agora: Instant) -> Vec<Acao> {
        let numero = visao.luta.map(|luta| luta.numero);
        let resultado = visao.luta.and_then(|luta| luta.resultado);
        // Quando outra pessoa do time emenda as lutas, o jogo deixa todas com o mesmo número.
        let recomecou = std::mem::replace(&mut self.acabou, resultado.is_some()) && numero.is_some() && resultado.is_none();
        if numero != self.numero || recomecou {
            self.numero = numero;
            self.desde = numero.map(|_| agora);
            self.contou = false;
            self.automatico.outra_luta();
            self.veloz.values_mut().for_each(Controle::outra_luta);
            self.lutas += u32::from(numero.is_some());
        }
        if let Some(venceu) = resultado
            && !std::mem::replace(&mut self.contou, true)
        {
            *(if venceu { &mut self.vitorias } else { &mut self.derrotas }) += 1;
        }
        self.conferir_fim(visao.luta.is_none() || resultado.is_some(), visao.lutando && resultado.is_none(), agora);

        let Some(luta) = visao.luta.filter(|_| self.desde.is_some_and(|desde| agora - desde >= ASSENTAR)) else {
            return Vec::new();
        };
        if luta.resultado.is_some() {
            return Vec::new();
        }
        let automatico = self.automatico.decidir(luta.automatico, self.ligado).map(Acao::Automatico);
        let veloz = self.veloz.entry(luta.tipo).or_default().decidir(luta.veloz, self.ligado).map(Acao::Velocidade);
        automatico.into_iter().chain(veloz).collect()
    }

    fn conferir_fim(&mut self, parou: bool, vem_outra: bool, agora: Instant) {
        if !parou || self.lutas == 0 || !self.ligado {
            self.parado = None;
            return;
        }
        let desde = *self.parado.get_or_insert(agora);
        if agora - desde < if vem_outra { PRESO } else { PARADO } {
            return;
        }
        let conta = |quantas: u32, uma: &str, varias: &str| {
            (quantas > 0).then(|| format!("{quantas} {}", if quantas == 1 { uma } else { varias }))
        };
        let conta = [conta(self.vitorias, "vitória", "vitórias"), conta(self.derrotas, "derrota", "derrotas")];
        let conta: Vec<_> = conta.into_iter().flatten().collect();
        self.aviso = Some(if conta.is_empty() {
            "As lutas acabaram.".into()
        } else {
            format!("As lutas acabaram: {}.", conta.join(" e "))
        });
        let contou = self.contou;
        self.recontar();
        // A tela do resultado pode continuar aberta: essa luta já entrou na conta.
        self.contou = contou;
    }
}

/// Nada se o jogo mudou e a luta não pode mais ser lida.
fn ver(player: &mut Player) -> Option<Visao> {
    let numero = |lido: &[Vec<Vec<f64>>], i: usize| lido.first().and_then(|dados| dados[i].first()).copied();
    let sim = |lido: &[Vec<Vec<f64>>], i: usize| numero(lido, i).is_some_and(|valor| valor > 0.0);
    let situacao = player.read_list(SITUACAO.0, SITUACAO.1, &["isFighting", "isWin", "startTime", "isWatch"]).unwrap_or_default();
    let mut visao = Visao { luta: None, lutando: sim(&situacao, 0) };
    if !player.is_on_stage(LUTA) {
        return Some(visao);
    }
    let dados = player.read_list(DADOS, "singleton", &["fightType", "isReplay", "isSharedReplaying", "isAutoChallenge"])?;
    // Assistir não é lutar.
    if sim(&dados, 1) || sim(&dados, 2) || sim(&situacao, 3) {
        return Some(visao);
    }
    let tipo = numero(&dados, 0)? as i32;
    let regras = ["isEnableAutoType", "getAutoStatus", "isEnableSpeedType", "getSpeedStatus"].map(|qual| format!("{qual}({tipo})"));
    let regras = player.read_list(REGRAS, "", &regras.each_ref().map(String::as_str))?;
    let tela = [
        "#_uiShowing",
        "#viewUI.skillPanelView.visible",
        "#autoFightBtn.visible",
        "#autoFightBtn.disable",
        "#autoFightBtn.selected",
        "#speedUpBtn.visible",
    ];
    let tela = player.read_list_on_stage(LUTA, "", &tela)?;
    let resultado = player.read_list_on_stage(LUTA, "#fightOverView", &[])?;
    // O chefe mundial tem uma opção própria, que também liga o automático ao abrir a luta.
    let do_chefe = tipo == CHEFE_MUNDIAL && {
        let opcao = player.read_list("worldBoss.model::WBModel", "getInstance()", &["autoBattleFlag"]);
        sim(&opcao.unwrap_or_default(), 0)
    };
    let aberta = sim(&tela, 0) && sim(&tela, 1);
    let ligado = sim(&tela, 4);
    visao.luta = Some(Luta {
        numero: numero(&situacao, 2).unwrap_or_default(),
        tipo,
        resultado: (!resultado.is_empty()).then(|| sim(&situacao, 1)),
        automatico: Botao {
            pode: aberta && sim(&tela, 2) && !sim(&tela, 3) && sim(&regras, 0),
            ligado,
            vem: !ligado && (sim(&regras, 1) || sim(&dados, 3) || do_chefe),
        },
        veloz: Botao { pode: aberta && sim(&tela, 5) && sim(&regras, 2), ligado: sim(&regras, 3), vem: false },
    });
    Some(visao)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESLIGADO: Botao = Botao { pode: true, ligado: false, vem: false };
    const LIGADO: Botao = Botao { pode: true, ligado: true, vem: false };

    fn luta(numero: f64, automatico: Botao, veloz: Botao) -> Visao {
        Visao { luta: Some(Luta { numero, tipo: 5, resultado: None, automatico, veloz }), lutando: true }
    }

    fn fim(numero: f64, venceu: bool) -> Visao {
        let mut visao = luta(numero, LIGADO, LIGADO);
        visao.luta.as_mut().unwrap().resultado = Some(venceu);
        visao
    }

    /// O modo e um relógio: cada chamada passa tantos segundos e devolve o que ele quis fazer.
    fn novo() -> (Automatico, impl FnMut(&mut Automatico, u64, Visao) -> Vec<Acao>) {
        let mut modo = Automatico::default();
        modo.ligar(true);
        let mut agora = Instant::now();
        (modo, move |modo, segundos, visao| {
            agora += Duration::from_secs(segundos);
            modo.decidir(visao, agora)
        })
    }

    #[test]
    fn liga_uma_vez_e_so_onde_pode() {
        let (mut modo, mut passar) = novo();
        assert_eq!(passar(&mut modo, 0, luta(1.0, DESLIGADO, DESLIGADO)), []);
        assert_eq!(passar(&mut modo, 2, luta(1.0, DESLIGADO, DESLIGADO)), [Acao::Automatico(true), Acao::Velocidade(true)]);
        // Sem resposta não insiste.
        assert_eq!(passar(&mut modo, 9, luta(1.0, DESLIGADO, DESLIGADO)), []);
        // Na outra tenta de novo, menos no que o jogo não deixa ou já pediu.
        passar(&mut modo, 1, luta(2.0, Botao::default(), DESLIGADO));
        assert_eq!(passar(&mut modo, 2, luta(2.0, Botao::default(), DESLIGADO)), [Acao::Velocidade(true)]);
        let vem = Botao { vem: true, ..DESLIGADO };
        passar(&mut modo, 1, luta(3.0, vem, LIGADO));
        assert_eq!(passar(&mut modo, 2, luta(3.0, vem, LIGADO)), []);
    }

    #[test]
    fn respeita_quem_desliga_na_mao() {
        let (mut modo, mut passar) = novo();
        passar(&mut modo, 0, luta(1.0, DESLIGADO, LIGADO));
        assert_eq!(passar(&mut modo, 2, luta(1.0, DESLIGADO, LIGADO)), [Acao::Automatico(true)]);
        passar(&mut modo, 1, luta(1.0, LIGADO, LIGADO));
        assert_eq!(passar(&mut modo, 1, luta(1.0, DESLIGADO, LIGADO)), []);
        passar(&mut modo, 1, luta(2.0, DESLIGADO, LIGADO));
        assert_eq!(passar(&mut modo, 2, luta(2.0, DESLIGADO, LIGADO)), []);
        // Ele liga de novo, e a luta seguinte volta ao normal.
        passar(&mut modo, 1, luta(2.0, LIGADO, LIGADO));
        passar(&mut modo, 1, luta(3.0, DESLIGADO, LIGADO));
        assert_eq!(passar(&mut modo, 2, luta(3.0, DESLIGADO, LIGADO)), [Acao::Automatico(true)]);
    }

    #[test]
    fn ao_desligar_desfaz_so_o_que_ligou() {
        let (mut modo, mut passar) = novo();
        passar(&mut modo, 0, luta(1.0, DESLIGADO, LIGADO));
        passar(&mut modo, 2, luta(1.0, DESLIGADO, LIGADO));
        passar(&mut modo, 1, luta(1.0, LIGADO, LIGADO));
        modo.ligar(false);
        assert_eq!(passar(&mut modo, 1, luta(1.0, LIGADO, LIGADO)), [Acao::Automatico(false)]);
        assert_eq!(passar(&mut modo, 1, luta(1.0, DESLIGADO, LIGADO)), []);
        assert!(!modo.automatico.pendente() && !modo.veloz.values().any(Controle::pendente));
        // O servidor recusou, o modo foi desligado e depois o jogador ligou por conta própria.
        let (mut modo, mut passar) = novo();
        passar(&mut modo, 0, luta(1.0, DESLIGADO, LIGADO));
        passar(&mut modo, 2, luta(1.0, DESLIGADO, LIGADO));
        modo.ligar(false);
        passar(&mut modo, 1, luta(2.0, DESLIGADO, LIGADO));
        passar(&mut modo, 5, luta(2.0, DESLIGADO, LIGADO));
        assert_eq!(passar(&mut modo, 1, luta(2.0, LIGADO, LIGADO)), []);
    }

    #[test]
    fn o_acelerar_e_por_tipo_de_luta() {
        let (mut modo, mut passar) = novo();
        let em = |numero, tipo, veloz| {
            let mut visao = luta(numero, LIGADO, veloz);
            visao.luta.as_mut().unwrap().tipo = tipo;
            visao
        };
        // O jogador já tinha acelerado o exame; o app acelera a outra.
        passar(&mut modo, 0, em(1.0, 5, LIGADO));
        passar(&mut modo, 2, em(1.0, 5, LIGADO));
        passar(&mut modo, 1, em(2.0, 1, DESLIGADO));
        assert_eq!(passar(&mut modo, 2, em(2.0, 1, DESLIGADO)), [Acao::Velocidade(true)]);
        passar(&mut modo, 1, em(2.0, 1, LIGADO));
        modo.ligar(false);
        passar(&mut modo, 1, em(3.0, 5, LIGADO));
        assert_eq!(passar(&mut modo, 5, em(3.0, 5, LIGADO)), []);
        passar(&mut modo, 1, em(4.0, 1, LIGADO));
        assert_eq!(passar(&mut modo, 2, em(4.0, 1, LIGADO)), [Acao::Velocidade(false)]);
    }

    #[test]
    fn conta_as_lutas_que_o_jogo_nao_numera_e_a_que_ja_tinha_comecado() {
        let (mut modo, mut passar) = novo();
        for _ in 0..2 {
            passar(&mut modo, 1, luta(-1.0, LIGADO, LIGADO));
            passar(&mut modo, 5, fim(-1.0, true));
        }
        passar(&mut modo, 1, luta(-1.0, LIGADO, LIGADO));
        modo.ligar(false);
        modo.ligar(true);
        passar(&mut modo, 1, luta(-1.0, LIGADO, LIGADO));
        passar(&mut modo, 1, fim(-1.0, true));
        passar(&mut modo, 8, fim(-1.0, true));
        assert_eq!(modo.aviso().as_deref(), Some("As lutas acabaram: 1 vitória."));
        let (mut modo, mut passar) = novo();
        for _ in 0..2 {
            passar(&mut modo, 1, luta(-1.0, LIGADO, LIGADO));
            passar(&mut modo, 5, fim(-1.0, true));
        }
        passar(&mut modo, 8, fim(-1.0, true));
        assert_eq!(modo.aviso().as_deref(), Some("As lutas acabaram: 2 vitórias."));
    }

    #[test]
    fn avisa_quando_as_lutas_acabam() {
        let (mut modo, mut passar) = novo();
        let fora = |lutando| Visao { luta: None, lutando };
        passar(&mut modo, 30, fora(false));
        assert_eq!(modo.aviso(), None);
        passar(&mut modo, 1, luta(1.0, LIGADO, LIGADO));
        passar(&mut modo, 30, fim(1.0, true));
        // O exame segue sozinho em 3 segundos, e a próxima demora a abrir.
        passar(&mut modo, 3, fora(true));
        passar(&mut modo, 20, fora(true));
        passar(&mut modo, 1, luta(2.0, LIGADO, LIGADO));
        passar(&mut modo, 30, fim(2.0, false));
        assert_eq!(modo.aviso(), None);
        passar(&mut modo, 8, fim(2.0, false));
        assert_eq!(modo.aviso().as_deref(), Some("As lutas acabaram: 1 vitória e 1 derrota."));
        // Fechar a tela do resultado não avisa de novo.
        passar(&mut modo, 60, fim(2.0, false));
        passar(&mut modo, 1, fora(false));
        passar(&mut modo, 60, fora(false));
        assert_eq!(modo.aviso(), None);
        // O jogo diz que ainda luta, mas a próxima não abriu.
        passar(&mut modo, 1, luta(3.0, LIGADO, LIGADO));
        passar(&mut modo, 1, fora(true));
        passar(&mut modo, 30, fora(true));
        assert_eq!(modo.aviso(), None);
        passar(&mut modo, 10, fora(true));
        assert_eq!(modo.aviso().as_deref(), Some("As lutas acabaram."));
    }

    /// Com as classes imitadas: lê a tela, liga pelos botões e avisa no fim.
    #[test]
    fn liga_os_botoes_do_jogo() {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/automatico/automatico.abc"));
        let mut player = player.lock().unwrap();
        let (mut modo, mut agora) = (Automatico::default(), Instant::now());
        let mut passar = |modo: &mut Automatico, player: &mut Player, segundos: u64| {
            for _ in 0..segundos {
                agora += Duration::from_secs(1);
                modo.andar(player, agora);
                player.run_frame();
            }
        };
        let chamar = |player: &mut Player, o_que: &str| player.read_texts("Principal", o_que).unwrap().remove(0);
        // Desligado não faz nada.
        chamar(&mut player, "lutar(5)");
        passar(&mut modo, &mut player, 5);
        assert_eq!(chamar(&mut player, "registro(0)"), "");
        modo.ligar(true);
        passar(&mut modo, &mut player, 5);
        assert_eq!(chamar(&mut player, "registro(0)"), "automatico:true veloz:true");
        assert!(ver(&mut player).unwrap().luta.unwrap().automatico.ligado);
        // O jogo repete na luta seguinte, e no ranking os botões são travados.
        for tipo in [5, 15] {
            chamar(&mut player, &format!("lutar({tipo})"));
            passar(&mut modo, &mut player, 5);
        }
        assert_eq!(chamar(&mut player, "registro(0)"), "automatico:true veloz:true");
        chamar(&mut player, "lutar(5)");
        passar(&mut modo, &mut player, 5);
        chamar(&mut player, "vencer(0)");
        passar(&mut modo, &mut player, 10);
        assert_eq!(modo.aviso().as_deref(), Some("As lutas acabaram: 1 vitória."));
        chamar(&mut player, "fechar(0)");
        passar(&mut modo, &mut player, 60);
        assert_eq!(modo.aviso(), None);
        // Desligar o modo devolve os botões como estavam.
        modo.ligar(false);
        chamar(&mut player, "lutar(5)");
        passar(&mut modo, &mut player, 5);
        assert!(chamar(&mut player, "registro(0)").ends_with("automatico:false veloz:false"));
        chamar(&mut player, "assistir(0)");
        assert_eq!(ver(&mut player).unwrap().luta, None);
        assert_eq!(modo.falhas, 0);
    }
}
