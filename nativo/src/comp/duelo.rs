//! Uma luta entre dois times completos, com os dois lados agindo, para saber contra quais times do ranking uma
//! comp ganha. A fórmula de dano fica no servidor do jogo: isto é uma estimativa, boa para comparar comps entre si.

use super::*;

/// O jogo encerra a luta depois destas rodadas.
const RODADAS: usize = 10;
/// Quantas rodadas um time do topo leva para derrubar outro igual, se ninguém cura nem trava. O dano das fichas
/// não está na mesma unidade da vida, e isto acerta as duas.
const RODADAS_ATE_CAIR: f64 = 4.0;
/// Um controle nunca trava com certeza: há resistência e imunidade que os textos não dizem.
const TRAVA_NO_MAXIMO: f64 = 0.9;
/// O que sempre passa pela defesa, por maior que ela seja.
const PASSA_NO_MINIMO: f64 = 0.1;
/// Com que força uma vantagem no fim da luta vira certeza de vitória.
const CERTEZA: f64 = 3.0;
/// Com menos adversários que isto, o placar não diz nada.
const ADVERSARIOS_NO_MINIMO: usize = 3;

/// De que atributo de quem usa sai a porcentagem de uma cura ou de um escudo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Base {
    /// A vida de quem recebe, quando o texto não diz outra coisa.
    #[default]
    Vida,
    Resistencia,
    Ninjutsu,
}

/// Uma cura ou um escudo: quanto, de 0 a 1, de quê e para quantos do time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Socorro {
    pub quanto: f64,
    pub base: Base,
    pub quantos: usize,
}

impl Socorro {
    fn maior(self, outro: Self) -> Self {
        if outro.quanto > self.quanto { outro } else { self }
    }

    fn vale(self, de_quem: &Unidade, cheia: f64) -> f64 {
        self.quanto * match self.base {
            Base::Vida => cheia,
            Base::Resistencia => de_quem.resistencia,
            Base::Ninjutsu => de_quem.ninjutsu,
        }
    }
}

/// O que a habilidade faz além do dano, tirado do texto dela.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Apoio {
    /// Quanto da próxima ação de quem foi atingido se perde, de 0 a 1.
    pub trava: f64,
    pub cura: Socorro,
    pub escudo: Socorro,
    /// O escudo vale desde o começo da luta.
    pub no_inicio: bool,
    /// Só os da Akatsuki recebem.
    pub da_akatsuki: bool,
    /// Quem tem não é travado.
    pub imune: bool,
    /// Quem tem não flutua, não cai e não é repelido: a corrente do adversário para nele.
    pub armadura: bool,
    /// De quantos do time tira os debuffs.
    pub limpa: usize,
    /// O primeiro debuff que cada um do time sofre na rodada não vale.
    pub protege: bool,
    /// Quanto aumenta o ataque e o ninjutsu de quem está com escudo.
    pub com_escudo: f64,
    /// Quanto aumenta as curas do time.
    pub cura_mais: f64,
    /// O time faz mais um ataque padrão.
    pub ataque_extra: bool,
    /// Tira os escudos dos dois lados, e quem não é da Akatsuki fica sem esotérica na rodada.
    pub barreira: bool,
    /// Com que chance uma passiva bate sozinha em cada rodada.
    pub golpe: f64,
    /// Que parte dos golpes quem tem costuma evitar.
    pub esquiva: f64,
    /// Quanto do dano deixa de chegar em quem tem, e no time todo enquanto ele está de pé.
    pub reduz: f64,
    pub reduz_no_time: f64,
    /// Com quanto da vida volta a primeira vez que cai.
    pub revive: f64,
    /// Tira na rodada a imunidade ou a armadura de quem atinge.
    pub suprime: bool,
    /// Ninguém se esquiva.
    pub inevitavel: bool,
}

/// O grupo da Akatsuki nas fichas.
const AKATSUKI: i32 = 11;

/// O número antes do primeiro "%", de 0 a 1.
fn porcentagem(frase: &str) -> Option<f64> {
    let antes = frase[..frase.find('%')?].trim_end();
    let inicio = antes.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').len();
    antes[inicio..].parse::<f64>().ok().map(|valor| valor / 100.0)
}

/// O texto vem em minúsculas e sem as marcas de cor.
pub(super) fn ler_apoio(descricao: &str) -> Apoio {
    /// Os que impedem de agir valem mais que os que tiram só o ataque básico ou só a esotérica.
    const TRAVAS: [(&str, f64); 15] = [
        ("imobil", 1.0), ("imóve", 1.0), ("immobil", 1.0), ("sono", 1.0), ("dormir", 1.0), ("sleep", 1.0),
        ("caos", 1.0), ("chaos", 1.0), ("prisão", 1.0), ("paralis", 0.7), ("acupuntur", 0.4), ("cegueira", 0.4),
        ("blind", 0.4), ("interrup", 0.3), ("interromp", 0.3),
    ];
    /// Quando o texto não diz quanto.
    const CURA: f64 = 0.1;
    const NO_MAXIMO: f64 = 0.5;
    let mut apoio = Apoio::default();
    for frase in descricao.split(". ") {
        let tem = |trechos: &[&str]| trechos.iter().any(|trecho| frase.contains(trecho));
        ler_passiva(frase, &mut apoio);
        // "Suprimir a imunidade" é contra o outro time.
        let imune = tem(&["imune", "imunidade", "immune"]) && !frase.contains("suprim");
        let do_debuff = tem(&["debuf", "efeitos negativos"]);
        apoio.armadura |= imune && tem(&["flutuação", "repulsão"]) && !tem(&["recebe", "todos", "todas"]);
        apoio.imune |= imune && (do_debuff || tem(&["controle", "imunidade avançada", "imunidade de nível", "imunidade nível"]));
        let possui = tem(&[" tem ", " é "]) && !tem(&["suprim", "não ", "oponente", "inimig"]);
        apoio.armadura |= possui && tem(&["super armadura", "super armor"]);
        if !imune && !tem(&["remove", "cancela", "dissipa", " sob ", "unidades com", "ninjas com"]) {
            let maior = TRAVAS.iter().filter(|(nome, _)| frase.contains(nome)).map(|(_, peso)| *peso).fold(0.0, f64::max);
            apoio.trava = apoio.trava.max(maior);
        }
        let quantos = quantos_do_time(frase);
        let base = match () {
            _ if tem(&["da resistência", "de resistência", "resistance"]) => Base::Resistencia,
            _ if frase.contains("base") && frase.contains("ninjutsu") => Base::Ninjutsu,
            _ => Base::Vida,
        };
        let quanto = || porcentagem(frase).unwrap_or(CURA).min(NO_MAXIMO);
        if tem(&["cicatrização recebidos", "cura recebid"]) {
            apoio.cura_mais = apoio.cura_mais.max(porcentagem(frase).unwrap_or(0.0));
            continue;
        }
        if frase.contains("tendo um") && frase.contains("escudo") {
            apoio.com_escudo = apoio.com_escudo.max(porcentagem(frase).unwrap_or(0.0));
            continue;
        }
        if do_debuff && tem(&["cancela", "dispel", "dissipa", "remove"]) && !tem(&["não pode ser", "do oponente", "do inimigo"]) {
            if frase.contains("primeiro debuff") {
                apoio.protege = true;
            } else {
                apoio.limpa = apoio.limpa.max(quantos);
            }
        }
        apoio.ataque_extra |= frase.contains("ataque básico extra");
        apoio.barreira |= frase.contains("barreira") && frase.contains("escudos") && frase.contains("ambos os campos");
        let cura = frase.trim_start().starts_with("cura")
            || tem(&["cura ", "curar ", "recupera", "restaura"]) && tem(&["vida", "pv", "saúde"]);
        let impede = tem(&["não pode", "não podem", "reduz", "impede", "incapaz"]);
        // O que só vem se o inimigo cair não dá para contar em toda rodada.
        if cura && !impede && !frase.contains("for derrotad") {
            apoio.cura = apoio.cura.maior(Socorro { quanto: quanto(), base, quantos });
        }
        if frase.contains("escudo") && !impede && !tem(&["ignora", "negligencia", "remove", "escudos e buffs", "buffs e escudos", "buffs e  escudos"])
            && (!frase.contains("cancela") || do_debuff)
        {
            apoio.escudo = apoio.escudo.maior(Socorro { quanto: quanto(), base, quantos });
            apoio.no_inicio |= tem(&["início da batalha", "início de uma batalha", "início da luta"]);
            apoio.da_akatsuki |= frase.contains("unidades akatsuki");
        }
    }
    apoio
}

/// O que acontece sem o jogador escolher: golpes de toda rodada, esquiva, redução de dano e voltar depois de cair.
fn ler_passiva(frase: &str, apoio: &mut Apoio) {
    const NA_RODADA: [&str; 13] = [
        "no início da rodada", "no início de rodada", "no início das rodada", "no início de uma rodada", "no início de cada rodada",
        "no início das ronda", "no início de ronda", "no início da ronda", "no final da rodada", "no final de cada rodada",
        "antes de uma ação", "antes da primeira ação", "habilidade adicional",
    ];
    /// O que o texto promete só às vezes, sem dizer com que frequência.
    const TALVEZ: f64 = 0.5;
    const NO_MAXIMO: f64 = 0.4;
    let tem = |trechos: &[&str]| trechos.iter().any(|trecho| frase.contains(trecho));
    // "Se", "sob uma barreira", "quando houver".
    let condicional = frase.trim_start().starts_with("se ") || tem(&[" se ", "sob ", "quando ", "ímpares", "chance"]);
    if tem(&NA_RODADA) && tem(&["causa dano", "causar dano", "causa mais", "danos inevit"]) {
        apoio.golpe = apoio.golpe.max(if condicional { TALVEZ } else { 1.0 });
    }
    // A outra metade das rodadas.
    if apoio.golpe > 0.0 && frase.contains("rondas pares") {
        apoio.golpe = 1.0;
    }
    if tem(&["escapar", "esquiv", "evasão", "fugir"]) && !tem(&["não pode", "ignora", "oponente"]) {
        let quanto = if tem(&["grande chance", "grandes chances", "alta chance", "altas chances"]) { 0.3 } else { 0.15 };
        let so_de_um_tipo = tem(&["básico", "esotérica", "perseguiç", "taijutsu", "ninjutsu"]);
        apoio.esquiva = apoio.esquiva.max(quanto * if so_de_um_tipo { TALVEZ } else { 1.0 });
    }
    let sofre = tem(&["recebid", "recebe", "sofrid", "sofre"]);
    if frase.contains("menos dano") || frase.contains("reduz") && frase.contains("dan") && sofre && !tem(&["oponente", "inimig", "atingid"]) {
        let vezes = |trechos: &[&str]| if tem(trechos) { TALVEZ } else { 1.0 };
        let quanto = porcentagem(frase).unwrap_or(0.0).min(1.0) * vezes(&["primeir"]) * vezes(&["básico", "esotérica", "perseguiç", "taijutsu", "ninjutsu"]);
        let onde = if tem(&["sua formação", "seu alinhamento", "sua equip", "seu time"]) { &mut apoio.reduz_no_time } else { &mut apoio.reduz };
        *onde = onde.max(quanto.min(NO_MAXIMO));
    }
    if let Some((_, depois)) = frase.split_once("revive com") {
        apoio.revive = apoio.revive.max(porcentagem(depois).unwrap_or(0.0).min(1.0));
    }
    apoio.suprime |= tem(&["suprimir a imunidade", "suprimir a super", "suprime a imunidade", "suprime a super"]);
    apoio.inevitavel |= tem(&["inevitáv", "inevitáve", "não pode ser evitad"]);
}

/// Quantos do time a frase alcança: um número dito, uma linha ou todos; sem nada disso, só um.
fn quantos_do_time(frase: &str) -> usize {
    /// Quatro ninjas em nove casas: uma linha cheia é rara.
    const NA_LINHA: usize = 2;
    let palavras: Vec<_> = frase.split_whitespace().collect();
    let dito = palavras.windows(2).find(|par| par[1].starts_with("unidade") || par[1].starts_with("ninja"));
    if let Some(dito) = dito.and_then(|par| par[0].parse::<usize>().ok()) {
        return dito.clamp(1, TAMANHO_DO_TIME);
    }
    let tem = |trechos: &[&str]| trechos.iter().any(|trecho| frase.contains(trecho));
    match () {
        _ if tem(&["linha "]) => NA_LINHA,
        _ if tem(&["todas", "todos", "sua equip", "sua formação", "tua equip", "vossa"]) => TAMANHO_DO_TIME,
        _ => 1,
    }
}

/// O que um golpe fez, para o outro lado sofrer.
#[derive(Clone, Copy)]
pub(super) struct Golpe {
    pub dano: f64,
    /// O ataque ou o ninjutsu de quem bateu, já aumentado: é o que a defesa do alvo desconta.
    pub poder: f64,
    /// Quanto do golpe é taijutsu, de 0 a 1: esta parte para na defesa, e o resto na resistência.
    pub corpo_a_corpo: f64,
    pub alvos: usize,
    pub apoio: Apoio,
    pub chance: f64,
    pub quem: usize,
}

/// Um time pronto para lutar.
pub(super) struct Lado<'a> {
    pub unidades: [&'a Unidade<'a>; TAMANHO_DO_TIME],
    pub habilidades: Vec<Vec<&'a Habilidade>>,
    pub da_ajuda: &'a [Bonus],
    pub esotericas: [bool; TAMANHO_DO_TIME],
}

impl<'a> Lado<'a> {
    pub fn luta(&self) -> Luta<'_> {
        Luta::nova(Aba::Pvp, self.unidades, self.habilidades.clone(), self.da_ajuda)
    }
}

/// Um time do ranking, na ordem de ação.
#[derive(Clone)]
pub(super) struct Adversario<'a> {
    unidades: Vec<Unidade<'a>>,
    /// As mesmas com os atributos que o servidor mandou, se mandou os de todos.
    reais: Option<Vec<Unidade<'a>>>,
    habilidades: Vec<Vec<&'a Habilidade>>,
}

impl<'a> Adversario<'a> {
    /// Nada se o time não tem quatro. Os atributos são os que os ninjas dele teriam no `nivel` do jogador e com os
    /// cuidados dele: assim o placar mede a comp, e não quem gastou mais.
    fn novo(fichas: &'a Fichas, time: &TimeDoRanking, nivel: u32, escala: Escala) -> Option<Self> {
        let mut membros: Vec<(u32, Option<usize>)> = time.ninjas.clone();
        membros.extend(time.principal);
        let vez = |casa: Option<usize>| casa.and_then(|casa| ORDEM_DAS_CASAS.iter().position(|outra| *outra == casa));
        membros.sort_by_key(|(_, casa)| vez(*casa).unwrap_or(usize::MAX));
        if membros.len() != TAMANHO_DO_TIME {
            return None;
        }
        let igual = |id: u32| {
            let dele = time.fichas.iter().find(|ninja| ninja.id == id || principal(ninja.id) == Some(id));
            dele.cloned().unwrap_or(Ninja { id, ..Ninja::default() })
        };
        let montar = |reais: bool| -> Option<Vec<Unidade<'a>>> {
            let unidades = membros.iter().map(|(id, _)| {
                let ninja = igual(*id);
                if reais {
                    let completo = ninja.ataque.is_some() && ninja.ninjutsu.is_some() && ninja.vida.is_some();
                    return Unidade::nova(fichas, &Ninja { id: *id, ..ninja }, escala).filter(|_| completo);
                }
                let sem_atributos = Ninja { id: *id, ..ninja.sem_atributos(nivel) };
                Unidade::nova(fichas, &sem_atributos, escala)
            });
            unidades.collect()
        };
        let unidades = montar(false)?;
        let habilidades = unidades.iter().map(|unidade| match principal(unidade.id) {
            Some(_) => time.talentos.iter().filter_map(|id| fichas.habilidades.get(id)).collect(),
            None => unidade.habilidades.clone(),
        });
        Some(Self { habilidades: habilidades.collect(), reais: montar(true), unidades })
    }

    /// Um time já montado.
    pub fn pronto(unidades: Vec<Unidade<'a>>, habilidades: Vec<Vec<&'a Habilidade>>) -> Self {
        Self { unidades, reais: None, habilidades }
    }

    fn lado<'b>(&'b self, unidades: &'b [Unidade<'a>]) -> Lado<'b> where 'a: 'b {
        Lado {
            unidades: std::array::from_fn(|i| &unidades[i]),
            habilidades: self.habilidades.clone(),
            da_ajuda: &[],
            esotericas: [true; TAMANHO_DO_TIME],
        }
    }
}

/// Os times do ranking contra os quais dá para lutar.
pub(super) struct Adversarios<'a> {
    times: Vec<Adversario<'a>>,
    /// Quanto da vida vale um ponto de dano das fichas.
    dano: f64,
    /// Quanto o meu lado bate a menos e apanha a mais, para medir comps quando as lutas em força igual são fáceis demais.
    pub vantagem: f64,
}

/// Como uma comp se sai contra todos.
#[derive(Clone, Debug, Default)]
pub(super) struct Placar {
    /// Quanto sobra a mais para este time no fim de cada luta, de -1 a 1.
    pub margens: Vec<f64>,
}

impl Placar {
    pub fn vitorias(&self) -> usize {
        self.margens.iter().filter(|margem| **margem > 0.0).count()
    }

    /// Quantas lutas venceria em média: uma luta apertada vale perto de meia. É o que ordena as comps, porque o
    /// número inteiro muda aos saltos.
    pub fn esperadas(&self) -> f64 {
        self.margens.iter().map(|margem| 0.5 + 0.5 * (margem * CERTEZA).tanh()).sum()
    }
}

impl<'a> Adversarios<'a> {
    pub fn novos(fichas: &'a Fichas, ranking: &[TimeDoRanking], nivel: u32, escala: Escala) -> Option<Self> {
        let times: Vec<_> = ranking.iter().filter_map(|time| Adversario::novo(fichas, time, nivel, escala)).collect();
        Self::dos_times(times)
    }

    pub fn dos_times(times: Vec<Adversario<'a>>) -> Option<Self> {
        if times.len() < ADVERSARIOS_NO_MINIMO {
            return None;
        }
        let (mut vida, mut por_rodada) = (0.0, 0.0);
        for time in &times {
            let lado = time.lado(&time.unidades);
            vida += time.unidades.iter().map(|unidade| unidade.vida).sum::<f64>();
            por_rodada += lado.luta().lutar(lado.esotericas).dano / Aba::Pvp.regra().rodadas as f64;
        }
        // A defesa também entra na conta de quantas rodadas um time dura.
        let todas = || times.iter().flat_map(|time| &time.unidades);
        let quantas = todas().count() as f64;
        let (defesa, resistencia) = todas().fold((0.0, 0.0), |soma, u| (soma.0 + u.defesa / quantas, soma.1 + u.resistencia / quantas));
        let (passou, poder) = todas().fold((0.0, 0.0), |soma, u| {
            (soma.0 + u.ataque * passa(u.ataque, defesa) + u.ninjutsu * passa(u.ninjutsu, resistencia), soma.1 + u.ataque + u.ninjutsu)
        });
        let dano = vida / (RODADAS_ATE_CAIR * por_rodada * (passou / poder));
        dano.is_finite().then_some(Self { times, dano, vantagem: 1.0 })
    }

    pub fn quantos(&self) -> usize {
        self.times.len()
    }

    pub fn enfrentar(&self, meu: &Lado) -> Placar {
        self.com_vantagem(meu, 1.0)
    }

    fn com_vantagem(&self, meu: &Lado, vantagem: f64) -> Placar {
        let dano = [self.dano / vantagem, self.dano * vantagem];
        Placar { margens: self.times.iter().map(|time| duelar(meu, &time.lado(&time.unidades), dano)).collect() }
    }

    /// O mesmo, com os atributos de verdade dos dois lados: nada se o servidor não mandou os de todos.
    pub fn enfrentar_os_reais(&self, meu: &Lado) -> Option<Placar> {
        let margens = self.times.iter().map(|time| Some(duelar(meu, &time.lado(time.reais.as_ref()?), [self.dano; 2])));
        Some(Placar { margens: margens.collect::<Option<_>>()? })
    }

    /// Acha a vantagem dos outros que deixa este time com metade das lutas: aí qualquer melhora aparece.
    pub fn equilibrar(&mut self, meu: &Lado) {
        const LIMITE: f64 = 16.0;
        const PASSOS: usize = 14;
        let (mut facil, mut dificil) = (1.0 / LIMITE, LIMITE);
        for _ in 0..PASSOS {
            self.vantagem = f64::sqrt(facil * dificil);
            if self.vence(meu) > 50.0 { facil = self.vantagem } else { dificil = self.vantagem }
        }
    }

    /// De cada 100 lutas em força igual, com a vantagem, quantas venceria.
    ///
    /// Perto do empate uma luta vira de uma vez: a média em volta mostra também as melhoras pequenas.
    pub fn vence(&self, meu: &Lado) -> f64 {
        const EM_VOLTA: [f64; 3] = [0.75, 1.0, 1.0 / 0.75];
        let esperadas = EM_VOLTA.map(|vezes| self.com_vantagem(meu, self.vantagem * vezes).esperadas());
        100.0 * esperadas.iter().sum::<f64>() / (EM_VOLTA.len() * self.quantos()) as f64
    }

    /// Os nomes de um time, para mostrar sem dizer de quem é.
    pub fn nomes(&self, i: usize) -> Vec<String> {
        let nome = |unidade: &Unidade| unidade.nome.trim_matches(['[', ']']).to_owned();
        self.times[i].unidades.iter().map(|unidade| if principal(unidade.id).is_some() { nome(unidade) } else { unidade.nome.to_owned() }).collect()
    }
}

/// Quem age antes em cada vez: a iniciativa só se compara com a de quem está na mesma vez do outro time. Nada se
/// empatou ou se falta a de um dos dois.
fn vezes(a: &Lado, b: &Lado) -> [Option<usize>; TAMANHO_DO_TIME] {
    std::array::from_fn(|i| {
        let (minha, dele) = (a.unidades[i].iniciativa?, b.unidades[i].iniciativa?);
        (minha != dele).then_some(usize::from(dele > minha))
    })
}

/// Quanto sobra a mais para `a`, de -1 a 1. Onde não se sabe quem age antes, vale a média.
fn duelar(a: &Lado, b: &Lado, dano: [f64; 2]) -> f64 {
    let vezes = vezes(a, b);
    let com = |na_duvida: usize| lutar([a, b], vezes.map(|quem| quem.unwrap_or(na_duvida)), dano);
    if vezes.iter().all(Option::is_some) { com(0) } else { (com(0) + com(1)) / 2.0 }
}

struct Corpo {
    vida: f64,
    cheia: f64,
    defesa: f64,
    resistencia: f64,
    escudo: f64,
    /// Quanto da próxima ação está perdido.
    travado: f64,
    imune: bool,
    armadura: bool,
    imune_na_rodada: bool,
    /// O primeiro debuff da rodada não vale.
    protegido: bool,
    /// Quanto recupera a cada rodada.
    regenera: f64,
    esquiva: f64,
    reduz: f64,
    revive: f64,
    /// Sem imunidade nem armadura até a próxima rodada.
    suprimido: bool,
}

/// O maior efeito passivo de um tipo entre os que estão de pé.
fn passivo(lado: &Lado, corpos: &[Corpo; TAMANHO_DO_TIME], efeito: fn(&Apoio) -> f64) -> f64 {
    let de_pe = (0..TAMANHO_DO_TIME).filter(|i| corpos[*i].vida > 0.0);
    let passivas = de_pe.flat_map(|i| lado.habilidades[i].iter().filter(|h| h.tipo > 2));
    passivas.map(|h| efeito(&h.apoio)).fold(0.0, f64::max)
}

fn lutar(lados: [&Lado; 2], primeiro: [usize; TAMANHO_DO_TIME], dano: [f64; 2]) -> f64 {
    let mut lutas = lados.map(Lado::luta);
    let mut corpos = lados.map(|lado| {
        std::array::from_fn::<_, TAMANHO_DO_TIME, _>(|i| {
            let passivas = |quem: usize| lado.habilidades[quem].iter().filter(|h| h.tipo > 2);
            let cheia = lado.unidades[i].vida;
            // Os do começo da luta chegam aos outros; os demais ficam com o dono.
            let escudos = (0..TAMANHO_DO_TIME).flat_map(|dono| {
                let chegam = passivas(dono).filter(move |h| {
                    let outros = h.apoio.no_inicio && h.apoio.escudo.quantos > 1;
                    let serve = !h.apoio.da_akatsuki || lado.unidades[i].tem(&[AKATSUKI]);
                    serve && (dono == i || outros)
                });
                chegam.map(move |h| h.apoio.escudo.vale(lado.unidades[dono], cheia))
            });
            let regenera = passivas(i).map(|h| h.apoio.cura.vale(lado.unidades[i], cheia) / cheia.max(1.0));
            Corpo {
                vida: cheia,
                cheia,
                defesa: lado.unidades[i].defesa,
                resistencia: lado.unidades[i].resistencia,
                escudo: escudos.fold(0.0, f64::max),
                travado: 0.0,
                imune: passivas(i).any(|h| h.apoio.imune),
                armadura: passivas(i).any(|h| h.apoio.armadura),
                imune_na_rodada: false,
                protegido: false,
                regenera: regenera.fold(0.0, f64::max).min(0.1),
                esquiva: passivas(i).map(|h| h.apoio.esquiva).fold(0.0, f64::max),
                reduz: passivas(i).map(|h| h.apoio.reduz).fold(0.0, f64::max),
                revive: passivas(i).map(|h| h.apoio.revive).fold(0.0, f64::max),
                suprimido: false,
            }
        })
    });
    for (luta, lado) in lutas.iter_mut().zip(lados) {
        luta.golpes = Some(Vec::new());
        luta.comecar(lado.esotericas);
    }
    for rodada in 0..RODADAS {
        for ((luta, corpos), lado) in lutas.iter_mut().zip(&mut corpos).zip(lados) {
            luta.abrir(rodada);
            luta.esotericas = lado.esotericas;
            let protegidos = passivo(lado, corpos, |apoio| f64::from(u8::from(apoio.protege))) > 0.0;
            let cura = 1.0 + passivo(lado, corpos, |apoio| apoio.cura_mais);
            for corpo in corpos.iter_mut().filter(|corpo| corpo.vida > 0.0) {
                (corpo.imune_na_rodada, corpo.protegido, corpo.suprimido) = (false, protegidos, false);
                if rodada > 0 {
                    corpo.vida = (corpo.vida + corpo.regenera * cura * corpo.cheia).min(corpo.cheia);
                }
            }
        }
        // As esotéricas imediatas dos dois times saem antes de qualquer ataque.
        for (imediatas, quem) in [true, false].into_iter().flat_map(|fase| (0..TAMANHO_DO_TIME).map(move |quem| (fase, quem))) {
            for lado in [primeiro[quem], 1 - primeiro[quem]] {
                if corpos[lado][quem].vida <= 0.0 {
                    continue;
                }
                let com_escudo = passivo(lados[lado], &corpos[lado], |apoio| apoio.com_escudo);
                for (i, corpo) in corpos[lado].iter().enumerate() {
                    lutas[lado].inteiro[i] = if corpo.vida > 0.0 { 1.0 - corpo.travado } else { 0.0 };
                    lutas[lado].reforco[i] = if corpo.escudo > 0.0 { com_escudo } else { 0.0 };
                }
                let de_pe = || corpos[1 - lado].iter().filter(|corpo| corpo.vida > 0.0);
                lutas[lado].blindados = de_pe().filter(|corpo| corpo.armadura && !corpo.suprimido).count() as f64 / de_pe().count().max(1) as f64;
                if imediatas {
                    lutas[lado].bater_sozinho(quem);
                    lutas[lado].soltar(quem, rodada, |h| h.imediata);
                } else {
                    if lutas[lado].soltar(quem, rodada, |h| !h.imediata) {
                        lutas[lado].atacar_na_vez(quem, rodada);
                    }
                    corpos[lado][quem].travado = 0.0;
                }
                let cura = 1.0 + passivo(lados[lado], &corpos[lado], |apoio| apoio.cura_mais);
                for golpe in std::mem::take(lutas[lado].golpes.as_mut().unwrap()) {
                    // Quem está todo travado não chega a usar a habilidade.
                    if golpe.apoio.barreira && golpe.chance >= 0.5 {
                        corpos.iter_mut().flatten().for_each(|corpo| corpo.escudo = 0.0);
                        for (solta, unidade) in lutas[1 - lado].esotericas.iter_mut().zip(lados[1 - lado].unidades) {
                            *solta &= unidade.tem(&[AKATSUKI]);
                        }
                    }
                    ajudar(&mut corpos[lado], &golpe, lados[lado].unidades[golpe.quem], cura);
                    let reduz = passivo(lados[1 - lado], &corpos[1 - lado], |apoio| apoio.reduz_no_time);
                    sofrer(&mut corpos[1 - lado], &golpe, dano[lado] * (1.0 - reduz));
                }
                if corpos[1 - lado].iter().all(|corpo| corpo.vida <= 0.0) {
                    return sobra(&corpos);
                }
            }
        }
    }
    sobra(&corpos)
}

fn ajudar(corpos: &mut [Corpo; TAMANHO_DO_TIME], golpe: &Golpe, de_quem: &Unidade, cura_mais: f64) {
    let Apoio { cura, escudo, limpa, imune, .. } = golpe.apoio;
    let ate = cura.quantos.max(escudo.quantos).max(limpa);
    if ate == 0 {
        return;
    }
    let mut vivos: Vec<_> = corpos.iter_mut().filter(|corpo| corpo.vida > 0.0).collect();
    vivos.sort_by(|a, b| (a.vida / a.cheia).total_cmp(&(b.vida / b.cheia)));
    for (i, corpo) in vivos.into_iter().take(ate).enumerate() {
        if i < cura.quantos {
            corpo.vida = (corpo.vida + cura.vale(de_quem, corpo.cheia) * cura_mais * golpe.chance).min(corpo.cheia);
        }
        if i < escudo.quantos {
            // Escudos não somam.
            corpo.escudo = corpo.escudo.max(escudo.vale(de_quem, corpo.cheia) * golpe.chance);
        }
        if i < limpa {
            corpo.travado *= 1.0 - golpe.chance.min(1.0);
            corpo.imune_na_rodada |= imune && golpe.chance >= 0.5;
        }
    }
}

/// Quanto do golpe passa pela defesa. A fórmula do jogo não é pública: um guia dos jogadores diz que 7.000 de
/// ataque contra 3.500 de defesa tiram 3.500.
fn passa(poder: f64, defesa: f64) -> f64 {
    if poder > 0.0 { (1.0 - defesa / poder).clamp(PASSA_NO_MINIMO, 1.0) } else { 1.0 }
}

/// Quem está na frente apanha primeiro.
fn sofrer(corpos: &mut [Corpo; TAMANHO_DO_TIME], golpe: &Golpe, dano: f64) {
    let alvos = golpe.alvos.clamp(1, TAMANHO_DO_TIME);
    let em_cada = golpe.dano * dano / alvos as f64;
    for corpo in corpos.iter_mut().filter(|corpo| corpo.vida > 0.0).take(alvos) {
        let defesa = corpo.defesa * golpe.corpo_a_corpo + corpo.resistencia * (1.0 - golpe.corpo_a_corpo);
        let acerta = if golpe.apoio.inevitavel { 1.0 } else { 1.0 - corpo.esquiva };
        let em_cada = em_cada * passa(golpe.poder, defesa) * acerta * (1.0 - corpo.reduz);
        let no_escudo = em_cada.min(corpo.escudo);
        corpo.escudo -= no_escudo;
        corpo.vida -= em_cada - no_escudo;
        if corpo.vida <= 0.0 && corpo.revive > 0.0 {
            corpo.vida = corpo.cheia * std::mem::take(&mut corpo.revive);
        }
        corpo.suprimido |= golpe.apoio.suprime && golpe.chance >= 0.5;
        let trava = golpe.apoio.trava * golpe.chance;
        if trava > 0.0 && (!corpo.imune || corpo.suprimido) && !corpo.imune_na_rodada && !std::mem::take(&mut corpo.protegido) {
            corpo.travado = (corpo.travado + trava).min(TRAVA_NO_MAXIMO);
        }
    }
}

fn sobra(corpos: &[[Corpo; TAMANHO_DO_TIME]; 2]) -> f64 {
    let parte = |lado: &[Corpo; TAMANHO_DO_TIME]| {
        let (vida, cheia) = lado.iter().fold((0.0, 0.0), |soma, corpo| (soma.0 + corpo.vida.max(0.0), soma.1 + corpo.cheia));
        if cheia > 0.0 { vida / cheia } else { 0.0 }
    };
    parte(&corpos[0]) - parte(&corpos[1])
}
