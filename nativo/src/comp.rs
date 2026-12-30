//! Monta o melhor time para cada aba da Ilusão Infinita, e uma estimativa para PvP, com os ninjas do
//! jogador. Só sugere: nada muda no jogo.
//!
//! A conta de verdade é do servidor. Aqui a luta é simulada com as fichas do jogo, com os bônus que os
//! textos das passivas descrevem e com as regras do simulador de correntes da tela de talentos.

use crate::registro::{self, PVP, Registro, Tres};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::sync::OnceLock;

pub const HABILIDADES: &str = "config/skill/skillcfg.xml";
pub const DOS_NINJAS: &str = "config/skill/ninjaskillcfg.xml";
const NINJAS: &str = "config/user/ninjainfocfg.xml";
const TALENTOS: &str = "config/skill/talentskillconfigcfg.xml";
/// Na ordem que `Fichas::ler` espera.
pub const ARQUIVOS: [&str; 4] = [HABILIDADES, DOS_NINJAS, NINJAS, TALENTOS];

/// O principal e mais três.
pub const TAMANHO_DO_TIME: usize = 4;
/// O chakra chega a 20 na primeira rodada, 40 na segunda, até o limite.
const CHAKRA_POR_RODADA: i32 = 20;
const CHAKRA_MAXIMO: i32 = 100;
const DANO_NA_FRAQUEZA: f64 = 0.2;
const FOGO: u32 = 2;
const VENTO: u32 = 3;
const RAIO: u32 = 4;
const TERRA: u32 = 5;
const AGUA: u32 = 6;

pub mod alocar;
mod apice;
pub mod aprendizado;
pub mod combate;
mod duelo;
pub mod evoluir;
pub mod exame;
mod meta;
pub mod pacotes;
pub mod padrao;

/// Onde o time vai lutar, na ordem dos botões da tela.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aba {
    Forca,
    Coracao,
    Vontade,
    Pvp,
    /// Que ninjas buscar e que personagem principal usar, no PvP.
    Evoluir,
    /// O Teste do Ápice: todos os ninjas liberados, atributos iguais e um limite de fichas por patente.
    Apice,
    /// O que os times do ranking têm em comum, sem simular nada.
    Padrao,
    /// O evento da raposa de nove caudas.
    Raposa,
    /// As metas de atributos que saem dos times do ranking.
    Stack,
    /// O Teste Shinobi, no andar em que o jogador está.
    Exame,
}

struct Regra {
    titulo: &'static str,
    /// O que cada aba multiplica: ataque padrão, perseguição e esotérica. +1000% é 11 vezes.
    pesos: [f64; 3],
    /// A fraqueza de cada inimigo; 0 é nenhuma.
    inimigos: &'static [u32],
    /// O que o jogador precisa saber, embaixo do time.
    recado: &'static str,
    /// O jogo encerra a luta na décima. No PvP contam as primeiras, que costumam decidir.
    rodadas: usize,
}

const TROQUE: &str = "A Ilusão usa a formação normal do jogo: troque o time ao mudar de ilusão.";

const REGRAS: [Regra; 5] = [
    // Gamachu pode ser derrubado e lançado, e é imune a buffs e debuffs.
    Regra { titulo: "Ilusão de Perseguição", pesos: [1.0, 11.0, 1.0], inimigos: &[TERRA], recado: TROQUE, rodadas: 10 },
    Regra {
        titulo: "Ilusão de Esotérica",
        pesos: [1.0, 1.0, 11.0],
        inimigos: &[AGUA, TERRA, FOGO, RAIO, VENTO],
        recado: TROQUE,
        rodadas: 10,
    },
    Regra { titulo: "Ilusão de Ataque Básico", pesos: [11.0, 1.0, 1.0], inimigos: &[TERRA, 0], recado: TROQUE, rodadas: 10 },
    Regra {
        titulo: "PvP (estimativa, contra os times do ranking)",
        pesos: [1.0; 3],
        inimigos: &[0; TAMANHO_DO_TIME],
        recado: "A nota conta dano e vida; as lutas contam também cura, escudo e controle, pelo texto das habilidades.",
        rodadas: 5,
    },
    // O 30101999 de `BattleNpcCFG.xml`: ocupa 3x3 mas é um alvo só, defende igual taijutsu e ninjutsu, não tem fraqueza
    // e é imune a debuffs. A bomba dela é preparada na terceira rodada e cai na quarta.
    Regra {
        titulo: "Raposa de Nove Caudas",
        pesos: [1.0; 3],
        inimigos: &[0],
        recado: "Aplique antes de entrar no evento: ele usa a formação normal. A conta é o dano nas 4 primeiras rodadas, porque na \
            terceira ela prepara a bomba que derruba o time. Quebrar o escudo que ela levanta cancela a bomba: guarde o que puder \
            para essa hora. Controle e debuff não pegam nela.",
        rodadas: 4,
    },
];
/// A ficha da raposa diz que ela é imune a debuffs, e não se flutuar e cair contam: a corrente vale um pouco menos.
const DUVIDA_DA_CORRENTE: f64 = 0.25;

impl Aba {
    /// O número do botão da tela.
    pub fn nova(numero: i32) -> Self {
        match numero {
            1 => Self::Coracao,
            2 => Self::Vontade,
            3 => Self::Pvp,
            4 => Self::Evoluir,
            5 => Self::Apice,
            6 => Self::Padrao,
            7 => Self::Raposa,
            8 => Self::Stack,
            9 => Self::Exame,
            _ => Self::Forca,
        }
    }

    /// Se precisa dos times do ranking.
    pub fn com_ranking(self) -> bool {
        matches!(self, Self::Pvp | Self::Evoluir | Self::Padrao | Self::Stack)
    }

    /// A posição em `REGRAS` e em `Habilidade::rende`.
    fn indice(self) -> usize {
        match self {
            Self::Evoluir | Self::Apice | Self::Padrao | Self::Stack | Self::Exame => Self::Pvp as usize,
            Self::Raposa => REGRAS.len() - 1,
            _ => self as usize,
        }
    }

    fn regra(self) -> &'static Regra {
        &REGRAS[self.indice()]
    }
}

/// Antes destes níveis o jogo não tem táticas nem ajuda ninja.
pub const NIVEL_DAS_TATICAS: u32 = 40;
pub const NIVEL_DA_AJUDA: u32 = 56;
/// Quanto da nota no PvP vem de usar os ninjas mais usados no ranking; o resto é a simulação.
const PESO_DO_RANKING: f64 = 0.7;
/// Quanto soma à nota a força dos ninjas no PvP de todos os servidores. Pesa pouco: quem vence no topo de um servidor
/// novo não é quem vence no dos antigos. Serve para não esquecer um ninja forte que poucos do servidor já têm.
const PESO_DO_MUNDO: f64 = 0.2;
/// Quanto da parte do ranking vem de os ninjas jogarem juntos lá; o resto é o uso de cada um.
const PESO_DAS_DUPLAS: f64 = 0.5;
/// Quanto soma à nota do PvP o ranking concordar com todas as casas. As casas já vêm copiadas de lá: isto favorece os
/// ninjas que o topo põe sempre no mesmo lugar.
const PESO_DA_CASA: f64 = 0.3;
/// O mesmo para os talentos. Pesa mais porque a simulação não vê o controle e a cura que eles trazem.
const PESO_DOS_TALENTOS: f64 = 0.5;
/// Times a mais na conta de cada ninja, sem casa nenhuma, para um time só não decidir.
const DUVIDA: f64 = 2.0;
/// Quantos dos mais usados mostrar.
const MAIS_USADOS: usize = 8;
const TALENTOS_POR_LINHA: usize = 4;
const SUGESTOES: usize = 3;
/// Quantos dos melhores pela nota enfrentam os times do ranking.
const FINALISTAS: usize = 40;
/// Quantos deles ainda trocam ninjas, talentos e ordem contra os times do ranking.
const AJUSTADOS: usize = 8;
/// O mesmo para a força dos ninjas no PvP de todos os servidores.
const MUNDO_NA_FINAL: f64 = 0.2;
/// Quanto soma à força média ser um dos times mais usados com o principal dele: só desempata.
const DA_CLASSE: f64 = 0.25;
/// A busca divide o trabalho; o jogo continua aberto atrás.
const LINHAS_DE_EXECUCAO: usize = 4;
/// A ordem em que as casas agem: elas vão de 0 a 8, por linhas, e a coluna da direita é a da frente.
const ORDEM_DAS_CASAS: [usize; 9] = [2, 5, 8, 1, 4, 7, 0, 3, 6];
/// Buscas começadas em cada ninja.
const PARTIDAS: usize = 3;

const BAIXA: u8 = 1;
const ALTA: u8 = 2;
const QUEDA: u8 = 4;
const REPULSA: u8 = 8;
const ESTADOS: [(u8, &str); 4] =
    [(BAIXA, "Flutuação Baixa"), (ALTA, "Flutuação Alta"), (QUEDA, "Queda"), (REPULSA, "Repulsa")];

fn nome_do_estado(estado: u8) -> &'static str {
    ESTADOS.iter().find(|(bit, _)| estado & bit != 0).map_or("", |(_, nome)| nome)
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Habilidade {
    id: u32,
    nome: String,
    icone: u32,
    /// As escondidas repetem outra que aparece.
    aparece: bool,
    /// 0 é ataque padrão, 1 é perseguição e 2 é esotérica; o resto é passivo.
    tipo: u32,
    taijutsu: bool,
    /// Metade taijutsu e metade ninjutsu: um terço dos golpes do jogo.
    misto: bool,
    causa: u8,
    persegue: u8,
    /// Persegue a partir deste combo; 0 se não for por combo.
    combo_minimo: u32,
    vezes: u32,
    golpes: u32,
    chance: f64,
    recarga: usize,
    /// Rodadas até poder ser usada pela primeira vez.
    entrada: usize,
    /// A esotérica que não é imediata toma o lugar do ataque padrão.
    imediata: bool,
    chakra: i32,
    /// O que o golpe vale em cada aba, com o peso do tipo, as fraquezas e quantos ele acerta.
    rende: [f64; REGRAS.len()],
    /// Quantos inimigos acerta, e o que faz além do dano.
    alvos: usize,
    apoio: duelo::Apoio,
    /// O que a barreira da esotérica dá ao time. Só conta na raposa, como os dois abaixo.
    barreira: Option<Bonus>,
    /// Com a barreira de pé, quem a lançou bate sozinho no começo da vez, e não ao lançar.
    barreira_bate: bool,
    /// Quantos ataques padrão a esotérica dá a mais a quem a solta.
    ataques_a_mais: usize,
}

impl Habilidade {
    /// O que vale para o golpe: o do taijutsu, o do ninjutsu ou, nos mistos, a média dos dois.
    fn do_atributo(&self, taijutsu: f64, ninjutsu: f64) -> f64 {
        match (self.misto, self.taijutsu) {
            (true, _) => (taijutsu + ninjutsu) / 2.0,
            (_, true) => taijutsu,
            _ => ninjutsu,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Ficha {
    nome: String,
    /// Valor inicial e crescimento, para quando o jogo ainda não mandou os atributos.
    ataque: (f64, f64),
    ninjutsu: (f64, f64),
    /// Dois da mesma série não entram juntos.
    serie: u32,
    vida: (f64, f64),
    defesa: (f64, f64),
    /// Contra ninjutsu; é dela que saem os escudos.
    resistencia: (f64, f64),
    /// Vila, clã, sexo e outras marcas; o elemento entra negativo.
    grupos: Vec<i32>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Quando {
    #[default]
    Sempre,
    Rodada,
    Perseguir,
    Atacar,
    Esoterica,
    /// Causar o estado.
    Baixa,
    Alta,
    Queda,
    Repulsa,
}

impl Quando {
    fn causar(estado: u8) -> Option<Self> {
        match estado {
            _ if estado & BAIXA != 0 => Some(Self::Baixa),
            _ if estado & ALTA != 0 => Some(Self::Alta),
            _ if estado & QUEDA != 0 => Some(Self::Queda),
            _ if estado & REPULSA != 0 => Some(Self::Repulsa),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Para {
    #[default]
    Eu,
    Time,
    /// Quem fez o que aciona o bônus.
    Quem,
}

/// O efeito de uma passiva, tirado do texto dela. As porcentagens são inteiras: 30 é +30%.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
struct Bonus {
    /// Vazio é sempre. Com mais de um, todos somam para o mesmo teto.
    quando: Vec<Quando>,
    /// De quem é a ação que aciona: de qualquer um com um destes grupos (vazio, do time todo). Sem isto, só do dono.
    de: Option<Vec<i32>>,
    /// Com `de`: a ação do próprio dono não conta.
    outros: bool,
    /// Vale a partir desta rodada, contada do 0.
    desde: usize,
    para: Para,
    /// Recebe quem tem qualquer um destes; vazio é o time todo.
    grupos: Vec<i32>,
    limite: usize,
    dura: usize,
    max: u32,
    /// O que acumulou acaba com a rodada.
    renova: bool,
    /// Vale uma vez por ninja do time que está em `grupos`.
    por_membro: bool,
    /// O chakra é por ninja que recebe, e não um só para o time.
    cada: bool,
    #[serde(flatten)]
    soma: Soma,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Soma {
    ataque: f64,
    ninjutsu: f64,
    critico: f64,
    combo: f64,
    perseguicao: f64,
    esoterica: f64,
    padrao: f64,
    dano: f64,
    vezes: f64,
    chakra: f64,
}

impl Soma {
    fn somar(&mut self, outra: &Soma, vezes: f64) {
        self.ataque += outra.ataque * vezes;
        self.ninjutsu += outra.ninjutsu * vezes;
        self.critico += outra.critico * vezes;
        self.combo += outra.combo * vezes;
        self.perseguicao += outra.perseguicao * vezes;
        self.esoterica += outra.esoterica * vezes;
        self.padrao += outra.padrao * vezes;
        self.dano += outra.dano * vezes;
        self.vezes += outra.vezes * vezes;
    }
}

/// As passivas de mesmo texto, com os efeitos dele.
#[derive(Deserialize)]
struct Passiva {
    ids: Vec<u32>,
    efeitos: Vec<Bonus>,
}

/// Os efeitos de cada passiva e o número do texto dela.
fn bonus_da(id: u32) -> Option<(usize, &'static [Bonus])> {
    static TABELA: OnceLock<HashMap<u32, (usize, &'static [Bonus])>> = OnceLock::new();
    let tabela = TABELA.get_or_init(|| {
        let passivas: Vec<Passiva> = serde_json::from_str(include_str!("bonus.json")).expect("bonus.json");
        let passivas = Vec::leak(passivas).iter().enumerate();
        passivas.flat_map(|(texto, p)| p.ids.iter().map(move |id| (*id, (texto, &p.efeitos[..])))).collect()
    });
    tabela.get(&id).copied()
}

/// Um ninja da ajuda ninja que aumenta o dano do time, com os efeitos dele em cada nível.
struct Ajuda {
    /// O que o servidor usa.
    numero: u32,
    id: u32,
    nome: String,
    /// Só vale contra quem é imune a debuffs, como o chefe da Força e a raposa.
    so_na_imune: bool,
    niveis: Vec<Vec<Bonus>>,
}

const NIVEIS_DA_AJUDA: usize = 8;
/// Só fala de outra ajuda ninja se ela render ao menos isto a mais.
const VALE_EVOLUIR: f64 = 1.02;

/// Pelo número que o servidor manda, que não é o do ninja: a troca está em `config/ninjaAid/NinjaAidCFG.xml`.
/// Os que não aparecem aqui não aumentam o dano, ou só contra alvos que não são os das abas.
fn ajuda_do(numero: u32) -> Option<&'static Ajuda> {
    ajudas().get(&numero)
}

fn ajudas() -> &'static BTreeMap<u32, Ajuda> {
    #[derive(Deserialize)]
    struct Texto {
        numero: u32,
        id: u32,
        nome: String,
        #[serde(default)]
        so_na_imune: bool,
        /// Como os das passivas, mas com um número por nível.
        efeitos: Vec<serde_json::Map<String, serde_json::Value>>,
    }
    static TABELA: OnceLock<BTreeMap<u32, Ajuda>> = OnceLock::new();
    TABELA.get_or_init(|| {
        let textos: Vec<Texto> = serde_json::from_str(include_str!("ajudas.json")).expect("ajudas.json");
        let no_nivel = |efeito: &serde_json::Map<String, serde_json::Value>, nivel: usize| {
            let mut efeito = efeito.clone();
            for (campo, valor) in &mut efeito {
                if !matches!(&**campo, "quando" | "de" | "grupos")
                    && let Some(do_nivel) = valor.get(nivel)
                {
                    *valor = do_nivel.clone();
                }
            }
            serde_json::from_value(efeito.into()).expect("ajudas.json")
        };
        let ler = |texto: Texto| {
            let niveis = (0..NIVEIS_DA_AJUDA).map(|nivel| texto.efeitos.iter().map(|e| no_nivel(e, nivel)).collect());
            (texto.numero, Ajuda { numero: texto.numero, id: texto.id, niveis: niveis.collect(), nome: texto.nome, so_na_imune: texto.so_na_imune })
        };
        textos.into_iter().map(ler).collect()
    })
}

#[derive(Default)]
pub struct Fichas {
    habilidades: HashMap<u32, Habilidade>,
    dos_ninjas: HashMap<u32, Vec<u32>>,
    ninjas: HashMap<u32, Ficha>,
    /// Cinco linhas de quatro: esotérica, ataque padrão e três de habilidades.
    talentos: HashMap<u32, Vec<Vec<u32>>>,
    /// De onde vem cada ninja; vazio fora da aba Evoluir.
    origens: HashMap<u32, evoluir::Origem>,
    /// Só na aba Evoluir, e só se os arquivos vieram.
    pub pacotes: Option<pacotes::Catalogo>,
    /// Só na aba Stack, e só se os arquivos vieram.
    pub custos: Option<alocar::Tabelas>,
}

type Linha = HashMap<String, Vec<String>>;

fn desfazer(texto: &str) -> String {
    let texto = texto.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"");
    texto.replace("&apos;", "'").replace("&amp;", "&")
}

/// Lê as `<row>` aos poucos: abertos, os arquivos passam de 30 MB.
fn linhas(fechado: &[u8], mut cada: impl FnMut(&Linha)) -> Result<(), String> {
    let aberto = flate2::read::ZlibDecoder::new(fechado).take(256 << 20);
    let mut linha = Linha::new();
    for texto in BufReader::new(aberto).split(b'\n') {
        let texto = texto.map_err(|_| "As fichas do jogo estão danificadas.")?;
        let texto = String::from_utf8_lossy(&texto);
        let texto = texto.trim();
        if texto == "<row>" {
            linha.clear();
        } else if texto == "</row>" {
            cada(&linha);
        } else if let Some((nome, resto)) = texto.strip_prefix('<').and_then(|t| t.split_once('>'))
            && let Some((valor, _)) = resto.rsplit_once("</")
        {
            linha.entry(nome.to_owned()).or_default().push(desfazer(valor));
        }
    }
    Ok(())
}

fn um<'a>(linha: &'a Linha, campo: &str) -> &'a str {
    linha.get(campo).and_then(|valores| valores.first()).map_or("", String::as_str)
}

fn numero<T: std::str::FromStr + Default>(linha: &Linha, campo: &str) -> T {
    um(linha, campo).parse().unwrap_or_default()
}

fn numeros(linha: &Linha, campo: &str) -> Vec<u32> {
    linha.get(campo).into_iter().flatten().filter_map(|valor| valor.parse().ok()).collect()
}

/// O texto sem as marcas de cor.
fn limpo(texto: &str) -> String {
    let texto = texto.replace("<![CDATA[", "").replace("]]>", "");
    let mut dentro = false;
    let texto = texto.chars().filter(|c| match c {
        '<' => {
            dentro = true;
            false
        }
        '>' => !std::mem::take(&mut dentro),
        _ => !dentro,
    });
    texto.collect::<String>().to_lowercase()
}

/// Quantos golpes a habilidade soma ao combo: "causa 4 combo", mas não "com pelo menos 30 combo".
fn golpes(descricao: &str) -> u32 {
    let mut maior = 1;
    for (posicao, _) in descricao.match_indices("combo") {
        let antes = descricao[..posicao].trim_end();
        let antes = antes.strip_suffix(" de").unwrap_or(antes);
        let resto = antes.trim_end_matches(|c: char| c.is_ascii_digit());
        let condicao = resto.trim_end();
        if !condicao.ends_with("menos") && !condicao.ends_with("mínimo") {
            maior = maior.max(antes[resto.len()..].parse().unwrap_or(1));
        }
    }
    maior.min(20)
}

/// Se o golpe machuca: há ataques e esotéricas que só curam, protegem, chamam clones ou dão bônus.
fn machuca(descricao: &str) -> bool {
    const DANO: [&str; 8] =
        ["dano", "danific", "danifiq", "damage", "ataca", "attacks ", "golpeia", "ataques de unidades"];
    /// Falam de dano, mas de quem se defende ou de outro golpe.
    const DE_OUTRO: [&str; 17] = [
        "dano recebido", "danos recebidos", "dano sofrido", "danos sofridos", "redução de dano", "dano que recebe",
        "reduz o dano", "aumenta o dano", "aumento de dano", "damage taken", "damage received",
        "que causa danos", "que causam danos", "puro danos", "não atacará", "não atacarão", "lhes atacar",
    ];
    let mut texto = descricao.to_owned();
    DE_OUTRO.iter().for_each(|trecho| texto = texto.replace(trecho, ""));
    let soma_combo = texto.match_indices(" combo").any(|(i, _)| texto[..i].ends_with(|c: char| c.is_ascii_digit()));
    // Quem começa curando só bate se o texto citar o adversário.
    if texto.starts_with("cura") && !["oponente", "adversári", "inimig"].iter().any(|trecho| texto.contains(trecho)) {
        return false;
    }
    let ataque = texto.trim_start().starts_with("ataque");
    descricao.is_empty() || ataque || soma_combo || DANO.iter().any(|trecho| texto.contains(trecho))
}

/// Quantos inimigos o golpe acerta, no máximo: "até 3 unidades", "todas as unidades na formação do oponente".
fn alvos(descricao: &str) -> usize {
    const NO_CAMPO: usize = 9;
    const NA_LINHA: usize = 3;
    const GENTE: [&str; 7] = ["unidade", "inimig", "oponente", "adversári", "ninja", "unit", "alvo"];
    let mut maior = 1;
    for frase in descricao.split(". ") {
        let do_time = ["cura", "escudo", "sua equipe", "sua equipa", "sua formação", "aliad", "your lineup"];
        let do_outro = ["oponente", "adversári", "inimig", "opponent", "enem"];
        let deles = do_outro.iter().any(|trecho| frase.contains(trecho));
        if !deles && do_time.iter().any(|trecho| frase.contains(trecho)) {
            continue;
        }
        let palavras: Vec<_> = frase.split_whitespace().collect();
        for (i, palavra) in palavras.iter().enumerate() {
            let gente = |passo: usize| palavras.get(i + passo).is_some_and(|p| GENTE.iter().any(|g| p.starts_with(g)));
            // "3-5 unidades" acerta até 5.
            let numero = palavra.rsplit('-').next().and_then(|numero| numero.parse().ok());
            let antes = ["até", "to", "ataca", "atacam", "ataque", "ataques", "em", "máximo"];
            let numero = numero.filter(|_| i > 0 && antes.contains(&palavras[i - 1]));
            let quantos = match *palavra {
                "todas" | "todos" if gente(1) || gente(2) => NO_CAMPO,
                "all" if gente(1) || gente(2) => NO_CAMPO,
                "toda" if frase.contains("toda a formação") || frase.contains("toda a equipe do oponente") => NO_CAMPO,
                "linha" | "row" | "coluna" if !frase.contains("primeira linha") => NA_LINHA,
                _ => numero.filter(|_| gente(1) || gente(2)).unwrap_or(1),
            };
            maior = maior.max(quantos);
        }
        // Se o texto diz o número, ele vale mais que o tamanho da linha.
        let dito = palavras.windows(3).find(|p| p[0] == "até" && p[2].starts_with("unidade")).and_then(|p| p[1].parse().ok());
        if let Some(dito) = dito {
            return dito;
        }
    }
    maior
}

/// O que a barreira dá ao time: "aumenta em 40% os atributos ataque e ninjutsu das unidades de vento". Vale até ser
/// lançada de novo: dura três rodadas, e a recarga também é de três.
fn ler_barreira(descricao: &str) -> Option<Bonus> {
    const QUEM: [(&str, i32); 9] = [
        ("água", -1), ("fogo", -2), ("fire", -2), ("vento", -3), ("relâmpago", -4), ("lightning", -4), ("terra", -5), ("earth", -5),
        ("konoha", 1),
    ];
    let frase = descricao.split(". ").find(|f| f.contains("aument") && f.contains("ataque e") && f.contains("ninjutsu") && f.contains('%'))?;
    let antes = frase[..frase.find('%')?].trim_end();
    let quanto = antes.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    let mut grupos: Vec<i32> = QUEM.iter().filter(|(nome, _)| frase.contains(nome)).map(|(_, grupo)| *grupo).collect();
    grupos.dedup();
    if !descricao.contains("barreira") || grupos.is_empty() {
        return None;
    }
    let soma = Soma { ataque: quanto, ninjutsu: quanto, ..Soma::default() };
    Some(Bonus { quando: vec![Quando::Esoterica], para: Para::Time, grupos, max: 1, soma, ..Bonus::default() })
}

/// "recebe 2 ataques extra padrão".
fn ataques_a_mais(descricao: &str) -> usize {
    let palavras: Vec<_> = descricao.split_whitespace().collect();
    let achado = palavras.windows(4).find(|p| {
        matches!(p[0], "recebe" | "receives") && (p[2].starts_with("ataque") && p[3].starts_with("extra") || p[2] == "extra" && p[3] == "standard")
    });
    achado.and_then(|p| p[1].parse().ok()).unwrap_or(0)
}

fn ler_habilidade(linha: &Linha) -> Habilidade {
    let descricao = limpo(um(linha, "desc"));
    let tipo: u32 = numero(linha, "type");
    let causas = numeros(linha, "exStates");
    let perseguidos = numeros(linha, "beHitState1");
    // As duas listas usam números diferentes para os mesmos estados.
    let somar = |valores: &[u32], tabela: [(u32, u8); 4]| {
        tabela.iter().filter(|(numero, _)| valores.contains(numero)).fold(0, |soma, (_, bit)| soma | bit)
    };
    let por_combo = perseguidos.contains(&4);
    let elementos = numeros(linha, "ninJutsuTypeList");
    let naturezas = numeros(linha, "type1");
    let quantos = alvos(&descricao);
    let apoio = duelo::ler_apoio(&descricao);
    // As perseguições sempre machucam.
    let machuca = tipo == 1 || machuca(&descricao);
    let mut rende = REGRAS.each_ref().map(|regra| {
        let Some(peso) = regra.pesos.get(tipo as usize).filter(|_| machuca) else {
            return 0.0;
        };
        let fracos = regra.inimigos.iter().map(|fraqueza| elementos.iter().filter(|elemento| *elemento == fraqueza).count());
        let fracos = fracos.sum::<usize>() as f64 / (elementos.len().max(1) * regra.inimigos.len()) as f64;
        peso * (1.0 + DANO_NA_FRAQUEZA * fracos) * quantos.min(regra.inimigos.len()) as f64
    });
    // Há passivas que batem sozinhas em toda rodada.
    if tipo > 2 {
        for aba in [Aba::Pvp, Aba::Raposa] {
            rende[aba.indice()] = apoio.golpe * quantos.min(aba.regra().inimigos.len()) as f64;
        }
    }
    let barreira = ler_barreira(&descricao).filter(|_| tipo == 2);
    Habilidade {
        id: numero(linha, "id"),
        nome: um(linha, "name").to_owned(),
        icone: numero(linha, "iconId"),
        aparece: um(linha, "showIcon") == "1",
        tipo,
        taijutsu: naturezas.contains(&0),
        misto: naturezas.contains(&0) && naturezas.contains(&1),
        causa: somar(&causas, [(1, BAIXA), (2, ALTA), (3, QUEDA), (4, REPULSA)]),
        persegue: somar(&perseguidos, [(2, BAIXA), (3, ALTA), (1, QUEDA), (7, REPULSA)]),
        combo_minimo: if por_combo { numero::<u32>(linha, "beHitState1Param").max(1) } else { 0 },
        vezes: numero::<u32>(linha, "beHitState1Count").clamp(1, 10),
        golpes: golpes(&descricao),
        chance: match () {
            _ if descricao.contains("grande chance") || descricao.contains("alta chance") => 0.75,
            _ if descricao.contains("chance") => 0.5,
            _ => 1.0,
        },
        recarga: numero(linha, "cd"),
        entrada: numero(linha, "enterCd"),
        imediata: um(linha, "isImmediately") == "1",
        chakra: numero(linha, "mp"),
        rende,
        alvos: quantos,
        apoio,
        barreira_bate: barreira.is_some() && descricao.contains("antes da primeira a"),
        barreira,
        ataques_a_mais: if tipo == 2 { ataques_a_mais(&descricao) } else { 0 },
    }
}

/// As habilidades de um ninja. Dos três golpes do ataque padrão, é o último que causa o estado.
fn do_ninja(linha: &Linha) -> Vec<u32> {
    let mut todas = numeros(linha, "specials");
    todas.extend(numeros(linha, "normals").last());
    todas.extend(numeros(linha, "skills"));
    todas
}

/// Os personagens principais têm uma ficha por visual: todas valem a primeira.
pub fn principal(id: u32) -> Option<u32> {
    let base = id / 100 * 100 + 1;
    (10_000_101..=10_000_501).contains(&base).then_some(base)
}

impl Fichas {
    pub fn ler(arquivos: [&[u8]; 4]) -> Result<Self, String> {
        let [habilidades, dos_ninjas, ninjas, talentos] = arquivos;
        let mut fichas = Self::default();
        linhas(habilidades, |linha| {
            fichas.habilidades.insert(numero(linha, "id"), ler_habilidade(linha));
        })?;
        linhas(dos_ninjas, |linha| {
            fichas.dos_ninjas.insert(numero(linha, "id"), do_ninja(linha));
        })?;
        linhas(ninjas, |linha| {
            let nome = [um(linha, "name"), um(linha, "title")].join(" ").trim().to_owned();
            let atributo = |inicio, crescimento| (numero(linha, inicio), numero(linha, crescimento));
            let ficha = Ficha {
                nome,
                ataque: atributo("baseBodyAttack", "growthBodyAttack"),
                ninjutsu: atributo("baseNinjaAttack", "growthNinjaAttack"),
                vida: atributo("baseLife", "growthLife"),
                defesa: atributo("baseBodyDefense", "growthBodyDefense"),
                resistencia: atributo("baseNinjaDefense", "growthNinjaDefense"),
                serie: numero(linha, "ninjaSeries"),
                grupos: numeros(linha, "showPropertys")
                    .into_iter()
                    .map(|grupo| grupo as i32)
                    .chain(Some(-numero::<i32>(linha, "property")).filter(|elemento| *elemento < 0))
                    .collect(),
            };
            fichas.ninjas.insert(numero(linha, "id"), ficha);
        })?;
        linhas(talentos, |linha| {
            let campos = ["specialSkill", "normalSkill", "skill"];
            let todos: Vec<_> = campos.iter().flat_map(|campo| numeros(linha, campo)).collect();
            let linhas = todos.chunks(TALENTOS_POR_LINHA).map(<[_]>::to_vec).collect();
            fichas.talentos.insert(numero(linha, "ninjaId"), linhas);
        })?;
        let vazio = fichas.habilidades.is_empty() || fichas.dos_ninjas.is_empty() || fichas.talentos.is_empty();
        if vazio || fichas.ninjas.is_empty() { Err("As fichas do jogo mudaram de formato.".into()) } else { Ok(fichas) }
    }
}

/// O que o jogo sabe de um ninja do jogador.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ninja {
    pub id: u32,
    pub nivel: u32,
    pub ataque: Option<f64>,
    pub ninjutsu: Option<f64>,
    pub vida: Option<f64>,
    /// Corta o taijutsu que recebe.
    #[serde(default)]
    pub defesa: Option<f64>,
    /// Corta o ninjutsu que recebe.
    #[serde(default)]
    pub resistencia: Option<f64>,
    /// Quem tem mais age antes do adversário que está na mesma vez.
    #[serde(default)]
    pub iniciativa: Option<f64>,
    /// As habilidades depois do segundo despertar, que substituem as da ficha.
    pub despertas: Vec<u32>,
    /// As habilidades da carta de assistência, que substituem as da ficha de quem não despertou.
    pub assistencia: Vec<u32>,
}

impl Ninja {
    /// Os números na ordem de `DADOS_DO_NINJA`, em jogo.rs.
    pub fn do_jogo(dados: &[Vec<f64>]) -> Option<Self> {
        let [id, nivel, ataque, ninjutsu, vida, despertas, assistencia, defesa, resistencia, iniciativa] = dados else {
            return None;
        };
        // Sem os detalhes, o jogo deixa o atributo vazio ou zerado.
        let atributo = |valor: &[f64]| valor.first().copied().filter(|valor| *valor > 0.0);
        let ids = |valores: &[f64]| valores.iter().map(|id| *id as u32).filter(|id| *id > 0).collect();
        Some(Self {
            id: *id.first()? as u32,
            nivel: nivel.first().map_or(1, |nivel| *nivel as u32),
            ataque: atributo(ataque),
            ninjutsu: atributo(ninjutsu),
            vida: atributo(vida),
            defesa: atributo(defesa),
            resistencia: atributo(resistencia),
            iniciativa: atributo(iniciativa),
            despertas: ids(despertas),
            assistencia: ids(assistencia),
        })
    }

    /// O mesmo ninja no `nivel`, com os atributos que a ficha dele daria.
    fn sem_atributos(&self, nivel: u32) -> Self {
        let limpo = Self { nivel, ataque: None, ninjutsu: None, vida: None, ..self.clone() };
        Self { defesa: None, resistencia: None, iniciativa: None, ..limpo }
    }
}

/// Os talentos que o jogador já liberou, por linha, e a invocação, que persegue com o principal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talentos {
    pub linhas: Vec<Vec<u32>>,
    pub invocacao: Option<u32>,
}

impl Talentos {
    /// Os números na ordem de `DADOS_DOS_TALENTOS`, em jogo.rs. Nada se o servidor ainda não os mandou.
    pub fn do_jogo(dados: &[Vec<f64>], nivel: u32) -> Option<Self> {
        let [especiais, nivel_especiais, normais, nivel_normais, outras, nivel_outras, invocacao] = dados else {
            return None;
        };
        let ids = [&especiais[..], normais, outras].concat();
        let niveis = [&nivel_especiais[..], nivel_normais, nivel_outras].concat();
        if (especiais.len(), normais.len(), outras.len()) != (4, 4, 12) || niveis.len() != ids.len() {
            return None;
        }
        // O servidor manda 0 no lugar do talento que não oferece.
        let liberado = |(id, minimo): (&f64, &f64)| (*id > 0.0 && f64::from(nivel) >= *minimo).then_some(*id as u32);
        let linhas = ids.chunks(TALENTOS_POR_LINHA).zip(niveis.chunks(TALENTOS_POR_LINHA));
        let linhas: Vec<Vec<u32>> = linhas.map(|(ids, niveis)| ids.iter().zip(niveis).filter_map(liberado).collect()).collect();
        let invocacao = invocacao.first().map(|id| *id as u32).filter(|id| *id > 0);
        linhas.iter().any(|linha| !linha.is_empty()).then_some(Self { linhas, invocacao })
    }
}

/// Uma tática do jogador e o que ela soma a quem fica em cada casa.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tatica {
    pub nome: String,
    nivel: usize,
    casas: [Aumento; 9],
}

/// Pontos e porcentagem de um atributo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Aumento {
    ataque: (f64, f64),
    ninjutsu: (f64, f64),
    vida: (f64, f64),
    /// Estes dois só aparecem na tela: as lutas simuladas não contam.
    defesa: (f64, f64),
    resistencia: (f64, f64),
}

/// O que cada casa soma do nível 1 ao 12, igual em todas as táticas: elas só mudam as casas e os atributos.
const PONTOS_DA_TATICA: [f64; 12] = [40.0, 140.0, 250.0, 375.0, 510.0, 660.0, 920.0, 1270.0, 1670.0, 2135.0, 2678.0, 3338.0];
const VIDA_DA_TATICA: [f64; 12] = [80.0, 280.0, 500.0, 750.0, 1020.0, 1320.0, 1840.0, 2540.0, 3340.0, 4270.0, 5356.0, 6676.0];

impl Aumento {
    fn texto(&self) -> String {
        let partes = [("ataque", self.ataque), ("ninjutsu", self.ninjutsu), ("vida", self.vida), ("defesa", self.defesa), ("resistência", self.resistencia)].into_iter().flat_map(|(nome, (pontos, porcentagem))| {
            let pontos = (pontos > 0.0).then(|| format!("+{pontos} {nome}"));
            pontos.into_iter().chain((porcentagem > 0.0).then(|| format!("+{porcentagem}% {nome}")))
        });
        partes.collect::<Vec<_>>().join(" ")
    }
}

impl Tatica {
    /// Os números na ordem de `DADOS_DA_TATICA`, em jogo.rs. Nada se ela ainda não foi aprendida.
    pub fn do_jogo(nome: String, dados: &[Vec<f64>]) -> Option<Self> {
        const VIDA: f64 = 1.0;
        const ATAQUE: f64 = 2.0;
        const DEFESA: f64 = 3.0;
        const NINJUTSU: f64 = 4.0;
        const RESISTENCIA: f64 = 5.0;
        let [nivel, tipos, pontos, porcentagens] = dados else {
            return None;
        };
        let nivel = *nivel.first()?;
        if nivel < 1.0 || [tipos, pontos, porcentagens].iter().any(|lista| lista.len() != 9) {
            return None;
        }
        let casas = std::array::from_fn(|i| {
            let mut aumento = Aumento::default();
            match tipos[i] {
                VIDA => aumento.vida = (pontos[i], porcentagens[i]),
                ATAQUE => aumento.ataque = (pontos[i], porcentagens[i]),
                NINJUTSU => aumento.ninjutsu = (pontos[i], porcentagens[i]),
                DEFESA => aumento.defesa = (pontos[i], porcentagens[i]),
                RESISTENCIA => aumento.resistencia = (pontos[i], porcentagens[i]),
                _ => {}
            }
            aumento
        });
        Some(Self { nome, nivel: nivel as usize, casas })
    }

    /// Para o relatório.
    pub fn resumo(&self) -> String {
        format!("{} {}", self.nome, self.nivel)
    }

    /// A mesma tática em outro nível.
    fn no_nivel(&self, nivel: usize) -> Self {
        let i = nivel.clamp(1, PONTOS_DA_TATICA.len()) - 1;
        let trocar = |(pontos, porcentagem): (f64, f64), novo: f64| (if pontos > 0.0 { novo } else { 0.0 }, porcentagem);
        let casas = self.casas.map(|casa| Aumento {
            ataque: trocar(casa.ataque, PONTOS_DA_TATICA[i]),
            ninjutsu: trocar(casa.ninjutsu, PONTOS_DA_TATICA[i]),
            vida: trocar(casa.vida, VIDA_DA_TATICA[i]),
            // As lutas não contam estes, e quem mostra as casas usa a tática como ela é.
            defesa: casa.defesa,
            resistencia: casa.resistencia,
        });
        Self { nome: self.nome.clone(), nivel, casas }
    }

    /// O que ela soma, no total, a quem está nessas casas.
    fn no_time(&self, casas: &[usize]) -> String {
        let atributos: [(&str, fn(&Aumento) -> (f64, f64)); 5] =
            [("ataque", |a| a.ataque), ("ninjutsu", |a| a.ninjutsu), ("vida", |a| a.vida), ("defesa", |a| a.defesa), ("resistência", |a| a.resistencia)];
        let partes = atributos.iter().flat_map(|(nome, qual)| {
            let aumentos = || casas.iter().map(|&casa| qual(&self.casas[casa]));
            let (pontos, porcentagem) = aumentos().fold((0.0, 0.0), |(a, b), (c, d)| (a + c, b + d));
            let quantos = aumentos().filter(|(pontos, porcentagem)| *pontos > 0.0 || *porcentagem > 0.0).count();
            let pontos = (pontos > 0.0).then(|| if quantos == 1 { format!("+{pontos} de {nome} em 1 casa") } else { format!("+{pontos} de {nome} somando {quantos} casas") });
            let porcentagem = (porcentagem > 0.0).then(|| format!("+{:.0}% de {nome}, em média, em {quantos} casas", porcentagem / quantos as f64));
            pontos.into_iter().chain(porcentagem)
        });
        partes.collect::<Vec<_>>().join("; ")
    }
}

/// O time de um jogador do ranking.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TimeDoRanking {
    /// Sem o personagem principal, e a casa de cada um, se veio.
    pub ninjas: Vec<(u32, Option<usize>)>,
    /// A classe do principal, como em `principal`, e a casa dele, se veio.
    pub principal: Option<(u32, Option<usize>)>,
    /// Os talentos que o principal usa, com a invocação.
    pub talentos: Vec<u32>,
    /// Qual das formações do jogador o servidor mostrou: 0 é a normal, e a Batalha de Ranking tem três próprias.
    pub formacao: u32,
    /// A posição no ranking, a partir de 1; 0 se não veio.
    #[serde(default)]
    pub posicao: u32,
    /// O que o servidor mandou de cada ninja do jogador, até dos que estão fora do time.
    #[serde(default)]
    pub fichas: Vec<Ninja>,
    /// A posição no geral, por poder, se é um dos que estão logo acima do jogador; 0 se não é. Só estes trazem as peças.
    #[serde(default)]
    pub no_geral: u32,
    #[serde(default)]
    pub pecas: Vec<alocar::extras::Peca>,
}

impl TimeDoRanking {
    /// Quanto conta para o que o topo usa: mais abaixo, um ninja se repete por ser fácil de conseguir.
    fn peso(&self) -> usize {
        match self.posicao {
            1..=10 => 3,
            11..=25 => 2,
            _ => 1,
        }
    }

    fn tem(&self, id: u32) -> bool {
        self.ninjas.iter().any(|(outro, _)| *outro == id)
    }

    /// Onde está este ninja. O principal só vale se for da mesma classe.
    fn casa(&self, id: u32) -> Option<usize> {
        match principal(id) {
            Some(classe) => self.principal.filter(|(outra, _)| *outra == classe)?.1,
            None => self.ninjas.iter().find(|(outro, _)| *outro == id)?.1,
        }
    }
}

/// O que o jogo já mandou do jogador, e `None` no que falta.
#[derive(Clone, Debug, Default)]
pub struct Conta {
    pub ninjas: Vec<Ninja>,
    /// Os que o jogador tem na formação normal, sem o principal. Vazio se o jogo ainda não disse.
    pub formacao: Vec<u32>,
    pub talentos: Option<Talentos>,
    pub taticas: Option<Vec<Tatica>>,
    /// Os números da ajuda ninja liberados e o nível de cada um.
    pub ajudas: Option<Vec<(u32, u32)>>,
    pub ranking: Option<Vec<TimeDoRanking>>,
    /// Só é pedida para as abas Evoluir e Stack.
    pub bolsa: Option<pacotes::Bolsa>,
    /// Só usados na aba Stack.
    pub recursos: alocar::Recursos,
    /// Os números das invocações que ele tem. Só na aba Evoluir.
    pub invocacoes: Option<Vec<u32>>,
    /// Os ninjas que o Teste do Ápice empresta e o preço de cada um em fichas.
    pub apice: Option<Vec<(Ninja, u32)>>,
    /// A patente escolhida no Teste do Ápice, de 0 (Genin) a 5 (Sábio); no Teste Shinobi, o andar que o jogador disse, ou 0.
    pub patente: usize,
    /// O andar do Teste Shinobi.
    pub exame: Option<exame::Andar>,
    /// As lutas dele no PvP e no Teste do Ápice.
    pub registro: Registro,
    /// No meio de uma luta o app não pede nada ao servidor.
    pub em_luta: bool,
}

/// O nível de cada talento quando o jogo ainda não mandou os do jogador.
fn nivel_do_talento(linha: usize, coluna: usize) -> u32 {
    let nivel = match linha {
        0 => [1, 25, 45, 55][coluna],
        1 => [1, 35, 50, 55][coluna],
        2 => 5,
        3 => 15,
        _ => 55,
    };
    if coluna == TALENTOS_POR_LINHA - 1 { nivel.max(55) } else { nivel }
}

#[derive(Clone)]
struct Unidade<'a> {
    id: u32,
    nome: &'a str,
    /// O nome sem a versão: "Itachi Uchiha [Susanoo]" é Itachi Uchiha.
    pessoa: &'a str,
    serie: u32,
    grupos: &'a [i32],
    ataque: f64,
    ninjutsu: f64,
    vida: f64,
    defesa: f64,
    resistencia: f64,
    /// Nada se o servidor não mandou: a ficha não diz.
    iniciativa: Option<f64>,
    habilidades: Vec<&'a Habilidade>,
}

/// O que o jogo já mandou, dividido pela estimativa, para os que ele não mandou ficarem na mesma escala.
#[derive(Clone, Copy)]
struct Escala {
    ataque: f64,
    ninjutsu: f64,
    vida: f64,
    defesa: f64,
    resistencia: f64,
}

impl Escala {
    fn nova(fichas: &Fichas, ninjas: &[Ninja]) -> Self {
        let medir = |real: fn(&Ninja) -> Option<f64>, da_ficha: fn(&Ficha) -> (f64, f64)| {
            let razoes = ninjas.iter().filter_map(|ninja| {
                let estimado = estimar(da_ficha(fichas.ninjas.get(&ninja.id)?), ninja.nivel);
                Some(real(ninja)? / estimado).filter(|razao| razao.is_finite())
            });
            let mut razoes: Vec<_> = razoes.collect();
            razoes.sort_by(f64::total_cmp);
            razoes.get(razoes.len() / 2).copied()
        };
        let vida = medir(|n| n.vida, |f| f.vida).unwrap_or(1.0);
        Self {
            ataque: medir(|n| n.ataque, |f| f.ataque).unwrap_or(1.0),
            ninjutsu: medir(|n| n.ninjutsu, |f| f.ninjutsu).unwrap_or(1.0),
            vida,
            // Se só faltam estas, supõe que cresceram tanto quanto a vida.
            defesa: medir(|n| n.defesa, |f| f.defesa).unwrap_or(vida),
            resistencia: medir(|n| n.resistencia, |f| f.resistencia).unwrap_or(vida),
        }
    }
}

fn estimar((inicio, crescimento): (f64, f64), nivel: u32) -> f64 {
    inicio + crescimento * f64::from(nivel) / 100.0
}

/// 0 ataque padrão, 1 perseguição, 2 esotérica e 3 passiva.
fn classe(habilidade: &Habilidade) -> u32 {
    habilidade.tipo.min(3)
}

impl<'a> Unidade<'a> {
    fn nova(fichas: &'a Fichas, ninja: &Ninja, escala: Escala) -> Option<Self> {
        let ficha = fichas.ninjas.get(&ninja.id)?;
        let achar = |ids: &[u32]| -> Vec<&'a Habilidade> { ids.iter().filter_map(|id| fichas.habilidades.get(id)).collect() };
        let habilidades = if principal(ninja.id).is_some() {
            Vec::new()
        } else {
            let mut da_ficha = achar(fichas.dos_ninjas.get(&ninja.id)?);
            let mut despertas = achar(&ninja.despertas);
            // A carta às vezes só diz "usa um destes ao acaso": quantos ele acerta está nas escondidas de mesmo nome.
            let escondidas: Vec<_> = despertas.iter().copied().filter(|h| !h.aparece).collect();
            despertas.retain(|h| h.aparece);
            for desperta in &mut despertas {
                let mesma = escondidas.iter().filter(|h| h.tipo == desperta.tipo && h.nome == desperta.nome && h.alvos > desperta.alvos);
                *desperta = mesma.max_by_key(|h| h.alvos).unwrap_or(desperta);
            }
            if despertas.is_empty() {
                // A esotérica e o ataque trocam de lugar com os da carta; as outras entram na ordem.
                let mut resto = 0;
                for nova in achar(&ninja.assistencia) {
                    let lugar = match classe(nova) {
                        tipo @ (0 | 2) => da_ficha.iter().position(|h| h.tipo == tipo),
                        _ => {
                            let outras = da_ficha.iter().enumerate().filter(|(_, h)| !matches!(h.tipo, 0 | 2));
                            resto += 1;
                            outras.map(|(i, _)| i).nth(resto - 1)
                        }
                    };
                    match lugar {
                        Some(lugar) => da_ficha[lugar] = nova,
                        None => da_ficha.push(nova),
                    }
                }
            } else {
                da_ficha.retain(|h| !despertas.iter().any(|nova| classe(nova) == classe(h)));
                da_ficha.splice(0..0, despertas);
            }
            da_ficha
        };
        let vida = ninja.vida.unwrap_or_else(|| estimar(ficha.vida, ninja.nivel) * escala.vida);
        // Quem tem a vida e não a defesa cresceu nas duas por igual.
        let cresceu = ninja.vida.map(|vida| vida / estimar(ficha.vida, ninja.nivel)).filter(|vezes| vezes.is_finite());
        let supor = |da_ficha, escala| estimar(da_ficha, ninja.nivel) * cresceu.unwrap_or(escala);
        Some(Self {
            id: ninja.id,
            nome: &ficha.nome,
            pessoa: ficha.nome.split(['[', '【']).next().unwrap_or_default().trim(),
            serie: ficha.serie,
            grupos: &ficha.grupos,
            ataque: ninja.ataque.unwrap_or_else(|| estimar(ficha.ataque, ninja.nivel) * escala.ataque),
            ninjutsu: ninja.ninjutsu.unwrap_or_else(|| estimar(ficha.ninjutsu, ninja.nivel) * escala.ninjutsu),
            vida,
            defesa: ninja.defesa.unwrap_or_else(|| supor(ficha.defesa, escala.defesa)),
            resistencia: ninja.resistencia.unwrap_or_else(|| supor(ficha.resistencia, escala.resistencia)),
            iniciativa: ninja.iniciativa,
            habilidades,
        })
    }

    fn atributo(&self, habilidade: &Habilidade) -> f64 {
        habilidade.do_atributo(self.ataque, self.ninjutsu)
    }

    /// O dano por ponto do atributo.
    fn forca(habilidade: &Habilidade, soma: &Soma, aba: Aba) -> f64 {
        let aumento = habilidade.do_atributo(soma.ataque, soma.ninjutsu);
        let do_tipo = match habilidade.tipo {
            1 => soma.perseguicao,
            2 => soma.esoterica,
            0 => soma.padrao,
            _ => 0.0,
        };
        // O crítico dá metade do dano a mais.
        let aumentos = (1.0 + aumento / 100.0) * (1.0 + (do_tipo + soma.dano) / 100.0) * (1.0 + soma.critico.min(100.0) / 200.0);
        aumentos * habilidade.rende[aba.indice()]
    }

    /// Começa ou continua alguma corrente, ou ajuda quem está nela.
    fn serve(&self) -> bool {
        self.habilidades.iter().any(|h| match h.tipo {
            0 | 2 => h.causa != 0,
            1 => true,
            _ => bonus_da(h.id).is_some_and(|(_, efeitos)| efeitos.iter().any(|b| b.para != Para::Eu || b.soma.chakra > 0.0)),
        })
    }

    fn mesma_pessoa(&self, outra: &Self) -> bool {
        if self.serie != 0 && outra.serie != 0 { self.serie == outra.serie } else { self.pessoa == outra.pessoa }
    }

    fn tem(&self, grupos: &[i32]) -> bool {
        grupos.is_empty() || grupos.iter().any(|grupo| self.grupos.contains(grupo))
    }
}

/// Quem joga em cada posição, na ordem, e o talento de cada linha.
#[derive(Clone, Debug, PartialEq)]
struct Time {
    ordem: [usize; TAMANHO_DO_TIME],
    talentos: Vec<usize>,
    /// Qual da lista de `Busca`.
    ajuda: Option<usize>,
    /// Quem solta a esotérica; os outros guardam o chakra do time.
    esotericas: [bool; TAMANHO_DO_TIME],
    /// A escolhida, onde todas estão liberadas; sem ela vale a equipada.
    invocacao: Option<u32>,
}

/// Um bônus na luta: de quem é, quem recebe e quantas vezes já valeu.
struct Ativo<'a> {
    bonus: &'a Bonus,
    aciona: [bool; TAMANHO_DO_TIME],
    recebe: [bool; TAMANHO_DO_TIME],
    vezes: f64,
    acumulos: u32,
}

struct Luta<'a> {
    aba: Aba,
    unidades: [&'a Unidade<'a>; TAMANHO_DO_TIME],
    habilidades: Vec<Vec<&'a Habilidade>>,
    usos: Vec<Vec<u32>>,
    ativos: Vec<Ativo<'a>>,
    somas: [Soma; TAMANHO_DO_TIME],
    chakra: i32,
    resultado: Resultado,
    esotericas: [bool; TAMANHO_DO_TIME],
    /// A rodada em que a esotérica de cada um pode sair.
    prontas: [usize; TAMANHO_DO_TIME],
    /// Quanto da ação de cada um acontece: 0 é quem caiu, e entre 0 e 1 quem pode estar travado.
    inteiro: [f64; TAMANHO_DO_TIME],
    /// Quanto o ataque e o ninjutsu de cada um aumentam por estar com escudo.
    reforco: [f64; TAMANHO_DO_TIME],
    /// Que parte dos adversários de pé corta a corrente, no duelo e na raposa.
    blindados: f64,
    /// O que cada golpe fez, quando há um adversário para sofrer.
    golpes: Option<Vec<duelo::Golpe>>,
}

struct Passo {
    quem: usize,
    habilidade: usize,
    estado: u8,
    combo: u32,
}

#[derive(Default)]
struct Resultado {
    dano: f64,
    /// O dano de ataque padrão, de perseguição e de esotérica.
    por_tipo: [f64; 3],
    /// O dano de cada um por ponto de ataque e de ninjutsu.
    forcas: [(f64, f64); TAMANHO_DO_TIME],
    perseguicoes: u32,
    /// A corrente mais longa: quem começou, com o quê, e os que perseguiram.
    corrente: Vec<Passo>,
    /// As rodadas em que cada um soltou a esotérica, uma por bit.
    soltaram: [u16; TAMANHO_DO_TIME],
}

impl<'a> Luta<'a> {
    fn nova(
        aba: Aba,
        unidades: [&'a Unidade<'a>; TAMANHO_DO_TIME],
        habilidades: Vec<Vec<&'a Habilidade>>,
        da_ajuda: &'a [Bonus],
    ) -> Self {
        let mut ativos = Vec::new();
        for (dono, lista) in habilidades.iter().enumerate() {
            let mut textos = Vec::new();
            for (texto, efeitos) in lista.iter().filter(|h| h.tipo > 2).filter_map(|h| bonus_da(h.id)) {
                if textos.contains(&texto) {
                    continue;
                }
                textos.push(texto);
                for bonus in efeitos {
                    ativar(&mut ativos, bonus, Some(dono), &unidades);
                }
            }
        }
        // Só uma barreira fica de pé: a do primeiro que tem uma.
        let barreiras = habilidades.iter().enumerate().flat_map(|(dono, lista)| lista.iter().map(move |h| (dono, *h)));
        let barreira = barreiras.filter(|_| aba == Aba::Raposa).find_map(|(dono, h)| Some((dono, h.barreira.as_ref()?)));
        if let Some((dono, bonus)) = barreira {
            ativar(&mut ativos, bonus, Some(dono), &unidades);
        }
        for bonus in da_ajuda {
            ativar(&mut ativos, bonus, None, &unidades);
        }
        Self::com(aba, unidades, habilidades, ativos)
    }

    fn com(
        aba: Aba,
        unidades: [&'a Unidade<'a>; TAMANHO_DO_TIME],
        habilidades: Vec<Vec<&'a Habilidade>>,
        ativos: Vec<Ativo<'a>>,
    ) -> Self {
        Self {
            aba,
            unidades,
            usos: habilidades.iter().map(|lista| vec![0; lista.len()]).collect(),
            habilidades,
            ativos,
            somas: Default::default(),
            chakra: 0,
            resultado: Resultado::default(),
            esotericas: [true; TAMANHO_DO_TIME],
            prontas: [0; TAMANHO_DO_TIME],
            inteiro: [1.0; TAMANHO_DO_TIME],
            reforco: [0.0; TAMANHO_DO_TIME],
            blindados: if aba == Aba::Raposa { DUVIDA_DA_CORRENTE } else { 0.0 },
            golpes: None,
        }
    }

    /// Faz valer os bônus que `quem` acionou, ou os que valem para todos, na `rodada`.
    fn acontecer(&mut self, quando: Quando, quem: Option<usize>, rodada: usize) {
        for ativo in &mut self.ativos {
            let bonus = ativo.bonus;
            let agora = if bonus.quando.is_empty() { quando == Quando::Sempre } else { bonus.quando.contains(&quando) };
            if !agora || rodada < bonus.desde || quem.is_some_and(|quem| !ativo.aciona[quem]) {
                continue;
            }
            let recebem = if bonus.cada { ativo.recebe.iter().filter(|recebe| **recebe).count() as f64 } else { 1.0 };
            self.chakra = (self.chakra + (bonus.soma.chakra * ativo.vezes * recebem) as i32).min(CHAKRA_MAXIMO);
            let teto = match (bonus.max, bonus.dura) {
                (0, 0) => u32::MAX,
                (0, dura) => dura as u32,
                (max, _) => max,
            };
            if ativo.acumulos < teto {
                ativo.acumulos += 1;
                for (soma, _) in self.somas.iter_mut().zip(ativo.recebe).filter(|(_, recebe)| *recebe) {
                    soma.somar(&bonus.soma, ativo.vezes);
                }
            }
        }
    }

    /// Os que valem desde o começo só por algumas rodadas, e os que recomeçam em cada uma.
    fn vencer(&mut self, rodada: usize) {
        for ativo in &mut self.ativos {
            if ativo.bonus.renova {
                let acumulos = f64::from(std::mem::take(&mut ativo.acumulos));
                for (soma, _) in self.somas.iter_mut().zip(ativo.recebe).filter(|(_, recebe)| *recebe) {
                    soma.somar(&ativo.bonus.soma, -ativo.vezes * acumulos);
                }
            }
            if ativo.bonus.quando.is_empty() && ativo.bonus.dura > 0 && ativo.bonus.dura == rodada {
                for (soma, _) in self.somas.iter_mut().zip(ativo.recebe).filter(|(_, recebe)| *recebe) {
                    soma.somar(&ativo.bonus.soma, -ativo.vezes);
                }
            }
        }
    }

    fn lutar(mut self, esotericas: [bool; TAMANHO_DO_TIME]) -> Resultado {
        self.comecar(esotericas);
        for rodada in 0..self.aba.regra().rodadas {
            self.abrir(rodada);
            for quem in 0..TAMANHO_DO_TIME {
                self.agir(quem, rodada);
            }
        }
        self.resultado
    }

    fn comecar(&mut self, esotericas: [bool; TAMANHO_DO_TIME]) {
        self.esotericas = esotericas;
        // O que o time ganha no começo da luta soma ao chakra da primeira rodada.
        self.chakra = CHAKRA_POR_RODADA;
        self.acontecer(Quando::Sempre, None, 0);
        for (pronta, lista) in self.prontas.iter_mut().zip(&self.habilidades) {
            *pronta = lista.iter().find(|h| h.tipo == 2).map_or(0, |h| h.entrada);
        }
    }

    fn abrir(&mut self, rodada: usize) {
        self.vencer(rodada);
        self.chakra = self.chakra.max((CHAKRA_POR_RODADA * (rodada as i32 + 1)).min(CHAKRA_MAXIMO));
        self.acontecer(Quando::Rodada, None, rodada);
        self.usos.iter_mut().for_each(|usos| usos.fill(0));
    }

    fn agir(&mut self, quem: usize, rodada: usize) {
        self.bater_sozinho(quem);
        if self.soltar(quem, rodada, |_| true) {
            self.atacar_na_vez(quem, rodada);
        }
    }

    /// Solta a esotérica, se está pronta e `serve`. Diz se ainda sobra o ataque padrão.
    fn soltar(&mut self, quem: usize, rodada: usize, serve: fn(&Habilidade) -> bool) -> bool {
        let mut ataca = true;
        if let Some(i) = self.habilidades[quem].iter().position(|h| h.tipo == 2) {
            let habilidade = self.habilidades[quem][i];
            if serve(habilidade) && self.esotericas[quem] && rodada >= self.prontas[quem] && self.chakra >= habilidade.chakra {
                self.chakra -= habilidade.chakra;
                self.prontas[quem] = rodada + habilidade.recarga.max(1);
                ataca = habilidade.imediata;
                self.resultado.soltaram[quem] |= 1 << rodada;
                if !(self.aba == Aba::Raposa && habilidade.barreira_bate) {
                    self.atacar(quem, i, rodada);
                }
                self.acontecer(Quando::Esoterica, Some(quem), rodada);
                if matches!(self.aba, Aba::Pvp | Aba::Raposa) && habilidade.apoio.ataque_extra {
                    self.atacar_mais_uma_vez(rodada);
                }
                if self.aba == Aba::Raposa {
                    (0..habilidade.ataques_a_mais).for_each(|_| self.atacar_na_vez(quem, rodada));
                }
            }
        }
        ataca
    }

    /// O golpe que a passiva dá sozinha, uma vez por rodada. As variantes do mesmo golpe não somam.
    fn bater_sozinho(&mut self, quem: usize) {
        let da_barreira = self.habilidades[quem].iter().copied().find(|h| h.barreira_bate);
        if let Some(barreira) = da_barreira.filter(|_| self.aba == Aba::Raposa && self.resultado.soltaram[quem] != 0) {
            self.bater(quem, barreira, 1.0);
        }
        let vale = |h: &Habilidade| h.rende[self.aba.indice()];
        let golpes = self.habilidades[quem].iter().copied().filter(|h| h.tipo > 2 && vale(h) > 0.0);
        if let Some(maior) = golpes.max_by(|a, b| vale(a).total_cmp(&vale(b))) {
            self.bater(quem, maior, 1.0);
        }
    }

    fn atacar_na_vez(&mut self, quem: usize, rodada: usize) {
        if let Some(i) = self.habilidades[quem].iter().position(|h| h.tipo == 0) {
            self.atacar(quem, i, rodada);
            self.acontecer(Quando::Atacar, Some(quem), rodada);
        }
    }

    /// O time inteiro repete o ataque padrão, fora da vez.
    fn atacar_mais_uma_vez(&mut self, rodada: usize) {
        for quem in 0..TAMANHO_DO_TIME {
            let padrao = self.habilidades[quem].iter().position(|h| h.tipo == 0);
            if let Some(i) = padrao.filter(|_| self.inteiro[quem] > 0.0) {
                self.atacar(quem, i, rodada);
                self.acontecer(Quando::Atacar, Some(quem), rodada);
            }
        }
    }

    fn bater(&mut self, quem: usize, habilidade: &Habilidade, chance: f64) {
        let chance = chance * self.inteiro[quem];
        let forca = chance * (1.0 + self.reforco[quem]) * Unidade::forca(habilidade, &self.somas[quem], self.aba);
        let dano = forca * self.unidades[quem].atributo(habilidade);
        if let Some(golpes) = &mut self.golpes {
            let soma = &self.somas[quem];
            let aumento = habilidade.do_atributo(soma.ataque, soma.ninjutsu);
            let poder = self.unidades[quem].atributo(habilidade) * (1.0 + aumento / 100.0) * (1.0 + self.reforco[quem]);
            golpes.push(duelo::Golpe { dano, poder, corpo_a_corpo: habilidade.do_atributo(1.0, 0.0), alvos: habilidade.alvos, apoio: habilidade.apoio, chance: chance * habilidade.chance, quem });
        }
        self.resultado.dano += dano;
        // O das passivas conta como ataque padrão: também sai sem gastar chakra.
        self.resultado.por_tipo[if habilidade.tipo > 2 { 0 } else { habilidade.tipo as usize }] += dano;
        let (ataque, ninjutsu) = &mut self.resultado.forcas[quem];
        *ataque += forca * habilidade.do_atributo(1.0, 0.0);
        *ninjutsu += forca * habilidade.do_atributo(0.0, 1.0);
    }

    fn atacar(&mut self, dono: usize, i: usize, rodada: usize) {
        let inicial = self.habilidades[dono][i];
        self.bater(dono, inicial, 1.0);
        if let Some(quando) = Quando::causar(inicial.causa) {
            self.acontecer(quando, Some(dono), rodada);
        }
        // O estado costuma sair no golpe repetido, que depende do combo.
        let aumento = if inicial.tipo == 0 { 1.0 + self.somas[dono].combo / 100.0 } else { 1.0 };
        let chance = (inicial.chance * aumento).min(1.0);
        let (mut estado, mut combo) = (inicial.causa, inicial.golpes);
        let mut corrente = vec![Passo { quem: dono, habilidade: i, estado, combo }];
        loop {
            // A vez de perseguir começa em quem atacou e segue a ordem de ação; os que dependem só do
            // combo entram se ninguém persegue o estado.
            let achar = |serve: &dyn Fn(&Habilidade) -> bool| {
                (0..TAMANHO_DO_TIME).map(|passo| (dono + passo) % TAMANHO_DO_TIME).filter(|quem| self.inteiro[*quem] > 0.0).find_map(|quem| {
                    let extras = self.somas[quem].vezes as u32;
                    let pode = |(i, h): &(usize, &&Habilidade)| {
                        h.tipo == 1 && self.usos[quem][*i] < h.vezes + extras && serve(h)
                    };
                    self.habilidades[quem].iter().enumerate().find(pode).map(|(i, _)| (quem, i))
                })
            };
            let seguinte = achar(&|h| h.persegue & estado != 0)
                .or_else(|| achar(&|h| h.combo_minimo > 0 && combo >= h.combo_minimo));
            let Some((quem, i)) = seguinte else {
                break;
            };
            self.usos[quem][i] += 1;
            let habilidade = self.habilidades[quem][i];
            combo += habilidade.golpes;
            estado = habilidade.causa;
            self.bater(quem, habilidade, chance * (1.0 - self.blindados));
            self.resultado.perseguicoes += 1;
            corrente.push(Passo { quem, habilidade: i, estado, combo });
            self.acontecer(Quando::Perseguir, Some(quem), rodada);
            if let Some(quando) = Quando::causar(estado) {
                self.acontecer(quando, Some(quem), rodada);
            }
        }
        if corrente.len() > self.resultado.corrente.len() {
            self.resultado.corrente = corrente;
        }
    }
}

struct Busca<'a> {
    aba: Aba,
    fichas: &'a Fichas,
    unidades: Vec<Unidade<'a>>,
    /// Quantas das primeiras o jogador tem: a busca só usa estas.
    disponiveis: usize,
    principal: usize,
    talentos: Talentos,
    taticas: Vec<Tatica>,
    /// As mesmas, todas no nível da mais evoluída, para dizer qual vale a pena evoluir.
    taticas_iguais: Vec<Tatica>,
    /// Os da ajuda ninja que o jogador liberou e servem, e o nível de cada um hoje. O time é montado com o de hoje;
    /// a folha diz também qual renderia mais no nível máximo.
    ajudas: Vec<(&'static Ajuda, usize)>,
    /// O que dizer na folha se nenhuma tática ou ajuda ninja entrar. Vazio antes de o nível liberar.
    sem_tatica: String,
    sem_ajuda: String,
    uso: Option<Uso>,
    /// Os times do ranking no PvP, se vieram inteiros.
    adversarios: Option<duelo::Adversarios<'a>>,
    /// Os melhores sem olhar o que o ranking usa: também disputam as lutas.
    fortes: Vec<Time>,
    /// A força de cada unidade no PvP de todos os servidores, de 0 a 1. Vazio fora do PvP.
    mundo: Vec<f64>,
    /// Quanto cada unidade ajuda nas lutas do jogador, e os times que já perderam demais. Vazio sem lutas.
    ajuda: Vec<f64>,
    reprovados: Vec<Tres>,
}

/// O ranking no PvP.
struct Uso {
    /// Em quantos times está cada unidade, e o mesmo com o peso de cada time, que é o que decide.
    vezes: Vec<usize>,
    pesadas: Vec<usize>,
    times: usize,
    /// O que somam os três mais usados que o jogador tem, e a força do melhor time sem olhar o ranking.
    maior: usize,
    maior_forca: f64,
    /// Em quantos times cada unidade está com cada outra, o mesmo com os pesos, e o máximo que um trio do jogador soma.
    duplas: Vec<Vec<usize>>,
    duplas_pesadas: Vec<Vec<usize>>,
    maior_dupla: usize,
    casas: Vec<Casas>,
    casas_pesadas: Vec<Casas>,
    talentos: TalentosDoTopo,
    talentos_pesados: TalentosDoTopo,
    /// Os times que vieram com as casas, do primeiro do ranking ao último.
    modelos: Vec<Modelo>,
}

impl Uso {
    /// Quanto o ranking usa estes ninjas, e juntos, de 0 a 1.
    fn acordo(&self, ordem: &[usize; TAMANHO_DO_TIME]) -> f64 {
        let vezes: usize = ordem.iter().map(|&quem| self.pesadas[quem]).sum();
        let sozinhos = vezes as f64 / self.maior.max(1) as f64;
        // O jogador pode não ter dois do mesmo time.
        if self.maior_dupla == 0 {
            return sozinhos;
        }
        let juntos: usize = pares(ordem).map(|(a, b)| self.duplas_pesadas[a][b]).sum();
        // São três duplas, e uma vista em um time só convence pouco.
        PESO_DAS_DUPLAS * juntos as f64 / (self.maior_dupla as f64 + 3.0 * DUVIDA) + (1.0 - PESO_DAS_DUPLAS) * sozinhos
    }
}

fn pares(quem: &[usize]) -> impl Iterator<Item = (usize, usize)> {
    quem.iter().enumerate().flat_map(|(i, &a)| quem[i + 1..].iter().map(move |&b| (a, b)))
}

/// Os talentos de quem está no topo com um principal da mesma classe do jogador.
#[derive(Default)]
struct TalentosDoTopo {
    times: usize,
    /// Quantos usam cada um, do mais usado ao menos.
    vezes: Vec<(u32, usize)>,
}

impl TalentosDoTopo {
    fn novo(ranking: &[TimeDoRanking], classe: Option<u32>, peso: fn(&TimeDoRanking) -> usize) -> Self {
        let mut topo = Self::default();
        for time in ranking.iter().filter(|time| !time.talentos.is_empty() && time.principal.map(|(outra, _)| outra) == classe) {
            topo.times += peso(time);
            for (_, id) in time.talentos.iter().enumerate().filter(|(i, id)| !time.talentos[..*i].contains(id)) {
                match topo.vezes.iter_mut().find(|(outro, _)| outro == id) {
                    Some((_, vezes)) => *vezes += peso(time),
                    None => topo.vezes.push((*id, peso(time))),
                }
            }
        }
        topo.vezes.sort_by_key(|(_, vezes)| std::cmp::Reverse(*vezes));
        topo
    }

    fn vezes(&self, id: u32) -> usize {
        self.vezes.iter().find(|(outro, _)| *outro == id).map_or(0, |(_, vezes)| *vezes)
    }

    /// Quanto o ranking concorda com os talentos escolhidos, de 0 a 1.
    fn acordo(&self, escolhidos: impl Iterator<Item = u32>, linhas: usize) -> f64 {
        let vezes: usize = escolhidos.map(|id| self.vezes(id)).sum();
        vezes as f64 / ((self.times as f64 + DUVIDA) * linhas.max(1) as f64)
    }
}

/// Em quantos times do ranking um ninja está em cada casa.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Casas([usize; 9]);

impl Casas {
    fn times(&self) -> usize {
        self.0.iter().sum()
    }

    /// Quanto o ranking concorda com esta casa, de 0 a 1. Poucos times convencem menos.
    fn acordo(&self, casa: usize) -> f64 {
        self.0[casa] as f64 / (self.times() as f64 + DUVIDA)
    }
}

/// Um time do ranking, para copiar as casas.
struct Modelo {
    /// A casa de cada unidade do jogador que está nele; a do principal, seja de que classe for.
    onde: Vec<Option<usize>>,
    /// Se o principal é da classe do jogador.
    da_classe: bool,
    peso: usize,
    /// As quatro casas, na ordem de ação.
    casas: Vec<usize>,
}

impl Modelo {
    /// Nada se falta alguém ou a casa de alguém.
    fn novo(time: &TimeDoRanking, unidades: &[Unidade]) -> Option<Self> {
        let (classe, do_principal) = time.principal?;
        let mut casas = time.ninjas.iter().map(|(_, casa)| *casa).chain([do_principal]).collect::<Option<Vec<_>>>()?;
        casas.sort_by_key(|casa| vez_da_casa(*casa));
        casas.dedup();
        if casas.len() != TAMANHO_DO_TIME || casas.iter().any(|casa| *casa >= ORDEM_DAS_CASAS.len()) {
            return None;
        }
        let onde = |unidade: &Unidade| if principal(unidade.id).is_some() { do_principal } else { time.casa(unidade.id) };
        let da_classe = unidades.iter().any(|unidade| principal(unidade.id) == Some(classe));
        Some(Self { onde: unidades.iter().map(onde).collect(), da_classe, peso: time.peso(), casas })
    }
}

/// As casas copiadas do topo, na ordem em que os ninjas foram pedidos.
struct Copia {
    casas: [usize; TAMANHO_DO_TIME],
    /// Quantos dos três ninjas estão no time copiado, quantos times têm tantos quanto ele, e se a classe é a mesma.
    iguais: usize,
    times: usize,
    da_classe: bool,
}

pub fn vez_da_casa(casa: usize) -> usize {
    ORDEM_DAS_CASAS.iter().position(|outra| *outra == casa).unwrap_or(ORDEM_DAS_CASAS.len())
}

/// Faz valer um bônus de quem está em `dono`, ou de fora do time.
fn ativar<'a>(ativos: &mut Vec<Ativo<'a>>, bonus: &'a Bonus, dono: Option<usize>, unidades: &[&Unidade; TAMANHO_DO_TIME]) {
    let membros = || unidades.iter().filter(|u| u.tem(&bonus.grupos)).count() as f64;
    let limite = if bonus.limite == 0 { TAMANHO_DO_TIME } else { bonus.limite };
    let mut dados = 0;
    let recebe = std::array::from_fn(|i| {
        let serve = match bonus.para {
            Para::Eu => Some(i) == dono,
            Para::Quem => false,
            Para::Time => bonus.por_membro || unidades[i].tem(&bonus.grupos),
        };
        dados += usize::from(serve);
        serve && dados <= limite
    });
    let vezes = if bonus.por_membro { membros() } else { 1.0 };
    let aciona: [bool; TAMANHO_DO_TIME] = std::array::from_fn(|i| {
        let dele = Some(i) == dono;
        bonus.de.as_ref().map_or(dele, |de| unidades[i].tem(de) && !(bonus.outros && dele))
    });
    if bonus.para != Para::Quem {
        ativos.push(Ativo { bonus, aciona, recebe, vezes, acumulos: 0 });
        return;
    }
    // Cada um acumula o seu.
    for quem in (0..TAMANHO_DO_TIME).filter(|quem| aciona[*quem]) {
        let so_ele = std::array::from_fn(|i| i == quem);
        ativos.push(Ativo { bonus, aciona: so_ele, recebe: so_ele, vezes, acumulos: 0 });
    }
}

/// As casas do time, na ordem de ação, e a tática que mais rende com elas.
struct Postos {
    casas: [usize; TAMANHO_DO_TIME],
    tatica: Option<usize>,
    /// O dano que a tática acrescenta. No PvP, com o que a vida vale.
    ganho: f64,
    /// Quanto o ranking concorda com as casas, de 0 a 1.
    acordo: f64,
}

impl<'a> Busca<'a> {
    fn habilidades(&self, time: &Time) -> Vec<Vec<&'a Habilidade>> {
        let da_posicao = |&quem: &usize| {
            if quem != self.principal {
                return self.unidades[quem].habilidades.clone();
            }
            let escolhidos = self.talentos.linhas.iter().zip(&time.talentos).filter_map(|(linha, &i)| linha.get(i));
            escolhidos.chain(time.invocacao.as_ref().or(self.talentos.invocacao.as_ref())).filter_map(|id| self.fichas.habilidades.get(id)).collect()
        };
        time.ordem.iter().map(da_posicao).collect()
    }

    fn lutar(&self, time: &Time) -> Resultado {
        let ajuda = time.ajuda.and_then(|i| self.ajudas.get(i));
        self.lutar_com(time, ajuda.map_or(&[][..], |(ajuda, nivel)| &ajuda.niveis[*nivel]))
    }

    /// A luta com os efeitos dados no lugar dos da ajuda ninja do time.
    fn lutar_com(&self, time: &Time, da_ajuda: &[Bonus]) -> Resultado {
        let habilidades = self.habilidades(time);
        let unidades = time.ordem.map(|quem| &self.unidades[quem]);
        Luta::nova(self.aba, unidades, habilidades, da_ajuda).lutar(time.esotericas)
    }

    /// Onde o topo põe estes ninjas. Copia um time de verdade, o que mais tem deles; entre os iguais, o da classe do
    /// jogador e com as casas mais comuns. Quem não está nele vai para a casa em que mais aparece no ranking, ou
    /// para a de quem ele substitui. Nada se o ranking veio sem as casas.
    fn copiar_do_topo(&self, ordem: &[usize; TAMANHO_DO_TIME]) -> Option<Copia> {
        let uso = self.uso.as_ref()?;
        let iguais = |modelo: &Modelo| ordem.iter().filter(|&&quem| quem != self.principal && modelo.onde[quem].is_some()).count();
        let mais = uso.modelos.iter().map(iguais).max()?;
        let parecidos: Vec<&Modelo> = uso.modelos.iter().filter(|modelo| iguais(modelo) == mais).collect();
        let mut votos = [[0; ORDEM_DAS_CASAS.len()]; TAMANHO_DO_TIME];
        for modelo in &parecidos {
            for (votos, &quem) in votos.iter_mut().zip(ordem) {
                modelo.onde[quem].into_iter().for_each(|casa| votos[casa] += modelo.peso);
            }
        }
        let comum = |modelo: &Modelo| -> usize {
            votos.iter().zip(ordem).filter_map(|(votos, &quem)| Some(votos[modelo.onde[quem]?])).sum()
        };
        // Empatados, fica o mais bem colocado, que vem antes.
        let modelo = parecidos.iter().min_by_key(|modelo| (!modelo.da_classe, std::cmp::Reverse(comum(modelo))))?;
        let mut casas = ordem.map(|quem| modelo.onde[quem]);
        // Primeiro os mais vistos no ranking, seja qual for a posição deles aqui: arrumar de novo não muda nada.
        let vezes = |posicao: usize| uso.casas_pesadas[ordem[posicao]].times();
        let mut faltam: Vec<usize> = (0..TAMANHO_DO_TIME).filter(|&posicao| casas[posicao].is_none()).collect();
        faltam.sort_by_key(|&posicao| (std::cmp::Reverse(vezes(posicao)), if vezes(posicao) > 0 { ordem[posicao] } else { posicao }));
        for posicao in faltam {
            let livre = |casa: &usize| !casas.contains(&Some(*casa));
            let vistas = &uso.casas_pesadas[ordem[posicao]].0;
            let preferida = ORDEM_DAS_CASAS.into_iter().filter(|casa| vistas[*casa] > 0 && livre(casa)).min_by_key(|casa| std::cmp::Reverse(vistas[*casa]));
            casas[posicao] = preferida.or_else(|| modelo.casas.iter().copied().chain(ORDEM_DAS_CASAS).find(livre));
        }
        let casas = casas.map(Option::unwrap_or_default);
        Some(Copia { casas, iguais: mais, times: parecidos.len(), da_classe: modelo.da_classe })
    }

    /// O mesmo time com os ninjas agindo na ordem das casas copiadas do topo.
    fn arrumar(&self, mut time: Time) -> Time {
        let Some(copia) = self.copiar_do_topo(&time.ordem) else {
            return time;
        };
        let mut posicoes: [usize; TAMANHO_DO_TIME] = std::array::from_fn(|posicao| posicao);
        posicoes.sort_by_key(|&posicao| vez_da_casa(copia.casas[posicao]));
        time.ordem = posicoes.map(|posicao| time.ordem[posicao]);
        time.esotericas = posicoes.map(|posicao| time.esotericas[posicao]);
        time
    }

    /// Os atributos não mudam o rumo da luta: dá para escolher a melhor tática depois dela. Quem age antes
    /// precisa ficar em uma casa que age antes. Se o topo usa estes ninjas, as casas são as de lá, e a tática se adapta.
    fn postar(&self, taticas: &[Tatica], time: &Time, resultado: &Resultado) -> Postos {
        let forcas = &resultado.forcas;
        // No PvP a nota é dano vezes vida: cada ponto de vida vale o dano por ponto de vida do time.
        let vida = self.vida(time);
        let da_vida = if self.aba == Aba::Pvp && vida > 0.0 { resultado.dano / vida } else { 0.0 };
        let mut melhor = Postos { casas: std::array::from_fn(|i| ORDEM_DAS_CASAS[i]), tatica: None, ganho: 0.0, acordo: 0.0 };
        // Quanto dano vale o acordo inteiro, para pesar o mesmo aqui e na nota.
        let uso = self.uso.as_ref().filter(|_| vida > 0.0);
        let do_acordo = uso.map_or(0.0, |uso| PESO_DA_CASA * uso.maior_forca / ((1.0 - PESO_DO_RANKING) * vida));
        let acordo = |posicao: usize, casa: usize| {
            uso.map_or(0.0, |uso| uso.casas_pesadas[time.ordem[posicao]].acordo(casa) / TAMANHO_DO_TIME as f64)
        };
        let copia = self.copiar_do_topo(&time.ordem);
        let nenhuma = Tatica::default();
        let mut maior = 0.0;
        for (i, tatica) in std::iter::once((None, &nenhuma)).chain(taticas.iter().enumerate().map(|(i, t)| (Some(i), t))) {
            let ganho = |posicao: usize, vez: usize| {
                let (unidade, aumento) = (&self.unidades[time.ordem[posicao]], &tatica.casas[ORDEM_DAS_CASAS[vez]]);
                let render = |forca: f64, base: f64, (pontos, porcentagem): (f64, f64)| forca * (pontos + base * porcentagem / 100.0);
                render(forcas[posicao].0, unidade.ataque, aumento.ataque)
                    + render(forcas[posicao].1, unidade.ninjutsu, aumento.ninjutsu)
                    + render(da_vida, unidade.vida, aumento.vida)
            };
            if let Some(copia) = &copia {
                let ganho = copia.casas.iter().enumerate().map(|(posicao, &casa)| ganho(posicao, vez_da_casa(casa))).sum();
                if i.is_none() || ganho > melhor.ganho {
                    let acordo = copia.casas.iter().enumerate().map(|(posicao, &casa)| acordo(posicao, casa)).sum();
                    melhor = Postos { casas: copia.casas, tatica: i, ganho, acordo };
                }
                continue;
            }
            // Para cada casa, o melhor em que o último até ali fica nela.
            let mut ate = [(0.0, [0; TAMANHO_DO_TIME]); 9];
            for posicao in 0..TAMANHO_DO_TIME {
                let antes = ate;
                let mut anterior = (if posicao == 0 { 0.0 } else { f64::MIN }, [0; TAMANHO_DO_TIME]);
                for (vez, aqui) in ate.iter_mut().enumerate() {
                    *aqui = anterior;
                    aqui.0 += ganho(posicao, vez) + do_acordo * acordo(posicao, ORDEM_DAS_CASAS[vez]);
                    aqui.1[posicao] = ORDEM_DAS_CASAS[vez];
                    if posicao > 0 && antes[vez].0 > anterior.0 {
                        anterior = antes[vez];
                    }
                }
            }
            for (valor, casas) in ate {
                if valor > maior {
                    maior = valor;
                    let ganho = casas.iter().enumerate().map(|(posicao, &casa)| ganho(posicao, vez_da_casa(casa))).sum();
                    let acordo = casas.iter().enumerate().map(|(posicao, &casa)| acordo(posicao, casa)).sum();
                    // Uma tática que não ajuda em nada não entra só pelas casas.
                    melhor = Postos { casas, tatica: i.filter(|_| ganho > 0.0), ganho, acordo };
                }
            }
        }
        melhor
    }

    fn vida(&self, time: &Time) -> f64 {
        time.ordem.iter().map(|&quem| self.unidades[quem].vida).sum()
    }

    fn escolhidos(&self, time: &Time) -> impl Iterator<Item = u32> {
        self.talentos.linhas.iter().zip(&time.talentos).filter_map(|(linha, &i)| linha.get(i).copied())
    }

    /// Os talentos do time que o topo também usa, e o mais usado de cada linha que o jogador não liberou.
    fn talentos_do_topo(&self, uso: &Uso, time: &Time) -> String {
        let topo = &uso.talentos;
        if topo.times == 0 {
            return String::new();
        }
        let com_nome = |id: u32| Some(format!("{} {}", self.fichas.habilidades.get(&id)?.nome, topo.vezes(id)));
        let iguais: Vec<_> = self.escolhidos(time).filter(|id| topo.vezes(*id) > 0).filter_map(com_nome).collect();
        let linhas = principal(self.unidades[self.principal].id).and_then(|classe| self.fichas.talentos.get(&classe));
        let linhas = linhas.map_or(&[][..], |linhas| linhas);
        let liberou = |id: &u32| self.talentos.linhas.iter().any(|linha| linha.contains(id));
        let faltam = linhas.iter().filter_map(|linha| topo.vezes.iter().map(|(id, _)| *id).find(|id| linha.contains(id)));
        let faltam: Vec<_> = faltam.filter(|id| !liberou(id)).filter_map(com_nome).collect();
        let da_classe = |id: &u32| liberou(id) || linhas.iter().any(|linha| linha.contains(id));
        // O selo da invocação vem na mesma lista, e o app não sabe qual é o do jogador.
        let persegue = |id: &u32| self.fichas.habilidades.get(id).is_some_and(|h| h.tipo == 1);
        let invocacao = topo.vezes.iter().map(|(id, _)| *id).find(|id| !da_classe(id) && persegue(id));
        // Um voto só não diz qual é a mais usada.
        let invocacao = invocacao.filter(|id| topo.vezes(*id) > 1);
        let invocacao = invocacao.filter(|id| Some(*id) != self.talentos.invocacao).and_then(com_nome);
        let mut texto = format!(" Talentos de {} do topo com a sua classe: ", topo.times);
        texto += &if iguais.is_empty() { "nenhum igual aos deste time".to_owned() } else { iguais.join(", ") };
        if !faltam.is_empty() {
            texto += &format!("; falta você liberar {}", faltam.join(", "));
        }
        if let Some(invocacao) = invocacao {
            texto += &format!("; a invocação mais usada é outra: {invocacao}");
        }
        texto + "."
    }

    /// O dano, com o que a tática soma, e o acordo do ranking com as casas.
    fn avaliar(&self, time: &Time) -> (f64, f64) {
        let resultado = self.lutar(time);
        let postos = self.postar(&self.taticas, time, &resultado);
        (resultado.dano + postos.ganho, postos.acordo)
    }

    fn dano(&self, time: &Time) -> f64 {
        self.avaliar(time).0
    }

    fn nota(&self, time: &Time) -> f64 {
        let (dano, acordo) = self.avaliar(time);
        if self.aba != Aba::Pvp {
            return dano;
        }
        // O outro time também bate: quem aguenta o dobro bate por mais tempo.
        let forca = dano * self.vida(time);
        let Some(uso) = self.uso.as_ref().filter(|_| forca > 0.0) else {
            return forca * (1.0 + self.aprendido(time)).max(1e-6);
        };
        self.aprendido(time) + PESO_DO_RANKING * uso.acordo(&time.ordem) + (1.0 - PESO_DO_RANKING) * forca / uso.maior_forca
            + PESO_DO_MUNDO * self.no_mundo(time)
            + PESO_DA_CASA * acordo
            + PESO_DOS_TALENTOS * uso.talentos_pesados.acordo(self.escolhidos(time), self.talentos.linhas.len())
    }

    /// A força média dos três no PvP de todos os servidores, e se eles combinam com o principal.
    fn no_mundo(&self, time: &Time) -> f64 {
        if self.mundo.is_empty() {
            return 0.0;
        }
        let media = time.ordem.iter().filter_map(|&quem| self.mundo.get(quem)).sum::<f64>() / (TAMANHO_DO_TIME - 1) as f64;
        media + if self.da_classe(time) { DA_CLASSE } else { 0.0 }
    }

    /// Os times mais usados com o principal dele.
    fn times_da_classe(&self) -> impl Iterator<Item = &'static Tres> {
        meta::META.da_classe(principal(self.unidades[self.principal].id).unwrap_or(0))
    }

    fn da_classe(&self, time: &Time) -> bool {
        let tres = self.tres(time);
        self.times_da_classe().any(|time| *time == tres)
    }

    fn aprender(&mut self, registro: &Registro, campo: usize) {
        let ajuda = registro.ajuda_de_cada(campo);
        self.ajuda = self.unidades.iter().map(|unidade| ajuda.get(&unidade.id).copied().unwrap_or(0.0)).collect();
        self.reprovados = registro.reprovados(campo);
    }

    /// Quanto as lutas do jogador somam à chance de o time vencer. O que já perdeu demais sai da conta.
    fn aprendido(&self, time: &Time) -> f64 {
        const REPROVADO: f64 = 10.0;
        if self.ajuda.is_empty() {
            return 0.0;
        }
        let ajuda: f64 = time.ordem.iter().filter_map(|&quem| self.ajuda.get(quem)).sum();
        if self.reprovados.contains(&self.tres(time)) { ajuda - REPROVADO } else { ajuda }
    }

    /// Os ninjas do time, sem o principal, como o registro os guarda.
    fn tres(&self, time: &Time) -> Tres {
        let mut ids = time.ordem.iter().filter(|&&quem| quem != self.principal).map(|&quem| self.unidades[quem].id);
        registro::tres(std::array::from_fn(|_| ids.next().unwrap_or(0)))
    }

    /// O que ele já lutou no PvP ou nesta patente.
    fn historico(&self, registro: &Registro, campo: usize) -> Historico {
        let nome = |id: &u32| self.fichas.ninjas.get(id).map_or_else(|| "?".to_owned(), |ficha| ficha.nome.clone());
        let times = registro.historico(campo).into_iter();
        Historico {
            recentes: registro.recentes(campo),
            times: times.map(|(time, lutas)| JaUsado { ninjas: time.iter().map(nome).collect(), lutas }).collect(),
        }
    }

    /// O que as lutas dele dizem deste time.
    fn contar_as_lutas(&self, time: &Time, registro: &Registro, campo: usize) -> String {
        let vezes = |quantas: usize| if quantas == 1 { "1 luta".to_owned() } else { format!("{quantas} lutas") };
        let mut texto = match registro.placar(campo, self.tres(time)) {
            (_, 0) if self.reprovados.is_empty() => " Você ainda não lutou com este time: o app anota cada luta sozinho e aprende com ela.".to_owned(),
            (_, 0) => " Time novo, no lugar do que estava perdendo.".to_owned(),
            (vitorias, total) => format!(" Com este time você venceu {vitorias} de {}.", vezes(total)),
        };
        let nome = |id: u32| self.unidades.iter().find(|unidade| unidade.id == id).map(|unidade| unidade.nome);
        let (melhor, pior) = registro.extremos(campo);
        if let Some(nome) = melhor.and_then(nome) {
            texto += &format!(" Nas suas lutas, quem mais ajuda é {nome}.");
        }
        if let Some(nome) = pior.and_then(nome) {
            texto += &format!(" Quem mais atrapalha é {nome}.");
        }
        texto
    }

    fn minhas_lutas(&self, time: &Time, registro: &Registro, campo: usize) -> Option<[usize; 2]> {
        let (vitorias, total) = registro.placar(campo, self.tres(time));
        (total > 0).then_some([vitorias, total])
    }

    /// Os mesmos ninjas, se o jogador ainda tem todos, com a melhor ordem, talentos e ajuda para eles.
    fn manter(&self, time: Tres, desistiu: &(dyn Fn() -> bool + Sync)) -> Option<Time> {
        let achar = |id: u32| self.unidades[..self.disponiveis].iter().position(|unidade| unidade.id == id);
        let tres = [achar(time[0])?, achar(time[1])?, achar(time[2])?];
        let valor = |time: &Time| self.adversarios.as_ref().map_or_else(|| self.nota(time), |contra| self.valor(time, contra).0);
        let saidas: Vec<Time> = (0..TAMANHO_DO_TIME).filter_map(|vez| {
            let mut ordem = tres.to_vec();
            ordem.insert(vez, self.principal);
            let talentos = self.talentos.linhas.iter().map(|_| 0).collect();
            let ajuda = (!self.ajudas.is_empty()).then_some(0);
            let time = Time { ordem: ordem.try_into().ok()?, talentos, ajuda, esotericas: [true; TAMANHO_DO_TIME], invocacao: None };
            self.permitido(&time).then(|| self.arrumar(time))
        }).collect();
        let achados = em_partes(&saidas, |saida| {
            let (mut melhor, mut maior) = (saida.clone(), valor(saida));
            while !desistiu() {
                let vizinhos = self.vizinhos(&melhor).into_iter().filter(|novo| self.tres(novo) == time);
                match vizinhos.map(|novo| (valor(&novo), novo)).max_by(|a, b| a.0.total_cmp(&b.0)) {
                    Some((nota, novo)) if nota > maior + 1e-9 => (maior, melhor) = (nota, novo),
                    _ => break,
                }
            }
            (maior, melhor)
        });
        achados.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, time)| time)
    }

    /// A comp que a aba PvP mostra, e de onde a aba Evoluir parte. É sempre um dos `trios` do ranking, se ele tem algum,
    /// e os do principal dele vêm antes: em cada grupo, o que já vence com ele, ou o primeiro que ainda não perdeu
    /// demais. A simulação só escolhe os ninjas quando falta alguém em todos.
    fn a_do_pvp(&mut self, registro: &Registro, trios: &[Vec<Tres>; 2], desistiu: &(dyn Fn() -> bool + Sync)) -> Option<Time> {
        self.aprender(registro, PVP);
        let (aprovados, reprovados) = (registro.aprovados(PVP), registro.reprovados(PVP));
        let mut ordem: Vec<Tres> = Vec::new();
        for grupo in trios {
            ordem.extend(aprovados.iter().filter(|time| grupo.contains(time)));
            ordem.extend(grupo.iter().filter(|time| !reprovados.contains(time)));
        }
        if trios[1].is_empty() {
            ordem = aprovados;
        }
        let mantido = ordem.into_iter().find_map(|time| self.manter(time, desistiu));
        mantido.or_else(|| self.vencedores(desistiu).into_iter().next().map(|(time, _)| time))
    }

    /// Dois do mesmo personagem não entram juntos.
    fn permitido(&self, time: &Time) -> bool {
        (0..TAMANHO_DO_TIME).all(|a| {
            (0..a).all(|b| {
                let (a, b) = (time.ordem[a], time.ordem[b]);
                a != b
                    && (a == self.principal || b == self.principal || !self.unidades[a].mesma_pessoa(&self.unidades[b]))
            })
        })
    }

    /// Todos os times que diferem em um ninja, um talento, uma esotérica ou uma troca de posições.
    fn vizinhos(&self, time: &Time) -> Vec<Time> {
        let mut vizinhos = Vec::new();
        for posicao in 0..TAMANHO_DO_TIME {
            for outra in posicao + 1..TAMANHO_DO_TIME {
                let mut novo = time.clone();
                novo.ordem.swap(posicao, outra);
                novo.esotericas.swap(posicao, outra);
                vizinhos.push(novo);
            }
            let mut novo = time.clone();
            novo.esotericas[posicao] ^= true;
            vizinhos.push(novo);
            if time.ordem[posicao] != self.principal {
                for quem in 0..self.disponiveis {
                    let mut novo = time.clone();
                    novo.ordem[posicao] = quem;
                    vizinhos.push(novo);
                }
            }
        }
        for (linha, opcoes) in self.talentos.linhas.iter().enumerate() {
            for talento in 0..opcoes.len() {
                let mut novo = time.clone();
                novo.talentos[linha] = talento;
                vizinhos.push(novo);
            }
        }
        for ajuda in 0..self.ajudas.len() {
            vizinhos.push(Time { ajuda: Some(ajuda), ..time.clone() });
        }
        vizinhos.retain(|novo| self.permitido(novo));
        // Com as casas copiadas do topo, trocar dois de posição dá no mesmo time.
        let mut vizinhos: Vec<_> = vizinhos.into_iter().map(|novo| self.arrumar(novo)).collect();
        vizinhos.retain(|novo| novo != time);
        vizinhos
    }

    fn melhorar(&self, mut time: Time) -> (Time, f64) {
        let mut nota = self.nota(&time);
        loop {
            let notas = self.vizinhos(&time).into_iter().map(|novo| {
                let nota = self.nota(&novo);
                (novo, nota)
            });
            match notas.max_by(|a, b| a.1.total_cmp(&b.1)) {
                Some((novo, melhor)) if melhor > nota => (time, nota) = (novo, melhor),
                _ => return (time, nota),
            }
        }
    }

    /// Os melhores times, com ninjas diferentes entre si. Para no meio se `desistiu`.
    fn melhores(&self, desistiu: &(dyn Fn() -> bool + Sync)) -> Vec<(Time, f64)> {
        self.procurar(SUGESTOES, PARTIDAS, desistiu)
    }

    /// O time pronto para enfrentar outro.
    fn lado(&self, time: &Time) -> duelo::Lado<'_> {
        let ajuda = time.ajuda.and_then(|i| self.ajudas.get(i));
        duelo::Lado {
            unidades: time.ordem.map(|quem| &self.unidades[quem]),
            habilidades: self.habilidades(time),
            da_ajuda: ajuda.map_or(&[][..], |(ajuda, nivel)| &ajuda.niveis[*nivel]),
            esotericas: time.esotericas,
        }
    }

    /// O que ordena os finalistas do PvP: parecer com o topo do ranking. Vencer na simulação decide entre os parecidos.
    fn valor(&self, time: &Time, adversarios: &duelo::Adversarios) -> (f64, f64) {
        let esperadas = adversarios.enfrentar(&self.lado(time)).esperadas();
        let acordo = self.uso.as_ref().map_or(0.0, |uso| {
            PESO_DO_RANKING * uso.acordo(&time.ordem) + PESO_DOS_TALENTOS * uso.talentos_pesados.acordo(self.escolhidos(time), self.talentos.linhas.len())
        });
        ((1.0 - PESO_DO_RANKING) * esperadas / adversarios.quantos() as f64 + acordo + MUNDO_NA_FINAL * self.no_mundo(time) + self.aprendido(time), esperadas)
    }

    /// Os que mais vencem os times do ranking, com quantas lutas cada um venceria. Metade dos finalistas joga como
    /// o ranking e metade vem só da força; os primeiros ainda se ajustam lutando.
    fn vencedores(&self, desistiu: &(dyn Fn() -> bool + Sync)) -> Vec<(Time, f64)> {
        let Some(adversarios) = &self.adversarios else {
            return self.procurar(SUGESTOES, PARTIDAS, desistiu);
        };
        let achados = self.procurar(FINALISTAS, PARTIDAS, desistiu);
        let finalistas = achados.into_iter().map(|(time, _)| time).chain(self.fortes.iter().cloned());
        let mut finalistas: Vec<_> = finalistas.map(|time| (self.valor(&time, adversarios), time)).collect();
        // Empatados, fica o de nota maior, que vem antes.
        finalistas.sort_by(|a, b| b.0.0.total_cmp(&a.0.0));
        finalistas.truncate(AJUSTADOS);
        let mut achados = em_partes(&finalistas, |((valor, esperadas), time)| {
            let (mut valor, mut esperadas, mut time) = (*valor, *esperadas, time.clone());
            while !desistiu() {
                let vizinhos = self.vizinhos(&time).into_iter().map(|novo| (self.valor(&novo, adversarios), novo));
                match vizinhos.max_by(|a, b| a.0.0.total_cmp(&b.0.0)) {
                    Some(((maior, lutas), novo)) if maior > valor + 1e-9 => (valor, esperadas, time) = (maior, lutas, novo),
                    _ => break,
                }
            }
            (valor, esperadas, time)
        });
        achados.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut vistos: Vec<Vec<usize>> = Vec::new();
        achados.retain(|(_, _, time)| {
            let mut ninjas = time.ordem.to_vec();
            ninjas.sort_unstable();
            let novo = !vistos.contains(&ninjas);
            vistos.push(ninjas);
            novo
        });
        achados.into_iter().take(SUGESTOES).map(|(_, esperadas, time)| (time, esperadas)).collect()
    }

    fn procurar(&self, quantos: usize, voltas: usize, desistiu: &(dyn Fn() -> bool + Sync)) -> Vec<(Time, f64)> {
        let outros: Vec<_> = (0..self.disponiveis).filter(|&i| i != self.principal).collect();
        let mut partidas = Vec::new();
        // Cada ninja puxa a busca de pontos diferentes: um só às vezes para longe do melhor.
        for vez in 0..outros.len() * voltas {
            let mut ordem = vec![outros[vez % outros.len()]];
            // De 7 em 7 varia mais, mas nem sempre passa por todos.
            for passo in (1..outros.len()).map(|passo| passo * 7).chain(1..outros.len()) {
                let candidato = outros[(vez + passo) % outros.len()];
                if ordem.len() < TAMANHO_DO_TIME - 1
                    && ordem.iter().all(|&i| i != candidato && !self.unidades[i].mesma_pessoa(&self.unidades[candidato]))
                {
                    ordem.push(candidato);
                }
            }
            ordem.insert(vez / outros.len() % (ordem.len() + 1), self.principal);
            if let Ok(ordem) = ordem.try_into() {
                let talentos = self.talentos.linhas.iter().map(|linha| vez % linha.len().max(1)).collect();
                let ajuda = (self.ajudas.len() > 0).then(|| vez % self.ajudas.len());
                partidas.push(self.arrumar(Time { ordem, talentos, ajuda, esotericas: [true; TAMANHO_DO_TIME], invocacao: None }));
            }
        }
        let parte = partidas.len().div_ceil(LINHAS_DE_EXECUCAO).max(1);
        let mut achados: Vec<(Time, f64)> = std::thread::scope(|escopo| {
            let buscar = |times: &[Time]| {
                times.iter().take_while(|_| !desistiu()).map(|time| self.melhorar(time.clone())).collect::<Vec<_>>()
            };
            let partes: Vec<_> = partidas.chunks(parte).map(|times| escopo.spawn(move || buscar(times))).collect();
            partes.into_iter().flat_map(|parte| parte.join().unwrap()).collect()
        });
        achados.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut vistos: Vec<Vec<usize>> = Vec::new();
        achados.retain(|(time, nota)| {
            let mut ninjas = time.ordem.to_vec();
            ninjas.sort_unstable();
            let novo = *nota != 0.0 && !vistos.contains(&ninjas);
            if novo {
                vistos.push(ninjas);
            }
            novo
        });
        achados.truncate(quantos);
        achados
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Membro {
    /// Para aplicar no jogo.
    pub id: u32,
    pub nome: String,
    /// De 0 a 8, por linhas; a coluna da direita é a da frente.
    pub casa: usize,
    pub retrato: String,
}

/// Uma esotérica e as rodadas em que ela deve sair, a contar de 1.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Vez {
    pub nome: String,
    pub retrato: String,
    pub esoterica: String,
    pub rodadas: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Item {
    pub nome: String,
    pub icone: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Elo {
    pub quem: String,
    pub habilidade: Item,
    /// O estado em que o chefe fica, ou o combo.
    pub depois: String,
}

/// Em quantos times do ranking o ninja está.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Usado {
    pub nome: String,
    pub times: usize,
}

/// Contra quais times do ranking a comp ganha, sem dizer de quem eles são.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lutas {
    pub vitorias: usize,
    /// O mesmo com os atributos de verdade dos dois lados, se o servidor mandou.
    pub com_os_atributos: Option<usize>,
    pub times: Vec<Confronto>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Confronto {
    pub ninjas: Vec<String>,
    pub venceu: bool,
}

/// As lutas de verdade do jogador no PvP ou em uma patente do Ápice.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Historico {
    /// Quantas venceu das últimas, e quantas foram.
    pub recentes: [usize; 2],
    /// Do mais novo ao mais antigo.
    pub times: Vec<JaUsado>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct JaUsado {
    pub ninjas: Vec<String>,
    pub lutas: [usize; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Sugestao {
    /// Comparada com a melhor, que vale 100.
    pub nota: u32,
    pub perseguicoes_por_rodada: f64,
    /// De onde vem o dano, em %: esotérica, perseguição e ataque padrão.
    pub dano: [u32; 3],
    /// Os do time que o ranking usa, e quantos times ele tem. Vazio fora do PvP.
    pub usados: Vec<Usado>,
    pub times_do_ranking: usize,
    /// O que mais o jogador precisa saber.
    pub observacao: String,
    /// Quantas ele venceu e quantas lutou com este time no PvP ou na patente do Ápice, se já lutou.
    pub minhas_lutas: Option<[usize; 2]>,
    /// Só no PvP e no Ápice.
    pub historico: Option<Historico>,
    /// As lutas contra os times do ranking, só no PvP.
    pub placar: Option<Lutas>,
    /// Na ordem de ação.
    pub ninjas: Vec<Membro>,
    /// Na ordem de soltar.
    pub esotericas: Vec<Vez>,
    /// As que é melhor não soltar; vazio se não há.
    pub sobre_as_esotericas: String,
    pub talentos: Vec<Item>,
    /// A que persegue com o principal: a equipada ou, onde todas estão liberadas, a escolhida.
    pub invocacao: Option<Item>,
    pub sobre_a_invocacao: String,
    /// O que `en_aplicar` espera para deixar tudo pronto, separado por `;`: os números dos talentos, o da invocação onde a
    /// comp a escolhe, o nome da tática e o número da ajuda ninja.
    pub para_o_resto: String,
    pub tatica: Option<String>,
    /// O que a tática soma em cada casa, vazio nas que não ganham nada.
    pub casas: Vec<String>,
    /// O que a tática soma ao time, ou por que não há uma. Vazio antes de o nível liberar, como o da ajuda.
    pub sobre_a_tatica: String,
    /// O ninja da ajuda ninja que mais rende no nível de hoje.
    pub ajuda: Option<Item>,
    pub sobre_a_ajuda: String,
    /// O que vale evoluir, e quanto daria. Pode ser o mesmo.
    pub ajuda_evoluir: Option<Item>,
    pub sobre_evoluir: String,
    pub corrente: Vec<Elo>,
}

impl Sugestao {
    fn imagens(&self) -> impl Iterator<Item = &str> {
        let itens = self.talentos.iter().chain(&self.invocacao).chain(&self.ajuda).chain(&self.ajuda_evoluir).chain(self.corrente.iter().map(|elo| &elo.habilidade));
        self.ninjas.iter().map(|ninja| &*ninja.retrato).chain(itens.map(|item| &*item.icone))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Montagem {
    pub titulo: &'static str,
    /// O que faltou o jogo mandar, e por isso foi estimado.
    pub aviso: Option<String>,
    pub sugestoes: Vec<Sugestao>,
    /// Só na aba Evoluir, que não sugere times.
    pub evolucao: Option<evoluir::Evolucao>,
    /// Nas abas do padrão do ranking, Stack e PvP.
    pub padrao: Option<padrao::Padrao>,
}

impl Montagem {
    /// Os desenhos que a tela mostra.
    pub fn imagens(&self) -> impl Iterator<Item = &str> {
        self.sugestoes.iter().flat_map(Sugestao::imagens).chain(self.evolucao.iter().flat_map(evoluir::Evolucao::imagens)).chain(self.padrao.iter().flat_map(padrao::Padrao::imagens))
    }
}

const NENHUM_TIME: &str = "Nenhum time com seus ninjas causa dano aqui.";
const DE_NOVO: &str = "Feche esta tela e tente de novo; se repetir, abra antes a seção Ninjas e os Talentos do jogo.";
const DEPOIS_DA_LUTA: &str = "Durante a luta o app não pede nada ao jogo: tente de novo quando ela acabar.";

/// Os ninjas mais usados no ranking, em quantos times está cada um, e se o jogador tem.
fn mais_usados(fichas: &Fichas, ninjas: &[Ninja], times: &[TimeDoRanking]) -> String {
    let mut usos: Vec<(u32, usize)> = Vec::new();
    for time in times {
        let time: Vec<u32> = time.ninjas.iter().map(|(id, _)| *id).collect();
        for (_, id) in time.iter().enumerate().filter(|(i, id)| !time[..*i].contains(id)) {
            match usos.iter_mut().find(|(outro, _)| outro == id) {
                Some((_, vezes)) => *vezes += 1,
                None => usos.push((*id, 1)),
            }
        }
    }
    usos.sort_by_key(|(_, vezes)| std::cmp::Reverse(*vezes));
    let lista = usos.iter().filter_map(|(id, vezes)| {
        let tem = if ninjas.iter().any(|ninja| ninja.id == *id) { "você tem" } else { "falta" };
        Some(format!("{} {vezes} ({tem})", fichas.ninjas.get(id)?.nome))
    });
    let lista: Vec<_> = lista.take(MAIS_USADOS).collect();
    format!("Mais usados em {} times do ranking: {}.", times.len(), lista.join(", "))
}

pub fn montar(
    fichas: &Fichas,
    conta: Conta,
    aba: Aba,
    desistiu: &(dyn Fn() -> bool + Sync),
) -> Result<Montagem, String> {
    if aba == Aba::Evoluir {
        return evoluir::montar(fichas, conta, desistiu);
    }
    if aba == Aba::Apice {
        return apice::montar(fichas, conta, desistiu);
    }
    if aba == Aba::Exame {
        return exame::montar(fichas, conta, desistiu);
    }
    if aba == Aba::Padrao {
        return padrao::montar(fichas, &conta);
    }
    if aba == Aba::Stack {
        // Onde gastar não depende do ranking.
        let sem_ranking = |motivo| Montagem { titulo: "Stack", aviso: Some(motivo), sugestoes: Vec::new(), evolucao: None, padrao: Some(padrao::Padrao::default()) };
        let mut montagem = padrao::montar(fichas, &conta).unwrap_or_else(sem_ranking);
        montagem.titulo = "Stack";
        if let Some(padrao) = &mut montagem.padrao {
            padrao.alocar = Some(alocar::montar(fichas, &conta));
        }
        return Ok(montagem);
    }
    let registro = conta.registro.clone();
    let ranking = conta.ranking.clone().unwrap_or_default();
    let trios = padrao::trios_dele(&ranking, &conta.ninjas);
    // Os ninjas mais usados aparecem embaixo da comp.
    let padrao = if aba == Aba::Pvp { padrao::montar(fichas, &conta).ok().and_then(|montagem| montagem.padrao) } else { None };
    let (mut busca, mut aviso) = preparar(fichas, conta, &[], aba, desistiu)?;
    let sugestao = if aba == Aba::Pvp {
        let time = busca.a_do_pvp(&registro, &trios, desistiu).ok_or(NENHUM_TIME)?;
        let classe = principal(busca.unidades[busca.principal].id);
        let origem = padrao::de_quem(&ranking, &trios, busca.tres(&time), classe);
        if !origem.is_empty() {
            aviso = Some(aviso.map_or_else(|| origem.clone(), |aviso| format!("{origem} {aviso}")));
        }
        let mut sugestao = busca.descrever(&time, 1.0);
        sugestao.observacao = format!("{} {}", busca.contar_as_lutas(&time, &registro, PVP).trim(), sugestao.observacao);
        sugestao.minhas_lutas = busca.minhas_lutas(&time, &registro, PVP);
        sugestao.historico = Some(busca.historico(&registro, PVP));
        sugestao
    } else {
        busca.descrever(&busca.melhores(desistiu).first().ok_or(NENHUM_TIME)?.0, 1.0)
    };
    let sugestoes = vec![sugestao];
    let titulo = match aba {
        Aba::Pvp => "PvP",
        _ => aba.regra().titulo,
    };
    Ok(Montagem { titulo, aviso, sugestoes, evolucao: None, padrao })
}

/// A busca com tudo o que o jogador tem, e o que avisar. `emprestados` são ninjas que ele não tem: ficam de fora
/// da busca, mas dá para testar times com eles.
fn preparar<'a>(
    fichas: &'a Fichas,
    conta: Conta,
    emprestados: &[Ninja],
    aba: Aba,
    desistiu: &(dyn Fn() -> bool + Sync),
) -> Result<(Busca<'a>, Option<String>), String> {
    // Na aba Evoluir são várias buscas, e bastam mais curtas.
    let (voltas, aba) = if aba == Aba::Evoluir { (1, Aba::Pvp) } else { (PARTIDAS, aba) };
    let Conta { ninjas, formacao: _, talentos, taticas, ajudas, ranking, bolsa: _, recursos: _, invocacoes: _, apice: _, patente: _, exame: _, registro: _, em_luta } = conta;
    let tente = if em_luta { DEPOIS_DA_LUTA } else { DE_NOVO };
    let nivel = ninjas.iter().find(|ninja| principal(ninja.id).is_some()).map_or(1, |ninja| ninja.nivel);
    let ninjas = &ninjas[..];
    let escala = Escala::nova(fichas, ninjas);
    let mut unidades: Vec<Unidade> = Vec::new();
    for unidade in ninjas.iter().filter_map(|ninja| Unidade::nova(fichas, ninja, escala)) {
        // O jogo às vezes repete um ninja enquanto ele muda de lugar.
        let nova = unidades.iter().all(|outra| outra.id != unidade.id);
        // Fora da Força o time não depende de corrente.
        if nova && (principal(unidade.id).is_some() || aba != Aba::Forca || unidade.serve()) {
            unidades.push(unidade);
        }
    }
    let do_principal = unidades.iter().position(|unidade| principal(unidade.id).is_some());
    let do_principal = do_principal.ok_or_else(|| format!("O jogo ainda não mandou seu personagem. {tente}"))?;
    let disponiveis = unidades.len();
    unidades.extend(emprestados.iter().filter_map(|ninja| Unidade::nova(fichas, ninja, escala)));
    if disponiveis < TAMANHO_DO_TIME {
        return Err(format!("O jogo ainda não mandou seus ninjas. {tente}"));
    }
    let id = unidades[do_principal].id;
    let mut faltas = Vec::new();
    let estimados = ninjas.iter().filter(|ninja| ninja.ataque.is_none()).count();
    if estimados > 0 {
        faltas.push(format!("os atributos de {estimados} dos {} ninjas", ninjas.len()));
    }
    let talentos = talentos.unwrap_or_else(|| {
        faltas.push("quais talentos você já liberou".into());
        let linhas = principal(id).and_then(|id| fichas.talentos.get(&id)).into_iter().flatten().enumerate();
        let linhas = linhas.map(|(linha, ids)| {
            let ids = ids.iter().enumerate().filter(|(coluna, _)| nivel >= nivel_do_talento(linha, *coluna));
            ids.map(|(_, id)| *id).collect()
        });
        Talentos { linhas: linhas.collect(), invocacao: None }
    });
    let mut avisos: Vec<String> = Vec::new();
    if !faltas.is_empty() {
        avisos.push(format!("O jogo ainda não mandou {}: foi estimado.", faltas.join(" e ")));
    }
    if taticas.is_none() && nivel >= NIVEL_DAS_TATICAS {
        avisos.push("O jogo ainda não mandou suas táticas: ficaram de fora.".into());
    }
    if ajudas.is_none() && nivel >= NIVEL_DA_AJUDA {
        avisos.push("O jogo ainda não mandou sua ajuda ninja: ficou de fora.".into());
    }
    let ranking = ranking.filter(|_| aba == Aba::Pvp);
    if aba == Aba::Pvp && ranking.is_none() {
        avisos.push("Não deu para ver os times do ranking: vale só a simulação.".into());
    }
    if !avisos.is_empty() {
        avisos.push(tente.into());
    }
    let ranking = ranking.unwrap_or_default();
    let adversarios = duelo::Adversarios::novos(fichas, &ranking, nivel, escala);
    if !ranking.is_empty() {
        avisos.push(mais_usados(fichas, ninjas, &ranking));
    }
    // Tudo é contado duas vezes: um por time, que a folha mostra, e com o peso da posição, que decide.
    type Peso = fn(&TimeDoRanking) -> usize;
    let um_por_time: Peso = |_| 1;
    let contar = |peso: Peso| -> Vec<usize> {
        unidades.iter().map(|unidade| ranking.iter().filter(|time| time.tem(unidade.id)).map(peso).sum()).collect()
    };
    let (vezes, pesadas) = (contar(um_por_time), contar(TimeDoRanking::peso));
    let juntos = |peso: Peso| -> Vec<Vec<usize>> {
        let com = |a: &Unidade, b: &Unidade| ranking.iter().filter(|time| time.tem(a.id) && time.tem(b.id)).map(peso).sum();
        unidades.iter().map(|a| unidades.iter().map(|b| com(a, b)).collect()).collect()
    };
    let (duplas, duplas_pesadas) = (juntos(um_por_time), juntos(TimeDoRanking::peso));
    let nas_casas = |peso: Peso| -> Vec<Casas> {
        let da_unidade = |unidade: &Unidade| {
            let mut casas = Casas::default();
            for time in &ranking {
                if let Some(vezes) = time.casa(unidade.id).and_then(|casa| casas.0.get_mut(casa)) {
                    *vezes += peso(time);
                }
            }
            casas
        };
        unidades.iter().map(da_unidade).collect()
    };
    let (casas, casas_pesadas) = (nas_casas(um_por_time), nas_casas(TimeDoRanking::peso));
    let porque = |chegaram: Option<usize>, libera: u32, nenhuma: &str| match chegaram {
        _ if nivel < libera => String::new(),
        None => "O jogo não mandou.".to_owned(),
        Some(0) => "Você ainda não tem.".to_owned(),
        Some(quantas) => nenhuma.replace('#', &quantas.to_string()),
    };
    let sem_tatica = porque(taticas.as_ref().map(Vec::len), NIVEL_DAS_TATICAS, "Nenhuma das que você aprendeu (#) aumenta o dano deste time.");
    let sem_ajuda = porque(ajudas.as_ref().map(Vec::len), NIVEL_DA_AJUDA, "Nenhum dos que você liberou (#) aumenta o dano deste time.");
    let aviso = (!avisos.is_empty()).then(|| avisos.join(" "));
    let serve = |ajuda: &&'static Ajuda| matches!(aba, Aba::Forca | Aba::Raposa) || !ajuda.so_na_imune;
    let ajudas = ajudas.into_iter().flatten().filter_map(|(numero, nivel)| {
        let nivel = (nivel as usize).clamp(1, NIVEIS_DA_AJUDA) - 1;
        Some((ajuda_do(numero).filter(serve)?, nivel))
    });
    let ajudas = ajudas.collect();
    let taticas = taticas.unwrap_or_default();
    let maior_nivel = taticas.iter().map(|tatica| tatica.nivel).max().unwrap_or(1);
    let mut busca = Busca {
        aba,
        fichas,
        adversarios,
        unidades,
        disponiveis,
        principal: do_principal,
        talentos,
        taticas_iguais: taticas.iter().map(|tatica| tatica.no_nivel(maior_nivel)).collect(),
        taticas,
        ajudas,
        sem_tatica,
        sem_ajuda,
        uso: None,
        fortes: Vec::new(),
        mundo: Vec::new(),
        ajuda: Vec::new(),
        reprovados: Vec::new(),
    };
    // Dois da mesma pessoa não entram juntos.
    let mut maiores: Vec<usize> = Vec::new();
    let mut outros: Vec<_> = (0..vezes.len()).filter(|&i| i != do_principal).collect();
    outros.sort_by_key(|&i| std::cmp::Reverse(pesadas[i]));
    for i in outros {
        let nova = maiores.iter().all(|&outra| !busca.unidades[i].mesma_pessoa(&busca.unidades[outra]));
        if nova && maiores.len() < TAMANHO_DO_TIME - 1 {
            maiores.push(i);
        }
    }
    let maior = maiores.iter().map(|&i| pesadas[i]).sum();
    let usados: Vec<usize> = (0..vezes.len()).filter(|&i| i != do_principal && vezes[i] > 0).collect();
    let outra_pessoa = |a: usize, b: usize| !busca.unidades[a].mesma_pessoa(&busca.unidades[b]);
    let mut maior_dupla = 0;
    for (a, b) in pares(&usados).filter(|&(a, b)| outra_pessoa(a, b)) {
        let com = |&c: &usize| if c != a && c != b && outra_pessoa(a, c) && outra_pessoa(b, c) { duplas_pesadas[a][c] + duplas_pesadas[b][c] } else { 0 };
        maior_dupla = maior_dupla.max(duplas_pesadas[a][b] + usados.iter().map(com).max().unwrap_or(0));
    }
    let topo = TalentosDoTopo::novo(&ranking, principal(id), um_por_time);
    let talentos_pesados = TalentosDoTopo::novo(&ranking, principal(id), TimeDoRanking::peso);
    if maior > 0 || topo.times > 0 || casas.iter().any(|casas| casas.times() > 0) {
        // As duas partes da nota precisam da mesma escala.
        let sem_ranking = busca.procurar(FINALISTAS, voltas, desistiu);
        let maior_forca = sem_ranking.first().ok_or(NENHUM_TIME)?.1;
        busca.fortes = sem_ranking.into_iter().map(|(time, _)| time).collect();
        busca.mundo = busca.unidades.iter().map(|unidade| meta::META.forca_de(unidade.id)).collect();
        let modelos = ranking.iter().filter_map(|time| Modelo::novo(time, &busca.unidades)).collect();
        busca.uso = Some(Uso {
            vezes,
            pesadas,
            times: ranking.len(),
            maior,
            maior_forca,
            duplas,
            duplas_pesadas,
            maior_dupla,
            casas,
            casas_pesadas,
            talentos: topo,
            talentos_pesados,
            modelos,
        });
        busca.fortes = std::mem::take(&mut busca.fortes).into_iter().map(|time| busca.arrumar(time)).collect();
    }
    Ok((busca, aviso))
}

/// O mesmo para cada um, dividido entre as linhas de execução e na mesma ordem.
fn em_partes<T: Sync, R: Send>(todos: &[T], fazer: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let fazer = &fazer;
    let feitos: Vec<Vec<(usize, R)>> = std::thread::scope(|escopo| {
        // Intercalados: os vizinhos na lista costumam demorar parecido.
        let partes: Vec<_> = (0..LINHAS_DE_EXECUCAO).map(|inicio| {
            let parte = todos.iter().enumerate().skip(inicio).step_by(LINHAS_DE_EXECUCAO);
            escopo.spawn(move || parte.map(|(i, um)| (i, fazer(um))).collect())
        }).collect();
        partes.into_iter().map(|parte| parte.join().unwrap()).collect()
    });
    let mut feitos: Vec<_> = feitos.into_iter().flatten().collect();
    feitos.sort_by_key(|(i, _)| *i);
    feitos.into_iter().map(|(_, feito)| feito).collect()
}

fn retrato(id: u32) -> String {
    format!("assets/battle/role/head_110_100/{id}.png")
}

fn item(habilidade: &Habilidade) -> Item {
    Item { nome: habilidade.nome.clone(), icone: format!("assets/skill/40/{}.png", habilidade.icone) }
}

impl Busca<'_> {
    /// Qual esotérica soltar primeiro e em que rodadas, e o que dizer das que é melhor guardar.
    fn guia(&self, time: &Time, soltaram: &[u16; TAMANHO_DO_TIME]) -> (Vec<Vez>, String) {
        let habilidades = self.habilidades(time);
        let (mut vezes, mut guardam) = (Vec::new(), Vec::new());
        for (posicao, &quem) in time.ordem.iter().enumerate() {
            let Some(esoterica) = habilidades[posicao].iter().find(|h| h.tipo == 2) else {
                continue;
            };
            let nome = if quem == self.principal { "Seu personagem" } else { self.unidades[quem].nome };
            let rodadas = 0..self.aba.regra().rodadas;
            let rodadas: Vec<usize> = rodadas.filter(|rodada| soltaram[posicao] >> rodada & 1 == 1).map(|rodada| rodada + 1).collect();
            let Some(&primeira) = rodadas.first() else {
                guardam.push(nome);
                continue;
            };
            let vez = Vez { nome: nome.to_owned(), retrato: retrato(self.unidades[quem].id), esoterica: esoterica.nome.clone(), rodadas };
            // As imediatas saem antes de qualquer ataque da rodada.
            vezes.push(((primeira, !esoterica.imediata, posicao), vez));
        }
        vezes.sort_by_key(|(quando, _)| *quando);
        let sobre = match &guardam[..] {
            [] => String::new(),
            nomes => format!("Não solte a de: {}. O chakra rende mais nas outras.", nomes.join(", ")),
        };
        (vezes.into_iter().map(|(_, vez)| vez).collect(), sobre)
    }

    fn descrever(&self, time: &Time, nota: f64) -> Sugestao {
        let nome = |posicao: usize| match time.ordem[posicao] {
            quem if quem == self.principal => "Seu personagem",
            quem => self.unidades[quem].nome,
        };
        let habilidades = self.habilidades(time);
        let resultado = self.lutar(time);
        let (esotericas, sobre_as_esotericas) = self.guia(time, &resultado.soltaram);
        let postos = self.postar(&self.taticas, time, &resultado);
        // Sem ganho, a folha diz que nenhuma serve.
        let com_ajuda = |ajuda| self.dano(&Time { ajuda, ..time.clone() });
        let (dano, sem_ajuda) = (com_ajuda(time.ajuda), com_ajuda(None));
        let ajuda = time.ajuda.filter(|_| dano > sem_ajuda).and_then(|i| self.ajudas.get(i));
        let corrente = resultado.corrente.iter().map(|passo| Elo {
            quem: nome(passo.quem).to_owned(),
            habilidade: item(habilidades[passo.quem][passo.habilidade]),
            depois: match nome_do_estado(passo.estado) {
                "" => format!("{} de combo", passo.combo),
                estado => estado.to_owned(),
            },
        });
        let ninjas = (0..TAMANHO_DO_TIME).map(|posicao| {
            Membro {
                id: self.unidades[time.ordem[posicao]].id,
                nome: nome(posicao).to_owned(),
                casa: postos.casas[posicao],
                retrato: retrato(self.unidades[time.ordem[posicao]].id),
            }
        });
        let talentos = self.talentos.linhas.iter().zip(&time.talentos).filter_map(|(linha, &i)| linha.get(i));
        let invocacao = time.invocacao.or(self.talentos.invocacao).and_then(|id| self.fichas.habilidades.get(&id));
        let por_rodada = f64::from(resultado.perseguicoes) / self.aba.regra().rodadas as f64;
        let usados = self.uso.iter().flat_map(|uso| {
            let usados = time.ordem.iter().filter(|&&quem| uso.vezes[quem] > 0);
            usados.map(|&quem| Usado { nome: self.unidades[quem].nome.to_owned(), times: uso.vezes[quem] })
        });
        let do_ranking = self.uso.as_ref().map_or(String::new(), |uso| {
            let nas_casas = time.ordem.iter().zip(postos.casas).enumerate().filter_map(|(posicao, (&quem, casa))| {
                let casas = &uso.casas[quem];
                (casas.times() > 0).then(|| format!("{} {} de {}", nome(posicao), casas.0[casa], casas.times()))
            });
            let nas_casas: Vec<_> = nas_casas.collect();
            let mut texto = String::new();
            let juntos = pares(&time.ordem).filter(|&(a, b)| uso.duplas[a][b] > 0);
            let juntos = juntos.map(|(a, b)| format!("{} e {} {}", self.unidades[a].nome, self.unidades[b].nome, uso.duplas[a][b]));
            let juntos: Vec<_> = juntos.collect();
            if !juntos.is_empty() {
                texto += &format!(" Jogam juntos no ranking: {}.", juntos.join(", "));
            }
            if let Some(copia) = self.copiar_do_topo(&time.ordem) {
                texto += &if copia.iguais == TAMANHO_DO_TIME - 1 {
                    let classe = if copia.da_classe { " e a sua classe" } else { "" };
                    let quantos = if copia.times == 1 { "1 time usa".to_owned() } else { format!("{} times usam", copia.times) };
                    format!(" As casas são cópia de um time do ranking com estes três ninjas{classe} ({quantos} os três).")
                } else {
                    " Nenhum time do ranking usa estes três juntos: as casas seguem o mais parecido.".to_owned()
                };
            }
            if !nas_casas.is_empty() {
                texto += &format!(" Na mesma casa no ranking: {}.", nas_casas.join(", "));
            }
            // Só os fortes: um tier baixo lá fora não diz que o ninja é ruim neste servidor.
            let fortes = time.ordem.iter().filter_map(|&quem| Some((self.unidades[quem].nome, *self.mundo.get(quem)?)));
            texto += &meta::tiers(fortes.filter(|(_, forca)| *forca >= meta::FORTE));
            texto += if self.da_classe(time) { meta::DA_CLASSE } else { "" };
            texto + &self.talentos_do_topo(uso, time)
        });
        let mut sobre_a_tatica = match postos.tatica {
            Some(i) => format!("Nível {}: {}.", self.taticas[i].nivel, self.taticas[i].no_time(&postos.casas)),
            None => self.sem_tatica.clone(),
        };
        let ideal = self.postar(&self.taticas_iguais, time, &resultado);
        if let Some(i) = ideal.tatica {
            let (melhor, ganho) = (&self.taticas_iguais[i], (resultado.dano + ideal.ganho) / dano);
            if postos.tatica == Some(i) && self.taticas.len() > 1 {
                sobre_a_tatica += " É a melhor das suas para este time mesmo com todas no mesmo nível.";
            } else if postos.tatica != Some(i) && ganho >= VALE_EVOLUIR {
                let (porcentagem, hoje) = ((ganho - 1.0) * 100.0, self.taticas[i].nivel);
                let do_que = if self.aba == Aba::Pvp { "força" } else { "dano" };
                sobre_a_tatica +=
                    &format!(" Para evoluir: {} no nível {} daria +{porcentagem:.0}% de {do_que} (hoje está no {hoje}).", melhor.nome, melhor.nivel);
            }
        }
        // A que renderia mais se todas estivessem no nível máximo.
        let no_maximo = self.ajudas.iter().map(|(ajuda, nivel)| {
            let resultado = self.lutar_com(time, &ajuda.niveis[NIVEIS_DA_AJUDA - 1]);
            (*ajuda, *nivel, (resultado.dano + self.postar(&self.taticas, time, &resultado).ganho) / dano)
        });
        let ideal = no_maximo.max_by(|a, b| a.2.total_cmp(&b.2));
        let evoluir = ideal.filter(|(_, nivel, ganho)| nivel + 1 < NIVEIS_DA_AJUDA && *ganho >= VALE_EVOLUIR);
        let sobre_a_ajuda = match ajuda {
            None if evoluir.is_some() => "Nenhuma das suas aumenta o dano deste time no nível de hoje.".into(),
            None => self.sem_ajuda.clone(),
            Some((_, nivel)) if nivel + 1 == NIVEIS_DA_AJUDA && evoluir.is_some() => "A que mais rende hoje, já no nível máximo.".into(),
            Some((_, nivel)) if nivel + 1 == NIVEIS_DA_AJUDA => {
                "A que mais rende, já no nível máximo: nenhuma das outras que você liberou vale evoluir para este time.".into()
            }
            Some((_, nivel)) => format!("A que mais rende hoje, no nível {}.", nivel + 1),
        };
        let (ajuda_evoluir, sobre_evoluir) = match evoluir {
            None => (None, String::new()),
            Some((melhor, nivel, ganho)) => {
                let mesma = ajuda.is_some_and(|(ajuda, _)| ajuda.id == melhor.id);
                let do_que = if self.aba == Aba::Pvp { "força" } else { "dano" };
                let quem = if mesma { "Ela mesma" } else { "Ela" };
                let texto = format!("{quem} no nível {NIVEIS_DA_AJUDA} daria +{:.0}% de {do_que} (hoje está no {}).", (ganho - 1.0) * 100.0, nivel + 1);
                (Some(Item { nome: melhor.nome.clone(), icone: retrato(melhor.id) }), texto)
            }
        };
        let placar = self.adversarios.as_ref().map(|adversarios| {
            let lado = self.lado(time);
            let placar = adversarios.enfrentar(&lado);
            let times = placar.margens.iter().enumerate();
            Lutas {
                vitorias: placar.vitorias(),
                com_os_atributos: adversarios.enfrentar_os_reais(&lado).map(|placar| placar.vitorias()),
                times: times.map(|(i, margem)| Confronto { ninjas: adversarios.nomes(i), venceu: *margem > 0.0 }).collect(),
            }
        });
        let parte = |tipo: usize| (resultado.por_tipo[tipo] * 100.0 / resultado.dano).round() as u32;
        Sugestao {
            nota: (nota * 100.0).round() as u32,
            perseguicoes_por_rodada: por_rodada,
            dano: [parte(2), parte(1), parte(0)],
            usados: usados.collect(),
            times_do_ranking: self.uso.as_ref().map_or(0, |uso| uso.times),
            observacao: format!("{}{do_ranking}", self.aba.regra().recado),
            minhas_lutas: None,
            historico: None,
            placar,
            ninjas: ninjas.collect(),
            esotericas,
            sobre_as_esotericas,
            para_o_resto: {
                let ids: Vec<_> = self.escolhidos(time).map(|id| id.to_string()).collect();
                let numero = |numero: Option<u32>| numero.map_or(String::new(), |numero| numero.to_string());
                let nome = postos.tatica.map_or("", |i| &self.taticas[i].nome);
                format!("{};{};{nome};{}", ids.join(","), numero(time.invocacao), numero(ajuda.map(|(ajuda, _)| ajuda.numero)))
            },
            talentos: talentos.filter_map(|id| self.fichas.habilidades.get(id)).map(item).collect(),
            sobre_a_invocacao: match invocacao {
                Some(_) if time.invocacao.is_some() => "Todas estão liberadas aqui: esta é a que mais rende neste time.",
                Some(_) => "A que você tem equipada.",
                None => "O jogo não mandou nenhuma equipada: ficou fora da conta.",
            }.into(),
            invocacao: invocacao.map(item),
            tatica: postos.tatica.map(|i| self.taticas[i].nome.clone()),
            casas: postos.tatica.map_or_else(Vec::new, |i| self.taticas[i].casas.iter().map(Aumento::texto).collect()),
            sobre_a_tatica,
            sobre_a_ajuda,
            ajuda_evoluir,
            sobre_evoluir,
            ajuda: ajuda.map(|(ajuda, _)| Item { nome: ajuda.nome.clone(), icone: retrato(ajuda.id) }),
            corrente: corrente.collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sabe_o_que_machuca_e_quantos_acerta() {
        for (texto, dano, quantos) in [
            ("causa danos e 4 combo até 3 unidades", true, 3),
            ("ataques até 5 unidades na formação do oponente, causas 5 combo", true, 5),
            ("causa danos e 10 combo a todas as unidades na formação do oponente", true, 9),
            ("danifique toda a formação e causa do oponente queimadura.", true, 9),
            ("ataca uma unidade aleatória no campo do oponente", true, 1),
            ("ataques até 3 unidades em uma linha aleatória no campo do oponente", true, 3),
            ("attacks a random row of opponent units and causes flying thunder mark.", true, 3),
            ("ataques 3-5 unidades na formação do oponente e causas caos para 1 unidade aleatória.", true, 5),
            ("causa danos ao ninjutsu bombardeando toda a equipe do oponente", true, 9),
            ("gera 2 clones com base nos atributos da unidade original. os clones não atacarão.", false, 1),
            ("cura 3 membros da equipe com a saúde mais baixa", false, 1),
            ("invoca 2 clones das sombras.", false, 1),
            ("gera um escudo para a unidade selecionada e reduz o dano em 20%", false, 1),
            ("causa danos a uma unidade. cura todas as unidades da sua equipe", true, 1),
        ] {
            assert_eq!((machuca(texto), alvos(texto)), (dano, quantos), "{texto}");
        }
    }

    /// Cada aba escolhe quem bate com o que ela aumenta.
    #[test]
    fn cada_aba_monta_o_seu_time() {
        let habilidades = [(1, 0, 1, 0), (2, 1, 0, 2), (6, 0, 0, 0), (7, 2, 0, 0)];
        let ninjas: [(u32, &str, &[u32]); 8] = [
            (10_000_101, "", &[]), (20, "P1", &[2]), (21, "P2", &[2]), (22, "P3", &[2]),
            (30, "E1", &[7]), (31, "E2", &[7]), (32, "E3", &[7]), (40, "A1", &[6]),
        ];
        let fichas = fichas(&habilidades, &ninjas, &[1]);
        let ids = ninjas.map(|(id, ..)| id);
        let nomes = |aba| {
            let montagem = montar(&fichas, conta(meus(&ids)), aba, &|| false).unwrap();
            let melhor = montagem.sugestoes[0].clone();
            // Cada parte é arredondada sozinha.
            assert!((99..=101).contains(&melhor.dano.iter().sum::<u32>()), "{:?}", melhor.dano);
            assert!(melhor.usados.is_empty() && melhor.times_do_ranking == 0);
            melhor.ninjas.into_iter().map(|ninja| ninja.nome).collect::<Vec<_>>()
        };
        assert_eq!(nomes(Aba::Forca).iter().filter(|nome| nome.starts_with('P')).count(), 3);
        assert_eq!(nomes(Aba::Coracao).iter().filter(|nome| nome.starts_with('E')).count(), 3);
        assert!(nomes(Aba::Vontade).contains(&"A1".to_owned()));
        assert_eq!([0, 1, 2, 3, 4, 5, 6, 7, 8].map(|n| Aba::nova(n) as usize), [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        // Quem troca de aba não espera a busca da outra.
        assert!(montar(&fichas, conta(meus(&ids)), Aba::Pvp, &|| true).is_err());
    }

    /// Cada patente respeita o seu limite, e quem é forte mas não cabe só entra quando cabe.
    #[test]
    fn no_apice_o_time_cabe_nas_fichas() {
        let ninjas: [(u32, &str, &[u32]); 8] = [
            (10_000_101, "", &[]), (20, "A", &[6]), (30, "B", &[6]), (40, "C", &[6]),
            (50, "D", &[6]), (60, "E", &[6]), (70, "F", &[6]), (80, "Forte", &[6]),
        ];
        let mut fichas = fichas(&HABILIDADES, &ninjas, &[6]);
        let precos = [0, 4, 4, 4, 4, 6, 6, 11];
        let invocacao = |id: u32| Habilidade { id, nome: format!("H{id}"), ..habilidade(1) };
        // A equipada persegue o que ninguém causa; a outra segue os ataques.
        fichas.habilidades.insert(20_000_621, invocacao(20_000_621));
        fichas.habilidades.insert(20_000_640, Habilidade { persegue: BAIXA | ALTA | QUEDA | REPULSA, alvos: 4, vezes: 2, rende: [4.0; REGRAS.len()], ..invocacao(20_000_640) });
        let com_forca = |mut ninja: Ninja, preco: u32| {
            let forca = 1000.0 * f64::from(preco.max(1));
            (ninja.ataque, ninja.ninjutsu, ninja.vida) = (Some(forca), Some(forca), Some(100.0));
            (ninja.defesa, ninja.resistencia) = (Some(500.0), Some(500.0));
            (ninja, preco)
        };
        let lista = meus(&ninjas.map(|(id, ..)| id)).into_iter().zip(precos).map(|(ninja, preco)| com_forca(ninja, preco));
        let minha = Conta { apice: Some(lista.collect()), ..conta(Vec::new()) };
        // Só a patente escolhida é montada. O que a conta tem e o evento não usa fica de fora, e o ranking não conta.
        let minha = Conta {
            taticas: Some(vec![tatica("T", 2, 1, 50.0)]),
            ajudas: Some(ajudas().keys().map(|numero| (*numero, 8)).collect()),
            talentos: Some(Talentos { linhas: vec![vec![1]], invocacao: Some(20_000_621) }),
            ranking: Some(vec![sem_casas(vec![20, 30, 40]); 3]),
            ..minha
        };
        let times: Vec<_> = [(14, "Genin"), (17, "Chunin"), (20, "Jonin"), (23, "Kage"), (26, "Super Kage"), (30, "Sábio")].into_iter().enumerate().map(|(patente, (limite, nome))| {
            let montagem = montar(&fichas, Conta { patente, ..minha.clone() }, Aba::Apice, &|| false).unwrap();
            assert_eq!(montagem.titulo, format!("Teste do Ápice · {nome}"));
            assert_eq!(montagem.sugestoes.len(), 1);
            for sugestao in &montagem.sugestoes {
                let preco = |nome: &str| ninjas.iter().position(|(_, outro, _)| *outro == nome).map_or(0, |i| precos[i]);
                let gasto: u32 = sugestao.ninjas.iter().map(|ninja| preco(&ninja.nome)).sum();
                assert!(gasto <= limite, "{gasto} de {limite}");
                assert!(sugestao.observacao.contains(&format!("de {limite} fichas")), "{}", sugestao.observacao);
                assert_eq!((&sugestao.tatica, &sugestao.ajuda, &sugestao.ajuda_evoluir), (&None, &None, &None));
                assert!(sugestao.casas.is_empty() && sugestao.sobre_a_tatica.is_empty() && sugestao.sobre_a_ajuda.is_empty());
                assert!(sugestao.usados.is_empty() && sugestao.times_do_ranking == 0 && sugestao.placar.is_none());
                assert!(!sugestao.observacao.contains("ranking") && sugestao.talentos.len() == 1);
                // Todas estão liberadas: entra a que rende, e não a equipada.
                assert_eq!(sugestao.invocacao.as_ref().map(|item| &*item.nome), Some("H20000640"));
                assert!(sugestao.sobre_a_invocacao.starts_with("Todas estão liberadas"));
            }
            montagem.sugestoes[0].clone()
        }).collect();
        let com_o_forte = |i: usize| times[i].ninjas.iter().any(|ninja| ninja.nome == "Forte");
        assert!(!com_o_forte(0) && com_o_forte(5));
        assert!(!Aba::Apice.com_ranking());
        // O que as lutas dele ensinam muda o time.
        let com = |lutas: &[(usize, [u32; 3], &[u32], bool)]| {
            let registro = Registro::de_teste(lutas);
            let sugestao = montar(&fichas, Conta { patente: 5, registro, ..minha.clone() }, Aba::Apice, &|| false).unwrap().sugestoes.remove(0);
            let mut nomes: Vec<_> = sugestao.ninjas.iter().map(|ninja| ninja.nome.clone()).filter(|nome| ninjas.iter().any(|(_, outro, _)| !outro.is_empty() && outro == nome)).collect();
            nomes.sort();
            (nomes, sugestao.observacao)
        };
        let id = |nome: &str| ninjas.iter().find(|(_, outro, _)| *outro == nome).unwrap().0;
        let (primeiro, texto) = com(&[]);
        assert!(texto.contains("ainda não lutou com este time"), "{texto}");
        let dele: [u32; 3] = std::array::from_fn(|i| id(&primeiro[i]));
        // Perdeu duas: outro time, e o que perdeu não volta.
        let (novo, texto) = com(&[(5, dele, &[], false), (5, dele, &[], false)]);
        assert!(novo != primeiro && texto.contains("Time novo"), "{novo:?} {texto}");
        // Venceu com um fraco: continua com ele, mesmo que a simulação prefira outro, e só naquela patente.
        let (mantido, texto) = com(&[(5, [20, 30, 40], &[], true), (5, [20, 30, 40], &[], false)]);
        assert_eq!(mantido, ["A", "B", "C"]);
        assert!(texto.contains("você venceu 1 de 2 lutas"), "{texto}");
        assert_ne!(com(&[(0, [20, 30, 40], &[], true)]).0, ["A", "B", "C"]);
        // O forte perde com qualquer colega: sai do time, e a folha diz por quê.
        let (sem_ele, texto) = com(&[
            (5, [20, 30, 80], &[], false), (5, [20, 40, 80], &[], false), (5, [30, 50, 80], &[], false), (5, [40, 50, 80], &[], false),
            (5, [50, 60, 80], &[], false), (5, [20, 60, 80], &[], false), (4, [20, 30, 50], &[], true), (4, [20, 40, 60], &[], true),
        ]);
        assert!(!sem_ele.contains(&"Forte".to_owned()) && texto.contains("Quem mais atrapalha é Forte"), "{sem_ele:?} {texto}");
        // Sem a lista do evento não dá para adivinhar os preços.
        let erro = montar(&fichas, Conta { apice: None, ..minha }, Aba::Apice, &|| false).unwrap_err();
        assert!(erro.contains("Teste do Ápice"), "{erro}");
    }

    /// Vem uma comp só, e outra quando ela perde demais. Sem o ranking, fica a que ele já provou.
    #[test]
    fn no_pvp_aprende_com_as_lutas_dele() {
        let ninjas: [(u32, &str, &[u32]); 7] = [
            (10_000_101, "", &[]), (20, "A", &[6]), (30, "B", &[6]), (40, "C", &[6]), (50, "D", &[6]), (60, "E", &[6]), (70, "F", &[6]),
        ];
        let fichas = fichas(&HABILIDADES, &ninjas, &[6]);
        let mut meus = meus(&ninjas.map(|(id, ..)| id));
        for (i, ninja) in meus.iter_mut().enumerate() {
            ninja.vida = Some(100.0 + 10.0 * i as f64);
        }
        for ranking in [None, Some(vec![sem_casas(vec![20, 30, 40]); 5])] {
            let com = |lutas: &[(usize, [u32; 3], &[u32], bool)]| {
                let conta = Conta { registro: Registro::de_teste(lutas), ranking: ranking.clone(), ..conta(meus.clone()) };
                let montagem = montar(&fichas, conta, Aba::Pvp, &|| false).unwrap();
                assert_eq!(montagem.sugestoes.len(), 1);
                let sugestao = montagem.sugestoes[0].clone();
                let mut ids: Vec<u32> = sugestao.ninjas.iter().filter_map(|membro| ninjas[1..].iter().find(|(_, nome, _)| *nome == membro.nome)).map(|(id, ..)| *id).collect();
                ids.sort_unstable();
                (<[u32; 3]>::try_from(ids).unwrap(), sugestao)
            };
            let (primeiro, sugestao) = com(&[]);
            assert!(sugestao.minhas_lutas.is_none() && sugestao.observacao.starts_with("Você ainda não lutou"), "{}", sugestao.observacao);
            let (novo, _) = com(&[(PVP, primeiro, &[], false), (PVP, primeiro, &[], false)]);
            assert_ne!(novo, primeiro);
            let outro = if primeiro == [50, 60, 70] { [20, 30, 40] } else { [50, 60, 70] };
            let (mantido, sugestao) = com(&[(PVP, outro, &[], true), (PVP, outro, &[], false)]);
            // Com o ranking à mão, um time fora dele não é mantido nem vencendo.
            let espera = if ranking.is_none() { (outro, Some([1, 2])) } else { (primeiro, None) };
            assert_eq!((mantido, sugestao.minhas_lutas), espera);
            // As do Ápice não contam aqui, e um time com um ninja que ele não tem não volta.
            assert_eq!(com(&[(1, outro, &[], true)]).0, primeiro);
            assert!(com(&[(PVP, [20, 30, 99], &[], true)]).1.minhas_lutas.is_none());
        }
    }

    /// A comp é o trio mais forte do ranking que ele tem, mesmo que a simulação e os atributos dele prefiram outro.
    #[test]
    fn a_comp_do_pvp_e_o_padrao_do_ranking() {
        let ninjas: [(u32, &str, &[u32]); 8] = [
            (10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[3]), (40, "C", &[4]), (50, "D", &[6]), (60, "E", &[6]), (70, "F", &[6]), (80, "G", &[6]),
        ];
        let fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        let mut meus = fortes(&ninjas.map(|(id, ..)| id)[..7]);
        meus[1..4].iter_mut().for_each(|ninja| (ninja.ataque, ninja.vida) = (Some(9000.0), Some(90000.0)));
        // O primeiro usa o G, que ele não tem; o do 2º e o do 30º ele tem.
        let time = |posicao: u32, ninjas: [u32; 3]| TimeDoRanking { posicao, ..topo_com(ninjas, &[]).remove(0) };
        let ranking = vec![time(1, [80, 50, 60]), time(2, [50, 60, 70]), time(30, [20, 50, 60])];
        let com = |lutas: &[(usize, [u32; 3], &[u32], bool)]| {
            let conta = Conta { registro: Registro::de_teste(lutas), ranking: Some(ranking.clone()), ..conta(meus.clone()) };
            let montagem = montar(&fichas, conta, Aba::Pvp, &|| false).unwrap();
            let mut nomes: Vec<String> = montagem.sugestoes[0].ninjas.iter().map(|ninja| ninja.nome.clone()).filter(|nome| nome.len() == 1).collect();
            nomes.sort_unstable();
            (nomes.concat(), montagem.sugestoes[0].historico.clone().unwrap())
        };
        assert_eq!(com(&[]).0, "DEF");
        // Vencer com um time de fora do ranking não o traz de volta.
        let (nomes, historico) = com(&[(PVP, [20, 30, 40], &[], true), (PVP, [20, 30, 40], &[], true)]);
        assert_eq!((&*nomes, historico.recentes, historico.times[0].lutas), ("DEF", [2, 2], [2, 2]));
        // Perder demais com o primeiro passa para o próximo do ranking, e o que já vence fica.
        assert_eq!(com(&[(PVP, [50, 60, 70], &[], false), (PVP, [50, 60, 70], &[], false)]).0, "ADE");
        assert_eq!(com(&[(PVP, [20, 50, 60], &[], true)]).0, "ADE");
    }

    /// Vale a comp do mais bem colocado com o principal do jogador, mesmo que outra seja mais usada ou já tenha vencido.
    #[test]
    fn no_pvp_a_comp_e_a_de_quem_usa_o_mesmo_principal() {
        let ninjas: [(u32, &str, &[u32]); 9] = [
            (10_000_101, "", &[]), (10_000_201, "", &[]), (20, "A", &[2]), (30, "B", &[3]), (40, "C", &[4]), (50, "D", &[6]), (60, "E", &[6]), (70, "F", &[6]), (80, "G", &[6]),
        ];
        let fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        let time = |posicao: u32, classe: u32, ninjas: [u32; 3]| TimeDoRanking { posicao, principal: Some((classe, Some(2))), ..topo_com(ninjas, &[]).remove(0) };
        let (azul, rubro) = (10_000_101, 10_000_201);
        // O 1º usa o G, que ele não tem.
        let ranking = vec![time(1, rubro, [80, 50, 60]), time(2, azul, [50, 60, 70]), time(3, azul, [50, 60, 70]), time(12, rubro, [20, 50, 60]), time(9, rubro, [20, 30, 40])];
        let com = |meu: u32, lutas: &[(usize, [u32; 3], &[u32], bool)]| {
            // O visual do principal não muda a classe.
            let conta = Conta { registro: Registro::de_teste(lutas), ranking: Some(ranking.clone()), ..conta(fortes(&[meu, 20, 30, 40, 50, 60, 70])) };
            let montagem = montar(&fichas, conta, Aba::Pvp, &|| false).unwrap();
            assert_eq!(montagem.padrao.unwrap().times, 5);
            let mut nomes: Vec<String> = montagem.sugestoes[0].ninjas.iter().map(|ninja| ninja.nome.clone()).filter(|nome| nome.len() == 1).collect();
            nomes.sort_unstable();
            (nomes.concat(), montagem.aviso.unwrap())
        };
        assert_eq!(com(azul, &[]).0, "DEF");
        let (nomes, aviso) = com(rubro, &[(PVP, [50, 60, 70], &[], true), (PVP, [50, 60, 70], &[], true)]);
        assert_eq!(nomes, "ABC");
        assert!(aviso.starts_with("Mesmos ninjas que o 9º do ranking, que usa o seu principal."), "{aviso}");
        // Perdendo demais, passa para o próximo do mesmo principal.
        assert_eq!(com(rubro, &[(PVP, [20, 30, 40], &[], false), (PVP, [20, 30, 40], &[], false)]).0, "ADE");
        // Sem nenhuma do principal dele, serve a de outro, e a tela diz.
        let (nomes, aviso) = com(10_000_101, &[(PVP, [50, 60, 70], &[], false), (PVP, [50, 60, 70], &[], false)]);
        assert_ne!(nomes, "DEF");
        assert!(aviso.starts_with("Os times com o seu principal perderam demais"), "{aviso}");
    }

    #[test]
    fn no_pvp_a_vida_tambem_conta() {
        let ninjas: [(u32, &str, &[u32]); 5] =
            [(10_000_101, "", &[]), (20, "A", &[6]), (30, "B", &[6]), (40, "C", &[6]), (50, "D", &[6])];
        let fichas = fichas(&HABILIDADES, &ninjas, &[6]);
        let mut meus = meus(&ninjas.map(|(id, ..)| id));
        meus.iter_mut().for_each(|ninja| ninja.vida = Some(100.0));
        meus[2].vida = Some(10.0);
        let montagem = montar(&fichas, conta(meus), Aba::Pvp, &|| false).unwrap();
        assert!(montagem.sugestoes[0].ninjas.iter().all(|ninja| ninja.nome != "B"));
        assert!(montagem.titulo.starts_with("PvP"));
    }

    fn sem_casas(ids: Vec<u32>) -> TimeDoRanking {
        TimeDoRanking { ninjas: ids.into_iter().map(|id| (id, None)).collect(), ..TimeDoRanking::default() }
    }

    /// Três populares que ninguém junta perdem para um trio que joga junto.
    #[test]
    fn no_pvp_vale_quem_joga_junto() {
        let ninjas: [(u32, &str, &[u32]); 6] =
            [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[2]), (40, "C", &[2]), (50, "D", &[2]), (60, "E", &[2])];
        let fichas = fichas(&HABILIDADES, &ninjas, &[1]);
        let mut minha = conta(meus(&ninjas.map(|(id, ..)| id)));
        minha.ninjas.iter_mut().for_each(|ninja| (ninja.ataque, ninja.vida) = (Some(100.0), Some(100.0)));
        // D e E aparecem mais, cada um com ninjas que o jogador não tem.
        let mut ranking = vec![sem_casas(vec![20, 30, 40]); 3];
        ranking.extend(vec![sem_casas(vec![50, 70, 71]); 4]);
        ranking.extend(vec![sem_casas(vec![60, 72, 73]); 4]);
        minha.ranking = Some(ranking);
        let melhor = &montar(&fichas, minha, Aba::Pvp, &|| false).unwrap().sugestoes[0];
        let mut nomes: Vec<_> = melhor.ninjas.iter().map(|ninja| &*ninja.nome).collect();
        nomes.sort_unstable();
        assert_eq!(nomes, ["A", "B", "C", "Seu personagem"]);
        assert!(melhor.observacao.contains("Jogam juntos no ranking: ") && melhor.observacao.contains(" 3"), "{}", melhor.observacao);
    }

    #[test]
    fn no_pvp_as_casas_seguem_o_ranking() {
        let ninjas: [(u32, &str, &[u32]); 4] = [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[2]), (40, "C", &[2])];
        let fichas = fichas(&HABILIDADES, &ninjas, &[1]);
        let mut minha = conta(meus(&[10_000_101, 20, 30, 40]));
        minha.ninjas.iter_mut().for_each(|ninja| (ninja.ataque, ninja.vida) = (Some(100.0), Some(100.0)));
        let do_topo = |classe| TimeDoRanking {
            ninjas: vec![(20, Some(1)), (30, Some(4)), (40, Some(7))],
            principal: Some((classe, Some(8))),
            ..TimeDoRanking::default()
        };
        minha.ranking = Some(vec![do_topo(10_000_101); 9]);
        let casas = |conta: &Conta| {
            let sugestao = montar_em(&fichas, conta.clone(), Aba::Pvp);
            let mut casas: Vec<_> = sugestao.ninjas.iter().map(|ninja| (ninja.nome.clone(), ninja.casa)).collect();
            casas.sort();
            (casas, sugestao.observacao)
        };
        let esperadas = [("A", 1), ("B", 4), ("C", 7), ("Seu personagem", 8)].map(|(nome, casa)| (nome.to_owned(), casa));
        let (vistas, observacao) = casas(&minha);
        assert_eq!(vistas, esperadas);
        assert!(observacao.contains("Na mesma casa no ranking") && observacao.contains("A 9 de 9"), "{observacao}");
        assert!(observacao.contains("cópia de um time do ranking com estes três ninjas e a sua classe (9 times usam os três)"), "{observacao}");
        // Nem uma tática forte tira alguém do lugar.
        let em = |pontos: f64| (0..9).map(|i| if i == 0 { pontos } else { 0.0 }).collect::<Vec<_>>();
        let tatica = |pontos| Tatica::do_jogo("T".into(), &[vec![1.0], em(2.0), em(pontos), vec![0.0; 9]]);
        minha.taticas = tatica(1.0).map(|tatica| vec![tatica]);
        assert_eq!(casas(&minha).0, esperadas);
        minha.taticas = tatica(100_000.0).map(|tatica| vec![tatica]);
        assert_eq!(casas(&minha).0, esperadas);
        // O principal de outra classe não ensina nada.
        minha.taticas = None;
        minha.ranking = Some(vec![do_topo(10_000_201); 9]);
        let (vistas, observacao) = casas(&minha);
        assert_eq!(vistas, esperadas);
        assert!(!observacao.contains("Seu personagem") && !observacao.contains("sua classe"), "{observacao}");
        // Entre os times com os três, vale o da classe do jogador, mesmo sozinho; sem ela, o de casas mais comuns.
        let em_casas = |classe, [a, b, c, meu]: [usize; 4]| TimeDoRanking {
            ninjas: vec![(20, Some(a)), (30, Some(b)), (40, Some(c))],
            principal: Some((classe, Some(meu))),
            ..TimeDoRanking::default()
        };
        let so_as_casas = |conta: &Conta| casas(conta).0.into_iter().map(|(_, casa)| casa).collect::<Vec<_>>();
        minha.ranking = Some(vec![em_casas(10_000_201, [2, 4, 7, 6]), em_casas(10_000_201, [2, 4, 7, 6]), em_casas(10_000_101, [5, 4, 7, 3])]);
        assert_eq!(so_as_casas(&minha), [5, 4, 7, 3]);
        minha.ranking = Some(vec![em_casas(10_000_201, [8, 0, 1, 3]), em_casas(10_000_201, [2, 4, 7, 6]), em_casas(10_000_201, [2, 4, 7, 6])]);
        assert_eq!(so_as_casas(&minha), [2, 4, 7, 6]);
        // Quem não está no time copiado fica no lugar de quem substitui.
        let com_outro = TimeDoRanking { ninjas: vec![(20, Some(2)), (30, Some(4)), (99, Some(7))], principal: Some((10_000_101, Some(6))), ..TimeDoRanking::default() };
        minha.ranking = Some(vec![com_outro]);
        assert_eq!(so_as_casas(&minha), [2, 4, 7, 6]);
        // Quem aparece uma vez convence menos que quem aparece sempre.
        assert!(Casas([1, 0, 0, 0, 0, 0, 0, 0, 0]).acordo(0) < Casas([9, 0, 0, 0, 0, 0, 0, 0, 0]).acordo(0));
    }

    #[test]
    fn no_pvp_os_talentos_seguem_o_ranking() {
        let ninjas: [(u32, &str, &[u32]); 4] = [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[2]), (40, "C", &[2])];
        let habilidades = [(1, 0, 1, 0), (2, 1, 0, 2), (6, 0, 0, 0), (7, 0, 0, 0), (8, 0, 0, 0), (9, 1, 0, 0), (3, 3, 0, 0)];
        // A classe tem 6, 7 e 8 na primeira linha; o jogador liberou os dois primeiros.
        let fichas = fichas(&habilidades, &ninjas, &[6, 7, 8]);
        let mut minha = conta(meus(&[10_000_101, 20, 30, 40]));
        minha.ninjas.iter_mut().for_each(|ninja| (ninja.ataque, ninja.vida) = (Some(100.0), Some(100.0)));
        minha.talentos = Some(Talentos { linhas: vec![vec![6, 7]], invocacao: None });
        let do_topo = |classe, talentos: &[u32]| TimeDoRanking {
            principal: Some((classe, None)),
            talentos: talentos.to_vec(),
            ..sem_casas(vec![20, 30, 40])
        };
        for (usado, nome) in [(6, "H6"), (7, "H7")] {
            minha.ranking = Some(vec![do_topo(10_000_101, &[usado, 3, 9]); 4]);
            let pvp = montar_em(&fichas, minha.clone(), Aba::Pvp);
            assert_eq!(pvp.talentos[0].nome, nome);
            assert!(pvp.observacao.contains(&format!("4 do topo com a sua classe: {nome} 4; a invocação mais usada é outra: H9 4.")), "{}", pvp.observacao);
        }
        // O mais usado que ele não tem só aparece como falta.
        minha.ranking = Some([[8, 9], [8, 9], [7, 9], [7, 9], [8, 9]].map(|lista| do_topo(10_000_101, &lista)).to_vec());
        let pvp = montar_em(&fichas, minha.clone(), Aba::Pvp);
        assert_eq!(pvp.talentos[0].nome, "H7");
        assert!(pvp.observacao.contains("H7 2; falta você liberar H8 3"), "{}", pvp.observacao);
        // Vale mesmo para quem não tem nenhum dos ninjas do topo.
        let estranho = TimeDoRanking { ninjas: vec![(90, None)], ..do_topo(10_000_101, &[6]) };
        minha.ranking = Some(vec![estranho; 4]);
        assert_eq!(montar_em(&fichas, minha.clone(), Aba::Pvp).talentos[0].nome, "H6");
        // Outra classe tem outros talentos.
        minha.ranking = Some(vec![do_topo(10_000_201, &[7]); 4]);
        assert!(!montar_em(&fichas, minha, Aba::Pvp).observacao.contains("Talentos de"));
    }

    #[test]
    fn no_pvp_o_ranking_pesa_mais() {
        let ninjas: [(u32, &str, &[u32]); 5] =
            [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[2]), (40, "C", &[2]), (50, "D", &[2])];
        let fichas = fichas(&HABILIDADES, &ninjas, &[1]);
        let mut minha = conta(meus(&[10_000_101, 20, 30, 40, 50]));
        minha.ninjas.iter_mut().for_each(|ninja| (ninja.ataque, ninja.vida) = (Some(100.0), Some(100.0)));
        let time = |conta: &Conta, aba: Aba| {
            let montagem = montar(&fichas, conta.clone(), aba, &|| false).unwrap();
            let mut nomes: Vec<_> = montagem.sugestoes[0].ninjas.iter().map(|ninja| ninja.nome.clone()).collect();
            nomes.sort();
            (nomes, montagem.aviso.unwrap())
        };
        assert!(time(&minha, Aba::Pvp).1.contains("só a simulação"));
        // Com ninjas iguais, entram os do ranking; o 60 o jogador não tem, e o 70 não tem ficha.
        for (fora, nome) in [(20, "A"), (30, "B"), (40, "C"), (50, "D")] {
            let usados: Vec<u32> = [20, 30, 40, 50].into_iter().filter(|id| *id != fora).collect();
            minha.ranking = Some([usados.clone(), usados, vec![70]].map(sem_casas).to_vec());
            let (nomes, aviso) = time(&minha, Aba::Pvp);
            assert!(!nomes.iter().any(|outro| outro == nome), "{nomes:?}");
            assert!(aviso.contains("em 3 times do ranking") && aviso.contains(" 2 (você tem)"), "{aviso}");
            assert!(!time(&minha, Aba::Forca).1.contains("ranking"));
        }
        // Um com o triplo do ataque perde para os do ranking; sem o ranking, entra.
        minha.ninjas[1].ataque = Some(300.0);
        minha.ranking = Some(vec![sem_casas(vec![30, 40, 50]); 3]);
        assert!(!time(&minha, Aba::Pvp).0.contains(&"A".to_owned()));
        let melhor = &montar(&fichas, minha.clone(), Aba::Pvp, &|| false).unwrap().sugestoes[0];
        assert_eq!(melhor.times_do_ranking, 3);
        assert!(melhor.usados.contains(&Usado { nome: "B".into(), times: 3 }), "{:?}", melhor.usados);
        minha.ranking = None;
        assert!(time(&minha, Aba::Pvp).0.contains(&"A".to_owned()));
        // Se o jogador não tem nenhum dos usados, vale a simulação.
        minha.ranking = Some(vec![sem_casas(vec![60, 70, 80]); 3]);
        assert!(time(&minha, Aba::Pvp).0.contains(&"A".to_owned()));
    }

    #[test]
    fn conta_os_golpes() {
        assert_eq!(golpes("causa danos e 4 combo até 3 unidades"), 4);
        assert_eq!(golpes("acionado com pelo menos 30 combo, causa danos e 10 combo"), 10);
        assert_eq!(golpes("ativa com pelo menos 30 de combo, causa dano"), 1);
        assert_eq!(golpes("causa queda"), 1);
    }

    fn fechar(texto: &str) -> Vec<u8> {
        let mut saida = Vec::new();
        let mut leitor = flate2::read::ZlibEncoder::new(texto.as_bytes(), flate2::Compression::fast());
        leitor.read_to_end(&mut saida).unwrap();
        saida
    }

    /// Habilidades: (id, tipo, causa, persegue). Ninjas: (id, nome, habilidades).
    fn fichas(habilidades: &[(u32, u32, u32, u32)], ninjas: &[(u32, &str, &[u32])], talentos: &[u32]) -> Fichas {
        let mut textos = [const { String::new() }; 4];
        for (id, tipo, causa, persegue) in habilidades {
            textos[0] += &format!(
                "<row>\n<id>{id}</id>\n<name>H{id}</name>\n<type>{tipo}</type>\n<type1>0</type1>\n<showIcon>1</showIcon>\n<exStates>{causa}</exStates>\n\
                 <beHitState1>{persegue}</beHitState1>\n<beHitState1Count>1</beHitState1Count>\n<desc/>\n</row>\n"
            );
        }
        for (id, nome, lista) in ninjas {
            let lista: String = lista.iter().map(|h| format!("<skills>{h}</skills>\n")).collect();
            textos[1] += &format!("<row>\n<id>{id}</id>\n{lista}</row>\n");
            textos[2] += &format!("<row>\n<id>{id}</id>\n<name>{nome}</name>\n<baseBodyAttack>10</baseBodyAttack>\n</row>\n");
        }
        let lista: String = talentos.iter().map(|t| format!("<skill>{t}</skill>\n")).collect();
        textos[3] = format!("<row>\n<ninjaId>10000101</ninjaId>\n{lista}</row>\n");
        let fechados = textos.map(|texto| fechar(&texto));
        Fichas::ler(fechados.each_ref().map(Vec::as_slice)).unwrap()
    }

    fn meus(ids: &[u32]) -> Vec<Ninja> {
        ids.iter().map(|&id| Ninja { id, nivel: 60, ..Ninja::default() }).collect()
    }

    fn conta(ninjas: Vec<Ninja>) -> Conta {
        Conta { ninjas, ..Conta::default() }
    }

    fn busca<'a>(fichas: &'a Fichas, unidades: Vec<Unidade<'a>>, principal: usize, talentos: Talentos) -> Busca<'a> {
        Busca { aba: Aba::Forca, fichas, disponiveis: unidades.len(), adversarios: None, fortes: Vec::new(), unidades, principal, talentos, taticas: Vec::new(), taticas_iguais: Vec::new(), ajudas: Vec::new(), sem_tatica: String::new(), sem_ajuda: String::new(), uso: None, mundo: Vec::new(), ajuda: Vec::new(), reprovados: Vec::new() }
    }

    fn na_forca(fichas: &Fichas, conta: Conta) -> Result<Montagem, String> {
        montar(fichas, conta, Aba::Forca, &|| false)
    }

    const SEM_ESCALA: Escala = Escala { ataque: 1.0, ninjutsu: 1.0, vida: 1.0, defesa: 1.0, resistencia: 1.0 };

    // Causa: 1 baixa, 2 alta, 3 queda, 4 repulsa. Persegue: 1 queda, 2 baixa, 3 alta, 7 repulsa.
    const HABILIDADES: [(u32, u32, u32, u32); 7] = [
        (1, 0, 1, 0), // ataque que causa flutuação baixa
        (2, 1, 2, 2), // baixa → alta
        (3, 1, 3, 3), // alta → queda
        (4, 1, 4, 1), // queda → repulsa
        (5, 1, 0, 7), // repulsa → fim
        (6, 0, 0, 0),
        (21_013_104, 1, 0, 2),
    ];

    #[test]
    fn monta_a_corrente_inteira() {
        let ninjas: [(u32, &str, &[u32]); 6] =
            [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[3]), (31, "B [Outro]", &[3]), (40, "C", &[4]), (50, "D", &[6])];
        let fichas = fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]);
        let montagem = na_forca(&fichas, conta(meus(&[10_000_101, 20, 30, 31, 40, 50]))).unwrap();
        assert!(montagem.aviso.unwrap().contains("6 dos 6 ninjas e quais talentos"));
        let melhores = montagem.sugestoes;
        let primeira = &melhores[0];
        assert_eq!(primeira.nota, 100);
        assert_eq!(primeira.talentos[0].nome, "H1");
        assert_eq!(primeira.perseguicoes_por_rodada, 3.0);
        let corrente: Vec<_> = primeira.corrente.iter().map(|elo| (&*elo.quem, &*elo.depois)).collect();
        assert_eq!(corrente[0], ("Seu personagem", "Flutuação Baixa"));
        assert_eq!(corrente[3], ("C", "Repulsa"));
        assert_eq!(primeira.ninjas.iter().map(|ninja| ninja.casa).collect::<Vec<_>>(), [2, 5, 8, 1]);
        // Os dois B nunca entram juntos.
        let tem = |s: &Sugestao, nome: &str| s.ninjas.iter().any(|ninja| ninja.nome == nome);
        assert!(melhores.iter().all(|s| !(tem(s, "B") && tem(s, "B [Outro]"))));
    }

    #[test]
    fn usa_as_habilidades_e_os_atributos_do_jogo() {
        let ninjas: [(u32, &str, &[u32]); 1] = [(20, "A", &[1, 21_003_104, 3])];
        let fichas = fichas(&HABILIDADES, &ninjas, &[1]);
        let nomes = |ninja: &Ninja| -> Vec<u32> {
            let unidade = Unidade::nova(&fichas, ninja, SEM_ESCALA).unwrap();
            unidade.habilidades.iter().map(|h| h.id).collect()
        };
        // As duas perseguições dão lugar à do despertar; o ataque continua.
        let desperto = Ninja { id: 20, ataque: Some(500.0), despertas: vec![21_013_104], ..Ninja::default() };
        assert_eq!(nomes(&desperto), [21_013_104, 1]);
        let unidade = Unidade::nova(&fichas, &desperto, SEM_ESCALA).unwrap();
        assert_eq!(unidade.atributo(unidade.habilidades[0]), 500.0);
        assert_eq!(Unidade::forca(unidade.habilidades[0], &Soma::default(), Aba::Forca), 11.0);
        // A carta troca o ataque e a primeira das outras.
        assert_eq!(nomes(&Ninja { id: 20, assistencia: vec![6, 4], ..Ninja::default() }), [6, 4]);
    }

    #[test]
    fn estima_na_escala_dos_que_o_jogo_mandou() {
        let ninjas: [(u32, &str, &[u32]); 2] = [(20, "A", &[2]), (30, "B", &[3])];
        let fichas = fichas(&HABILIDADES, &ninjas, &[1]);
        // A ficha diz 10 de ataque; o de verdade é o triplo.
        let ninjas = [Ninja { id: 20, ataque: Some(30.0), ..Ninja::default() }, Ninja { id: 30, ..Ninja::default() }];
        let escala = Escala::nova(&fichas, &ninjas);
        assert_eq!(Unidade::nova(&fichas, &ninjas[1], escala).unwrap().ataque, 30.0);
    }

    #[test]
    fn le_os_dados_do_jogo() {
        let dados = [vec![20.0], vec![90.0], vec![507.0], vec![0.0], vec![900.0], vec![21_013_104.0], vec![0.0, 5.0], vec![301.0], vec![302.0], vec![1200.0]];
        let ninja = Ninja::do_jogo(&dados).unwrap();
        assert_eq!((ninja.id, ninja.nivel, ninja.ataque, ninja.ninjutsu, ninja.vida), (20, 90, Some(507.0), None, Some(900.0)));
        assert_eq!((ninja.defesa, ninja.resistencia, ninja.iniciativa), (Some(301.0), Some(302.0), Some(1200.0)));
        assert_eq!((ninja.despertas, ninja.assistencia), (vec![21_013_104], vec![5]));
        assert!(Ninja::do_jogo(&vec![vec![]; 10]).is_none());
        // O ranking guardado por uma versão antiga não tem os três.
        let antigo: Ninja = serde_json::from_str(r#"{"id": 20, "nivel": 9, "ataque": 5.0, "ninjutsu": null, "vida": null, "despertas": [], "assistencia": []}"#).unwrap();
        assert_eq!((antigo.ataque, antigo.defesa, antigo.iniciativa), (Some(5.0), None, None));
    }

    #[test]
    fn le_so_os_talentos_liberados() {
        let ids = |inicio: u32, quantos: u32| (inicio..inicio + quantos).map(f64::from).collect::<Vec<_>>();
        let mut outras = ids(9, 12);
        outras[1] = 0.0;
        let niveis = vec![1.0, 25.0, 45.0, 80.0];
        let dados = [ids(1, 4), niveis.clone(), ids(5, 4), niveis.clone(), outras, niveis.repeat(3), vec![77.0]];
        let talentos = Talentos::do_jogo(&dados, 45).unwrap();
        assert_eq!(talentos.linhas, [vec![1, 2, 3], vec![5, 6, 7], vec![9, 11], vec![13, 14, 15], vec![17, 18, 19]]);
        assert_eq!(talentos.invocacao, Some(77));
        // Antes de o servidor mandar, a página existe vazia.
        let vazia = [vec![], vec![], vec![], vec![], vec![], vec![], vec![0.0]];
        assert_eq!(Talentos::do_jogo(&vazia, 45), None);
    }

    #[test]
    fn a_vez_de_perseguir_comeca_em_quem_atacou() {
        // 8 e 9 perseguem o mesmo estado; o ataque de quem tem a 9 é que a causa.
        let habilidades = [(1, 0, 1, 0), (6, 0, 0, 0), (8, 1, 0, 2), (9, 1, 0, 2)];
        let ninjas: [(u32, &str, &[u32]); 4] = [(10_000_101, "", &[]), (20, "A", &[8]), (30, "B", &[1, 9]), (40, "C", &[6])];
        let fichas = fichas(&habilidades, &ninjas, &[6]);
        let unidades = meus(&[10_000_101, 20, 30, 40]);
        let unidades: Vec<_> = unidades.iter().map(|n| Unidade::nova(&fichas, n, SEM_ESCALA).unwrap()).collect();
        let talentos = Talentos { linhas: vec![vec![6]], invocacao: None };
        let busca = busca(&fichas, unidades, 0, talentos);
        let resultado = busca.lutar(&Time { ordem: [0, 1, 2, 3], talentos: vec![0], ajuda: None, esotericas: [true; 4], invocacao: None });
        assert_eq!(resultado.corrente.iter().map(|passo| passo.quem).collect::<Vec<_>>(), [2, 2]);
        // Por rodada, a 9 de quem atacou e três ataques de 10.
        assert_eq!(resultado.dano, REGRAS[0].rodadas as f64 * (10.0 * 11.0 + 30.0));
    }

    /// Uma luta em que cada posição tem as habilidades e os bônus dados.
    fn lutar(habilidades: [Vec<&Habilidade>; 4], ativos: Vec<Ativo>) -> Resultado {
        let unidade = Unidade {
            id: 1,
            nome: "",
            pessoa: "",
            serie: 0,
            grupos: &[],
            ataque: 100.0,
            ninjutsu: 100.0,
            vida: 100.0,
            defesa: 0.0,
            resistencia: 0.0,
            iniciativa: None,
            habilidades: Vec::new(),
        };
        let habilidades = habilidades.to_vec();
        let unidades = [&unidade; 4];
        Luta::com(Aba::Forca, unidades, habilidades, ativos).lutar([true; 4])
    }

    fn habilidade(tipo: u32) -> Habilidade {
        Habilidade { tipo, taijutsu: true, chance: 1.0, golpes: 1, vezes: 1, imediata: true, rende: [1.0; REGRAS.len()], ..Default::default() }
    }

    #[test]
    fn a_esoterica_espera_o_chakra_e_a_recarga() {
        let padrao = habilidade(0);
        let ataques = |esoterica: &Habilidade| {
            let dano = lutar([vec![esoterica, &padrao], vec![], vec![], vec![]], Vec::new()).dano;
            (dano / 100.0).round() as usize - REGRAS[0].rodadas
        };
        // Com 60 de custo só dá na terceira rodada; com recarga 2, uma rodada sim e outra não.
        assert_eq!(ataques(&Habilidade { chakra: 60, recarga: 1, ..habilidade(2) }), 8);
        assert_eq!(ataques(&Habilidade { recarga: 2, ..habilidade(2) }), 5);
        assert_eq!(ataques(&Habilidade { recarga: 2, entrada: 1, ..habilidade(2) }), 5);
        assert_eq!(ataques(&Habilidade { recarga: 9, entrada: 1, ..habilidade(2) }), 1);
        // A que não é imediata toma o lugar do ataque.
        assert_eq!(ataques(&Habilidade { recarga: 1, imediata: false, ..habilidade(2) }), 0);
    }

    #[test]
    fn os_bonus_valem_na_hora_certa() {
        let padrao = habilidade(0);
        let dano = |texto: &str| {
            let bonus: Bonus = serde_json::from_str(texto).unwrap();
            let primeiro = [true, false, false, false];
            let ativo = Ativo { bonus: &bonus, aciona: primeiro, recebe: primeiro, vezes: 1.0, acumulos: 0 };
            lutar([vec![&padrao], vec![], vec![], vec![]], vec![ativo]).dano.round()
        };
        assert_eq!(dano(r#"{"ataque": 50}"#), 1500.0);
        assert_eq!(dano(r#"{"ataque": 50, "dura": 3}"#), 1150.0);
        assert_eq!(dano(r#"{"quando": ["rodada"], "dano": 10, "max": 2}"#), 1190.0);
        assert_eq!(dano(r#"{"quando": ["atacar"], "critico": 100, "max": 1}"#), 1450.0);
        assert_eq!(dano(r#"{"quando": ["perseguir"], "ataque": 50}"#), 1000.0);
        assert_eq!(dano(r#"{"quando": ["rodada"], "desde": 1, "dano": 10, "max": 1}"#), 1090.0);
        // Dois gatilhos dividem o mesmo teto.
        assert_eq!(dano(r#"{"quando": ["rodada", "atacar"], "dano": 10, "max": 2}"#), 1190.0);
    }

    #[test]
    fn o_chakra_do_comeco_soma_ao_da_primeira_rodada() {
        let esoterica = Habilidade { chakra: 40, recarga: 20, ..habilidade(2) };
        let bonus: Bonus = serde_json::from_str(r#"{"chakra": 10, "cada": true}"#).unwrap();
        let soltou = |recebem: usize| {
            let recebe = std::array::from_fn(|i| i < recebem);
            let ativo = Ativo { bonus: &bonus, aciona: [true; 4], recebe, vezes: 1.0, acumulos: 0 };
            // Um golpe forte só na primeira rodada mostra se a esotérica saiu nela.
            let forca: Bonus = serde_json::from_str(r#"{"dano": 100, "dura": 1}"#).unwrap();
            let forca = Ativo { bonus: &forca, aciona: [true; 4], recebe: [true; 4], vezes: 1.0, acumulos: 0 };
            lutar([vec![&esoterica], vec![], vec![], vec![]], vec![ativo, forca]).dano.round()
        };
        assert_eq!(soltou(2), 200.0);
        assert_eq!(soltou(1), 100.0);
    }

    #[test]
    fn os_gatilhos_do_time_contam_quem_agiu() {
        // 21002335: cada perseguição de um ninja de Konoha rende chakra. 21007016: a força é de quem agiu.
        let (_, chakra) = bonus_da(21_002_335).unwrap();
        assert_eq!((&chakra[0].quando[..], chakra[0].de.as_deref()), (&[Quando::Perseguir][..], Some(&[1][..])));
        let (_, forca) = bonus_da(21_007_016).unwrap();
        assert_eq!(forca[0].para, Para::Quem);
    }

    /// 7 e 14 dividem o passo da busca, que só via os mesmos ninjas.
    #[test]
    fn monta_time_com_qualquer_quantidade_de_ninjas() {
        for quantos in 3..30 {
            let mut lista: Vec<(u32, String)> = vec![(10_000_101, String::new())];
            lista.extend((0..quantos).map(|i| (100 + i, format!("N{i}"))));
            let ninjas: Vec<(u32, &str, &[u32])> = lista.iter().map(|(id, nome)| (*id, &**nome, &[1, 2][..])).collect();
            let fichas = fichas(&HABILIDADES, &ninjas, &[1]);
            let ids: Vec<_> = lista.iter().map(|(id, _)| *id).collect();
            assert!(na_forca(&fichas, conta(meus(&ids))).is_ok(), "{quantos} ninjas");
        }
    }

    /// Uma tática que só aumenta o atributo de quem está em `casa`.
    fn tatica(nome: &str, casa: usize, tipo: u32, porcentagem: f64) -> Tatica {
        let na_casa = |valor: f64| (0..9).map(|i| if i == casa { valor } else { 0.0 }).collect::<Vec<_>>();
        Tatica::do_jogo(nome.into(), &[vec![3.0], na_casa(tipo.into()), vec![0.0; 9], na_casa(porcentagem)]).unwrap()
    }

    #[test]
    fn le_so_as_taticas_aprendidas() {
        let mut tipos = vec![1.0; 9];
        (tipos[4], tipos[6], tipos[7], tipos[8]) = (2.0, 3.0, 5.0, 4.0);
        let dados = |nivel| [vec![nivel], tipos.clone(), vec![30.0; 9], vec![5.0; 9]];
        assert_eq!(Tatica::do_jogo("A".into(), &dados(0.0)), None);
        let tatica = Tatica::do_jogo("A".into(), &dados(1.0)).unwrap();
        assert_eq!(tatica.casas[4], Aumento { ataque: (30.0, 5.0), ..Aumento::default() });
        assert_eq!(tatica.casas[8], Aumento { ninjutsu: (30.0, 5.0), ..Aumento::default() });
        assert_eq!(tatica.casas[0], Aumento { vida: (30.0, 5.0), ..Aumento::default() });
        assert_eq!([6, 7].map(|casa: usize| tatica.casas[casa].texto()), ["+30 defesa +5% defesa", "+30 resistência +5% resistência"]);
        let total = tatica.no_time(&[6, 7]);
        assert!(total.contains("+30 de defesa") && total.contains("+30 de resistência"), "{total}");
        let no_oito = tatica.no_nivel(8);
        assert_eq!((no_oito.casas[4].ataque, no_oito.casas[0].vida, no_oito.casas[0].ataque), ((1270.0, 5.0), (2540.0, 5.0), (0.0, 0.0)));
        assert_eq!(Tatica::do_jogo("A".into(), &[vec![1.0], vec![], vec![], vec![]]), None);
    }

    #[test]
    fn a_melhor_tatica_nao_muda_a_ordem_de_acao() {
        let ninjas: [(u32, &str, &[u32]); 4] = [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[3]), (40, "C", &[4])];
        let fichas = fichas(&HABILIDADES, &ninjas, &[1]);
        let unidades = meus(&[10_000_101, 20, 30, 40]);
        let unidades: Vec<_> = unidades.iter().map(|n| Unidade::nova(&fichas, n, SEM_ESCALA).unwrap()).collect();
        let talentos = Talentos { linhas: vec![vec![1]], invocacao: None };
        let mut busca = busca(&fichas, unidades, 0, talentos);
        let time = Time { ordem: [0, 1, 2, 3], talentos: vec![0], ajuda: None, esotericas: [true; 4], invocacao: None };
        // Só o terceiro bate, com ataque.
        let resultado = Resultado { forcas: [(0.0, 0.0), (0.0, 0.0), (10.0, 0.0), (0.0, 0.0)], dano: 100.0, ..Resultado::default() };
        assert_eq!(busca.postar(&busca.taticas, &time, &resultado).casas, [2, 5, 8, 1]);
        assert_eq!(busca.postar(&busca.taticas, &time, &resultado).tatica, None);
        // A casa 2 age primeiro: o terceiro não chega nela. A 6 age por último, e o quarto ficaria sem lugar.
        busca.taticas = vec![tatica("ninjutsu", 8, 4, 90.0), tatica("cedo", 2, 2, 90.0), tatica("tarde", 6, 2, 90.0)];
        assert_eq!(busca.postar(&busca.taticas, &time, &resultado).tatica, None);
        busca.taticas.extend([tatica("fraca", 8, 2, 5.0), tatica("boa", 4, 2, 20.0)]);
        let postos = busca.postar(&busca.taticas, &time, &resultado);
        assert_eq!((postos.tatica, postos.ganho), (Some(4), 10.0 * 10.0 * 0.2));
        assert_eq!(postos.casas[2], 4);
        let vezes = postos.casas.map(|casa| ORDEM_DAS_CASAS.iter().position(|c| *c == casa).unwrap());
        assert!(vezes.is_sorted_by(|a, b| a < b), "{vezes:?}");
        // A vida só conta no PvP.
        let vida = [tatica("vida", 4, 1, 50.0)];
        assert_eq!(busca.postar(&vida, &time, &resultado).tatica, None);
        busca.aba = Aba::Pvp;
        busca.unidades.iter_mut().for_each(|unidade| unidade.vida = 100.0);
        assert!(busca.postar(&vida, &time, &resultado).ganho > 0.0);
        busca.aba = Aba::Forca;
        // O ganho entra na nota do time.
        let ganho = busca.nota(&time) - busca.lutar(&time).dano;
        assert!(ganho > 0.0);
    }

    #[test]
    fn escolhe_a_tatica_e_a_ajuda_que_mais_rendem() {
        let ninjas: [(u32, &str, &[u32]); 4] = [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[3]), (40, "C", &[4])];
        let fichas = fichas(&HABILIDADES, &ninjas, &[1]);
        let montar = |taticas, ajudas| {
            let ninjas = meus(&[10_000_101, 20, 30, 40]);
            na_forca(&fichas, Conta { ninjas, taticas, ajudas, ..Conta::default() }).unwrap()
        };
        let sem = montar(None, None);
        let aviso = sem.aviso.unwrap();
        assert!(aviso.contains("táticas") && aviso.contains("ajuda ninja"), "{aviso}");
        assert_eq!((&sem.sugestoes[0].tatica, &sem.sugestoes[0].ajuda), (&None, &None));
        assert_eq!((&*sem.sugestoes[0].sobre_a_tatica, &*sem.sugestoes[0].sobre_a_ajuda), ("O jogo não mandou.", "O jogo não mandou."));
        // Só tem quem cura.
        let cura = montar(Some(Vec::new()), Some(vec![(26, 8)]));
        assert_eq!(cura.sugestoes[0].sobre_a_tatica, "Você ainda não tem.");
        assert!(cura.sugestoes[0].sobre_a_ajuda.starts_with("Nenhum dos que você liberou (1) aumenta o dano deste time."));
        // Tsunade só cura. Hoje Torune no 8 ganha de Kotetsu no 1 (4%), mas Kotetsu no 8 daria 50%.
        let ajudas = vec![(26, 8), (18, 1), (17, 8)];
        let com = montar(Some(vec![tatica("T", 5, 2, 10.0)]), Some(ajudas));
        let aviso = com.aviso.unwrap();
        assert!(!aviso.contains("táticas") && !aviso.contains("ajuda"), "{aviso}");
        assert_eq!(com.sugestoes[0].tatica.as_deref(), Some("T"));
        let ajuda = com.sugestoes[0].ajuda.clone().unwrap();
        assert_eq!(ajuda.icone, retrato(ajuda_do(17).unwrap().id));
        assert!(com.sugestoes[0].sobre_a_ajuda.contains("já no nível máximo"), "{}", com.sugestoes[0].sobre_a_ajuda);
        let evoluir = com.sugestoes[0].ajuda_evoluir.clone().unwrap();
        assert_eq!(evoluir.icone, retrato(11_013_801));
        assert!(com.sugestoes[0].sobre_evoluir.starts_with("Ela no nível 8 daria +") && com.sugestoes[0].sobre_evoluir.contains("hoje está no 1"), "{}", com.sugestoes[0].sobre_evoluir);
        assert!(com.sugestoes[0].imagens().any(|imagem| imagem == evoluir.icone));
        // Só uma, fora do máximo: é a de hoje e também a que vale evoluir. No máximo, não há o que evoluir.
        let mesma = montar(None, Some(vec![(18, 1)])).sugestoes.remove(0);
        assert_eq!(mesma.ajuda, mesma.ajuda_evoluir);
        assert!(mesma.sobre_evoluir.starts_with("Ela mesma no nível 8"), "{}", mesma.sobre_evoluir);
        let pronta = montar(None, Some(vec![(18, 8), (17, 1)])).sugestoes.remove(0);
        assert!(pronta.sobre_a_ajuda.contains("nenhuma das outras"), "{}", pronta.sobre_a_ajuda);
        assert_eq!((pronta.ajuda.unwrap().icone, pronta.ajuda_evoluir), (retrato(11_013_801), None));
        assert_eq!(com.sugestoes[0].casas.iter().filter(|casa| !casa.is_empty()).count(), 1);
        assert!(sem.sugestoes[0].casas.is_empty());
        // Fora da Força o alvo não é imune a debuffs, e Torune não vale nada.
        let ninjas = meus(&[10_000_101, 20, 30, 40]).into_iter().map(|ninja| Ninja { ataque: Some(100.0), ninjutsu: Some(100.0), vida: Some(100.0), ..ninja }).collect();
        let conta = Conta { ninjas, ajudas: Some(vec![(17, 8), (11, 1)]), ..Conta::default() };
        let no_pvp = montar_em(&fichas, conta, Aba::Pvp);
        assert_eq!(no_pvp.ajuda.map(|ajuda| ajuda.nome).as_deref(), Some("Tenten"));
        assert!(no_pvp.sobre_a_ajuda.contains("nível 1"), "{}", no_pvp.sobre_a_ajuda);
        // O bônus da Mei é só para o atributo água, que ninguém tem aqui.
        let mei = montar(None, Some(vec![(1, 8)]));
        assert!(mei.sugestoes[0].ajuda.is_none() && mei.sugestoes[0].sobre_a_ajuda.starts_with("Nenhum dos que você liberou (1)"));
        assert!(com.sugestoes[0].sobre_a_tatica.contains("de ataque"), "{}", com.sugestoes[0].sobre_a_tatica);
        assert!(com.sugestoes[0].imagens().any(|imagem| imagem == ajuda.icone));
    }

    /// A tática de hoje é a mais evoluída, mas a folha diz qual renderia mais no mesmo nível.
    #[test]
    fn diz_qual_tatica_evoluir() {
        let ninjas: [(u32, &str, &[u32]); 4] = [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[3]), (40, "C", &[4])];
        let fichas = fichas(&HABILIDADES, &ninjas, &[1]);
        let nova = |nome: &str, nivel: usize, ataques: &[usize]| {
            let em = |valor: f64| (0..9).map(|i| if ataques.contains(&i) { valor } else { 0.0 }).collect::<Vec<_>>();
            Tatica::do_jogo(nome.into(), &[vec![nivel as f64], em(2.0), em(PONTOS_DA_TATICA[nivel - 1]), vec![0.0; 9]]).unwrap()
        };
        let todas: Vec<usize> = (0..9).collect();
        let folha = |taticas| {
            let conta = Conta { ninjas: meus(&[10_000_101, 20, 30, 40]), taticas: Some(taticas), ..Conta::default() };
            montar_em(&fichas, conta, Aba::Forca)
        };
        let evoluir = folha(vec![nova("Geral", 8, &[4]), nova("Nova", 1, &todas)]);
        assert_eq!(evoluir.tatica.as_deref(), Some("Geral"));
        assert!(evoluir.sobre_a_tatica.contains("Para evoluir: Nova no nível 8") && evoluir.sobre_a_tatica.contains("hoje está no 1"), "{}", evoluir.sobre_a_tatica);
        let melhor = folha(vec![nova("Geral", 8, &todas), nova("Nova", 1, &[4])]);
        assert!(melhor.sobre_a_tatica.contains("mesmo com todas no mesmo nível"), "{}", melhor.sobre_a_tatica);
    }

    fn montar_em(fichas: &Fichas, conta: Conta, aba: Aba) -> Sugestao {
        montar(fichas, conta, aba, &|| false).unwrap().sugestoes.remove(0)
    }

    #[test]
    fn a_ajuda_segue_o_nivel() {
        let kotetsu = ajuda_do(18).unwrap();
        assert_eq!(kotetsu.niveis.len(), NIVEIS_DA_AJUDA);
        assert_eq!((kotetsu.niveis[0][0].soma.perseguicao, kotetsu.niveis[7][0].soma.perseguicao), (4.0, 50.0));
        assert_eq!(ajuda_do(21).unwrap().niveis[7][0].quando, [Quando::Baixa]);
        assert!(ajuda_do(26).is_none());
        // O número não é o do ninja, que só serve para o retrato.
        assert!(ajuda_do(11_013_801).is_none());
        assert_eq!((kotetsu.id, &*ajuda_do(11).unwrap().nome), (11_013_801, "Tenten"));
    }

    #[test]
    fn os_bonus_da_rodada_recomecam() {
        let padrao = habilidade(0);
        let dano = |texto: &str| {
            let bonus: Bonus = serde_json::from_str(texto).unwrap();
            let ativo = Ativo { bonus: &bonus, aciona: [true; 4], recebe: [true; 4], vezes: 1.0, acumulos: 0 };
            lutar([vec![&padrao], vec![&padrao], vec![], vec![]], vec![ativo]).dano.round()
        };
        // O segundo a agir pega o aumento do primeiro, e só ele.
        assert_eq!(dano(r#"{"quando": ["atacar"], "dano": 10, "max": 4, "renova": true}"#), 2100.0);
        // Quem causa o estado acumula.
        assert_eq!(dano(r#"{"quando": ["baixa"], "dano": 10, "max": 1}"#), 2000.0);
        let causa = Habilidade { causa: BAIXA, ..habilidade(0) };
        let bonus: Bonus = serde_json::from_str(r#"{"quando": ["baixa"], "dano": 10, "max": 1}"#).unwrap();
        let ativo = Ativo { bonus: &bonus, aciona: [true; 4], recebe: [true; 4], vezes: 1.0, acumulos: 0 };
        assert_eq!(lutar([vec![&causa], vec![], vec![], vec![]], vec![ativo]).dano.round(), 1090.0);
    }

    #[test]
    fn a_tabela_de_bonus_esta_em_ordem() {
        // "Todos os ninjas da Akatsuki" não é o time inteiro.
        let (_, efeitos) = bonus_da(21_006_115).unwrap();
        assert!(efeitos.iter().all(|b| b.para == Para::Time && b.grupos == [11]));
        assert!(bonus_da(1).is_none());
    }

    #[test]
    fn o_texto_com_cdata_nao_perde_o_comeco() {
        assert_eq!(limpo("<![CDATA[Uma <font color=\"#fff\">chance</font> boa]]>"), "uma chance boa");
    }

    #[test]
    fn avisa_quando_faltam_os_ninjas() {
        let fichas = fichas(&HABILIDADES, &[(10_000_101, "", &[]), (20, "A", &[2])], &[1]);
        let erro = na_forca(&fichas, Conta::default()).unwrap_err();
        assert!(erro.contains("personagem") && erro.contains("seção Ninjas"));
        assert!(na_forca(&fichas, conta(meus(&[10_000_101, 20]))).unwrap_err().contains("ninjas"));
        assert!(Fichas::ler([b"x", b"x", b"x", b"x"]).is_err());
    }

    /// A busca por vizinhos acha o mesmo que testar todos os times.
    #[test]
    fn le_o_que_a_habilidade_faz_alem_do_dano() {
        let apoio = duelo::ler_apoio;
        assert_eq!(apoio("causa dano e queda para uma unidade"), duelo::Apoio::default());
        assert_eq!(apoio("causa danos e caos por 2 rodadas").trava, 1.0);
        assert_eq!(apoio("causa paralisia").trava, 0.7);
        // Falar de quem já está travado não trava ninguém.
        assert_eq!(apoio("ataca uma unidade sob caos").trava, 0.0);
        let imune = apoio("é imune a debuffs e caos");
        assert!(imune.imune && imune.trava == 0.0);
        let cura = apoio("cura todas as unidades da sua equipa em 20% de vida. causa queda").cura;
        assert_eq!((cura.quanto, cura.quantos, cura.base), (0.2, 4, duelo::Base::Vida));
        assert_eq!(apoio("a unidade não pode recuperar vida").cura.quanto, 0.0);
        let escudo = apoio("dá um escudo de 15% a si mesmo").escudo;
        assert_eq!((escudo.quanto, escudo.quantos), (0.15, 1));
        assert_eq!(apoio("remove todos os escudos e buffs").escudo.quanto, 0.0);
    }

    /// Os textos são os do jogo, com os erros de tradução dele.
    #[test]
    fn le_a_protecao_e_o_reforco_do_time() {
        use duelo::{Apoio, Base, Socorro};
        let apoio = |texto: &str| duelo::ler_apoio(&limpo(texto));
        let da_resistencia = |quanto, quantos| Socorro { quanto, base: Base::Resistencia, quantos };
        let pose = apoio("Enquanto Punho Crimson está vivo, unidades em sua formação tendo um  Escudo terão a sua  Ataque e Ninjutsu aumentou 40%.");
        assert_eq!(pose, Apoio { com_escudo: 0.4, ..Apoio::default() });
        let pedra = apoio("No início da batalha, gera um  Escudo baseado em 40% da resistência do Punho Crimson, até 9 unidades no campo aliado.");
        assert_eq!(pedra, Apoio { escudo: da_resistencia(0.4, 4), no_inicio: true, ..Apoio::default() });
        let basico = apoio("Gera a  Escudo base de 10% ou 20% da base de resistência do Punho Crimson para até 2 unidades com a menor PV na sua formação.");
        assert_eq!(basico, Apoio { escudo: da_resistencia(0.1, 2), ..Apoio::default() });
        let konan = apoio("No início de uma batalha, gera um escudo de até 9 unidades Akatsuki do seu campo com base em 40% do atributo base de resistência de cada unidade.");
        assert_eq!(konan, Apoio { escudo: da_resistencia(0.4, 4), no_inicio: true, da_akatsuki: true, ..Apoio::default() });
        let extra = apoio("Todas as unidades na formação de aliados seleccionada terão 1 Debuff e Desanimação Dispelido e receber um Ataque Básico Extra.");
        assert_eq!(extra, Apoio { limpa: 4, ataque_extra: true, ..Apoio::default() });
        let linha = apoio("Cura todas as unidades na linha selecionada com base em 15% da base de Azure Fang Ninjutsu stat e cancela tudo Debufas. Unidades curadas por esta habilidade se tornarão  imune a Debuffs");
        let cura = Socorro { quanto: 0.15, base: Base::Ninjutsu, quantos: 2 };
        assert_eq!(linha, Apoio { cura, limpa: 2, imune: true, ..Apoio::default() });
        let kamui = apoio("Activa a  Dimensão do Kamui Barreira para 1 rodada e cancela tudo Buffs e  Escudos de todas as unidades em ambos os campos.");
        assert_eq!(kamui, Apoio { barreira: true, ..Apoio::default() });
        assert_eq!(apoio("Todos os efeitos de cicatrização recebidos pela sua formação são aumentados em 40%"), Apoio { cura_mais: 0.4, ..Apoio::default() });
        let scarlet = apoio("Enquanto Scarlet Blaze está vivo, sempre que cada ninja em sua formação sofrer o primeiro Debuff cada rodada, cancela-a para aumentar a unidade  Iniciativa em 2%");
        assert_eq!(scarlet, Apoio { protege: true, ..Apoio::default() });
        // Só cura se derrubar alguém.
        assert_eq!(apoio("Se a unidade selecionada for derrotada, Kakuzu recuperará imediatamente 20% de seus pontos de vida").cura.quanto, 0.0);
    }

    /// Um topo com três times iguais: o principal da classe 201 e três ninjas.
    fn topo_com(ninjas: [u32; 3], talentos: &[u32]) -> Vec<TimeDoRanking> {
        let time = TimeDoRanking {
            ninjas: ninjas.iter().zip([5, 8, 1]).map(|(id, casa)| (*id, Some(casa))).collect(),
            principal: Some((10_000_101, Some(2))),
            talentos: talentos.to_vec(),
            ..TimeDoRanking::default()
        };
        vec![time; 3]
    }

    /// Todos com ataque e vida, que as fichas curtas dos outros testes não têm.
    fn fortes(ids: &[u32]) -> Vec<Ninja> {
        ids.iter().map(|&id| Ninja { id, nivel: 60, ataque: Some(100.0), ninjutsu: Some(100.0), vida: Some(1000.0), ..Ninja::default() }).collect()
    }

    fn com_vida(mut fichas: Fichas) -> Fichas {
        fichas.ninjas.values_mut().for_each(|ficha| {
            ficha.vida = (1000.0, 0.0);
            ficha.ataque = (100.0, 0.0);
            ficha.ninjutsu = (100.0, 0.0);
        });
        fichas
    }

    #[test]
    fn o_guia_diz_qual_esoterica_sai_primeiro() {
        let fichas = fichas(&HABILIDADES, &[(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[3])], &[1, 1, 1, 1]);
        let mut esoterica = habilidade(2);
        esoterica.nome = "E".into();
        let mut unidades: Vec<_> = fortes(&[10_000_101, 20, 30, 20]).iter().filter_map(|n| Unidade::nova(&fichas, n, SEM_ESCALA)).collect();
        unidades.iter_mut().skip(1).for_each(|unidade| unidade.habilidades = vec![&esoterica]);
        let busca = busca(&fichas, unidades, 0, Talentos::default());
        let time = Time { ordem: [1, 2, 0, 3], talentos: vec![0], ajuda: None, esotericas: [true; 4], invocacao: None };
        let (vezes, sobre) = busca.guia(&time, &[0b100, 0b1001, 0, 0]);
        assert_eq!(vezes.iter().map(|vez| (&*vez.nome, &vez.rodadas[..])).collect::<Vec<_>>(), [("B", &[1, 4][..]), ("A", &[3][..])]);
        assert_eq!(sobre, "Não solte a de: A. O chakra rende mais nas outras.");
    }

    #[test]
    fn a_luta_tem_dois_lados() {
        let ninjas: [(u32, &str, &[u32]); 5] = [(10_000_101, "", &[]), (20, "A", &[2, 6]), (30, "B", &[3, 6]), (40, "C", &[4, 6]), (50, "D", &[6])];
        let fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        let adversarios = duelo::Adversarios::novos(&fichas, &topo_com([20, 30, 40], &[1]), 60, SEM_ESCALA).unwrap();
        let mut unidades: Vec<_> = fortes(&[10_000_101, 20, 30, 40]).iter().filter_map(|n| Unidade::nova(&fichas, n, SEM_ESCALA)).collect();
        let minhas = |unidades: &[Unidade]| {
            let habilidades = |id: u32| fichas.habilidades.get(&id).unwrap();
            let lado = duelo::Lado {
                unidades: std::array::from_fn(|i| &unidades[i]),
                habilidades: vec![vec![habilidades(1)], vec![habilidades(2), habilidades(6)], vec![habilidades(3), habilidades(6)], vec![habilidades(4), habilidades(6)]],
                da_ajuda: &[],
                esotericas: [true; 4],
            };
            adversarios.enfrentar(&lado)
        };
        // Contra um igual ninguém leva vantagem.
        let empate = minhas(&unidades);
        assert!(empate.margens.iter().all(|margem| margem.abs() < 1e-9), "{empate:?}");
        assert_eq!((empate.vitorias(), empate.esperadas()), (0, 1.5));
        unidades.iter_mut().for_each(|unidade| unidade.vida *= 2.0);
        assert_eq!(minhas(&unidades).vitorias(), 3);
        unidades.iter_mut().for_each(|unidade| unidade.vida /= 4.0);
        let derrota = minhas(&unidades);
        assert!(derrota.vitorias() == 0 && derrota.esperadas() < 0.5, "{derrota:?}");
    }

    /// Com dois times iguais, o que ganha o efeito tem de passar à frente.
    #[test]
    fn a_protecao_e_o_reforco_decidem_a_luta() {
        let ninjas: [(u32, &str, &[u32]); 4] = [(10_000_101, "", &[]), (20, "A", &[2, 6]), (30, "B", &[3, 6]), (40, "C", &[4, 6])];
        let mut fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        fichas.ninjas.values_mut().for_each(|ficha| ficha.resistencia = (500.0, 0.0));
        let adversarios = duelo::Adversarios::novos(&fichas, &topo_com([20, 30, 40], &[1]), 60, SEM_ESCALA).unwrap();
        let unidades: Vec<_> = fortes(&[10_000_101, 20, 30, 40]).iter().filter_map(|n| Unidade::nova(&fichas, n, SEM_ESCALA)).collect();
        assert_eq!(unidades[1].resistencia, 500.0);
        let margem = |tipo: u32, textos: &[&str]| {
            let nova = |texto: &&str| Habilidade { tipo, imediata: true, recarga: 2, chance: 1.0, apoio: duelo::ler_apoio(texto), ..Habilidade::default() };
            let novas: Vec<_> = textos.iter().map(nova).collect();
            let habilidades = |id: u32| fichas.habilidades.get(&id).unwrap();
            let mut minhas = vec![vec![habilidades(1)], vec![habilidades(2), habilidades(6)], vec![habilidades(3), habilidades(6)], vec![habilidades(4), habilidades(6)]];
            minhas[0].extend(&novas);
            let unidades = std::array::from_fn(|i| &unidades[i]);
            adversarios.enfrentar(&duelo::Lado { unidades, habilidades: minhas, da_ajuda: &[], esotericas: [true; 4] }).margens[0]
        };
        let escudo = "no início da batalha, gera um escudo baseado em 40% da resistência do dono, até 9 unidades no campo aliado";
        let pose = "unidades em sua formação tendo um escudo terão o ataque e ninjutsu aumentado em 40%";
        assert!(margem(3, &[]).abs() < 1e-9);
        // Sem escudo ninguém recebe o reforço.
        assert!(margem(3, &[pose]).abs() < 1e-9);
        let so_escudo = margem(3, &[escudo]);
        assert!(so_escudo > 0.05, "{so_escudo}");
        assert!(margem(3, &[escudo, pose]) > so_escudo);
        // O escudo que é só da Akatsuki não chega a quem não é.
        assert!(margem(3, &["no início de uma batalha, gera um escudo de até 9 unidades akatsuki com base em 40% da resistência"]).abs() < 1e-9);
        assert!(margem(2, &["todas as unidades na formação de aliados terão um ataque básico extra"]) > 0.05);
    }

    #[test]
    fn a_defesa_e_a_iniciativa_contam() {
        let ninjas: [(u32, &str, &[u32]); 4] = [(10_000_101, "", &[]), (20, "A", &[2, 6]), (30, "B", &[3, 6]), (40, "C", &[4, 6])];
        let mut fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        fichas.ninjas.values_mut().for_each(|ficha| (ficha.defesa, ficha.resistencia) = ((50.0, 0.0), (50.0, 0.0)));
        let ids = [10_000_101, 20, 30, 40];
        let iguais = |iniciativa| fortes(&ids).into_iter().map(move |ninja| Ninja { defesa: Some(50.0), resistencia: Some(50.0), iniciativa, ..ninja });
        let margem = |minha: Option<f64>, deles: Option<f64>, defesa: f64| {
            let mut topo = topo_com([20, 30, 40], &[1]);
            topo.iter_mut().for_each(|time| time.fichas = iguais(deles).collect());
            let adversarios = duelo::Adversarios::novos(&fichas, &topo, 60, SEM_ESCALA).unwrap();
            let meus: Vec<_> = iguais(minha).map(|ninja| Ninja { defesa: Some(defesa), resistencia: Some(defesa), ..ninja }).collect();
            let unidades: Vec<_> = meus.iter().filter_map(|n| Unidade::nova(&fichas, n, SEM_ESCALA)).collect();
            let habilidades = |id: u32| fichas.habilidades.get(&id).unwrap();
            let lado = duelo::Lado {
                unidades: std::array::from_fn(|i| &unidades[i]),
                habilidades: vec![vec![habilidades(1)], vec![habilidades(2), habilidades(6)], vec![habilidades(3), habilidades(6)], vec![habilidades(4), habilidades(6)]],
                da_ajuda: &[],
                esotericas: [true; 4],
            };
            adversarios.enfrentar_os_reais(&lado).unwrap().margens[0]
        };
        // Tudo igual, ou sem saber a iniciativa de um dos lados: ninguém leva vantagem.
        assert!(margem(Some(900.0), Some(900.0), 50.0).abs() < 1e-9);
        assert!(margem(Some(900.0), None, 50.0).abs() < 1e-9);
        // Quem age antes ganha, e trocar os lados troca o sinal.
        let (antes, depois) = (margem(Some(901.0), Some(900.0), 50.0), margem(Some(899.0), Some(900.0), 50.0));
        assert!(antes > 0.01 && (antes + depois).abs() < 1e-9, "{antes} {depois}");
        // Uma esotérica imediata sai antes de qualquer ataque, mesmo na última vez e com menos iniciativa.
        let trava = Habilidade { tipo: 2, chance: 1.0, recarga: 1, alvos: 4, apoio: duelo::ler_apoio("causa caos"), ..Habilidade::default() };
        let com_a_trava = |imediata: bool| {
            let mut topo = topo_com([20, 30, 40], &[1]);
            topo.iter_mut().for_each(|time| time.fichas = iguais(Some(900.0)).collect());
            let adversarios = duelo::Adversarios::novos(&fichas, &topo, 60, SEM_ESCALA).unwrap();
            let unidades: Vec<_> = iguais(Some(100.0)).filter_map(|n| Unidade::nova(&fichas, &n, SEM_ESCALA)).collect();
            let trava = Habilidade { imediata, ..trava.clone() };
            // A de um não imediato troca o ataque por ela: aqui o dono não tem ataque nos dois casos.
            let habilidades = |id: u32| fichas.habilidades.get(&id).unwrap();
            let lado = duelo::Lado {
                unidades: std::array::from_fn(|i| &unidades[i]),
                habilidades: vec![vec![habilidades(1)], vec![habilidades(2), habilidades(6)], vec![habilidades(3), habilidades(6)], vec![&trava]],
                da_ajuda: &[],
                esotericas: [true; 4],
            };
            adversarios.enfrentar_os_reais(&lado).unwrap().margens[0]
        };
        assert!(com_a_trava(true) > com_a_trava(false) + 0.01, "{} {}", com_a_trava(true), com_a_trava(false));
        assert!(margem(None, None, 70.0) > 0.05 && margem(None, None, 30.0) < -0.05);
    }

    /// Na raposa contam a barreira, quem ela ajuda e os ataques a mais; nas outras abas, não.
    #[test]
    fn a_raposa_conta_as_barreiras() {
        let konoha = "Lança o A verdadeira criação de florestas profundas Barreira para 3 assaltos. Konoha ninjas no campo aliado terá o seu Ataque e Ninjutsu aumentou 40% e antes da primeira acção de Hashirama numa rodada, causa danos até 2 unidades na formação do oponente.";
        let agua = "Lança uma barreira, aumenta o ataque e o Ninjutsu em 50% para unidades de atributos de água na sua formação. Quando esta barreira estiver ativa, os atributos de vento sofrem danos.";
        let ler = |texto: &str| ler_barreira(&limpo(texto)).map(|b| (b.grupos, b.soma.ataque));
        assert_eq!(ler(konoha), Some((vec![1], 40.0)));
        assert_eq!(ler(agua), Some((vec![-1], 50.0)));
        assert_eq!(ler("Aumenta o ataque e o ninjutsu em 20%."), None);
        assert_eq!(ataques_a_mais(&limpo("torna-se imune a Debuffs e recebe 2 Ataques Extra Padrão.")), 2);

        let campos = [("id", "9"), ("type", "2"), ("type1", "0"), ("desc", konoha), ("isImmediately", "0"), ("cd", "3")];
        let barreira = ler_habilidade(&campos.map(|(campo, valor)| (campo.to_owned(), vec![valor.to_owned()])).into());
        assert!(barreira.barreira_bate);
        let padrao = habilidade(0);
        let dano = |aba: Aba, grupo: i32, esoterica: &Habilidade| {
            let grupos = [grupo];
            let unidade = Unidade {
                id: 1, nome: "", pessoa: "", serie: 0, grupos: &grupos, ataque: 100.0, ninjutsu: 100.0, vida: 100.0, defesa: 0.0,
                resistencia: 0.0, iniciativa: None, habilidades: Vec::new(),
            };
            let habilidades = vec![vec![esoterica, &padrao], vec![&padrao], vec![], vec![]];
            Luta::nova(aba, [&unidade; 4], habilidades, &[]).lutar([true; 4]).dano.round()
        };
        // Lança na primeira e na quarta: ela bate três vezes sozinha e ataca duas; o outro ataca quatro. Tudo com 40%.
        assert_eq!(dano(Aba::Raposa, 1, &barreira), 1.4 * 900.0);
        assert_eq!(dano(Aba::Raposa, 7, &barreira), 900.0);
        let extra = Habilidade { ataques_a_mais: 2, recarga: 9, rende: [0.0; REGRAS.len()], ..habilidade(2) };
        assert_eq!(dano(Aba::Raposa, 1, &extra), 1000.0);
        assert_eq!(dano(Aba::Forca, 1, &extra), 2000.0);
    }

    /// Golpe misto usa a média dos dois atributos, e a passiva que bate sozinha entra na conta só no PvP.
    #[test]
    fn os_golpes_mistos_e_os_das_passivas_contam() {
        let misto = Habilidade { misto: true, ..habilidade(0) };
        assert_eq!((misto.do_atributo(10.0, 30.0), habilidade(0).do_atributo(10.0, 30.0)), (20.0, 10.0));
        let ler = |tipo: &str, texto: &str| {
            let campos = [("id", "9"), ("type", tipo), ("type1", "0"), ("desc", texto)];
            let mut linha: Linha = campos.map(|(campo, valor)| (campo.to_owned(), vec![valor.to_owned()])).into();
            linha.insert("type1".into(), vec!["0".into(), "1".into()]);
            ler_habilidade(&linha)
        };
        let dragao = ler("4", "No início de rodadas ímpares, causa danos inevitáveis até 4 unidades na formação na frente. No início das rondas pares, executa Infusão em Fogo.");
        assert!(dragao.misto && dragao.apoio.inevitavel);
        assert_eq!((dragao.rende[Aba::Pvp as usize], dragao.rende[Aba::Forca as usize]), (4.0, 0.0));
        assert_eq!(ler("3", "Cada vez que causa danos, aumenta o seu Ninjutsu em 5%.").rende, [0.0; REGRAS.len()]);
        let apoio = |texto: &str| duelo::ler_apoio(&limpo(texto));
        assert!(apoio("Sasuke tem Super Armadura, é imune a Debuffs").armadura);
        let contra = apoio("Causa Suprimir a super armadura para 1 rodada até 7 unidades");
        assert!(contra.suprime && !contra.armadura);
        assert_eq!(apoio("Se Jiraiya for derrotado, ele revive com 30% PV").revive, 0.3);
        assert_eq!(apoio("Fushin sofrerá 30% menos danos").reduz, 0.3);
        assert!(apoio("Tem grandes chances de escapar de ataques").esquiva > 0.0);
        assert_eq!(apoio("Ataca uma unidade e causa Queda"), duelo::Apoio::default());
    }

    #[test]
    fn no_pvp_diz_contra_quem_vence() {
        let ninjas: [(u32, &str, &[u32]); 5] = [(10_000_101, "", &[]), (20, "A", &[2, 6]), (30, "B", &[3, 6]), (40, "C", &[4, 6]), (50, "D", &[6])];
        let fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        let conta = Conta { ranking: Some(topo_com([50, 50, 50], &[])), ..conta(fortes(&[10_000_101, 20, 30, 40, 50])) };
        let sugestao = montar_em(&fichas, conta, Aba::Pvp);
        let placar = sugestao.placar.unwrap();
        assert_eq!((placar.vitorias, placar.times.len(), placar.com_os_atributos), (3, 3, None));
        assert_eq!(placar.times[0].ninjas[1], "D");
    }

    #[test]
    fn no_exame_o_time_e_para_o_andar() {
        let ninjas: [(u32, &str, &[u32]); 7] =
            [(10_000_101, "", &[]), (20, "A", &[2, 6]), (30, "B", &[3, 6]), (40, "C", &[4, 6]), (50, "D", &[6]), (900, "Vilão", &[1, 2]), (901, "Chefe", &[6])];
        let fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        let no_andar = |inimigos: &[u32]| {
            let andar = exame::Andar { numero: 541, inimigos: inimigos.to_vec(), recomendado: 2000.0, meu_poder: 1000.0 };
            montar(&fichas, Conta { exame: Some(andar), ..conta(fortes(&[10_000_101, 20, 30, 40, 50])) }, Aba::Exame, &|| false)
        };
        // Há andares com um inimigo só, e um que falta nas fichas não derruba os outros.
        for inimigos in [&[900, 901, 900, 901][..], &[901], &[900, 77]] {
            let montagem = no_andar(inimigos).unwrap();
            let sugestao = &montagem.sugestoes[0];
            assert!(sugestao.ninjas.iter().all(|ninja| ninja.id < 900 || principal(ninja.id).is_some()));
            assert!(sugestao.observacao.starts_with("Andar 541, contra ") && sugestao.observacao.contains("50% do recomendado"), "{}", sugestao.observacao);
            assert!(!montagem.aviso.unwrap_or_default().contains("ranking"));
        }
        assert!(no_andar(&[]).unwrap_err().contains("todos os andares"));
        // No meio de uma luta sobra o último andar visto: o de outro não serve.
        let velho = exame::Andar { numero: 5, inimigos: vec![900], ..exame::Andar::default() };
        let no_10 = montar(&fichas, Conta { exame: Some(velho), patente: 10, ..conta(fortes(&[10_000_101, 20, 30, 40, 50])) }, Aba::Exame, &|| false);
        assert!(no_10.unwrap_err().contains("não mandou o andar"));
        let sem = montar(&fichas, conta(fortes(&[10_000_101, 20, 30, 40, 50])), Aba::Exame, &|| false);
        assert!(sem.unwrap_err().contains("não mandou o andar"));
    }

    #[test]
    fn diz_que_ninja_buscar() {
        // Falta só o C, que fecha a corrente; o E também falta e não ajuda.
        let ninjas: [(u32, &str, &[u32]); 7] =
            [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[3]), (40, "C [Versão]", &[4, 6]), (50, "D", &[6]), (51, "D2", &[5, 6]), (60, "E", &[])];
        let mut fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        fichas.ler_origens(&fechar("<row>\n<id>40</id>\n<eliteDungeon>4</eliteDungeon>\n</row>\n"), &fechar("")).unwrap();
        let mut topo = topo_com([20, 30, 40], &[1]);
        topo.extend(topo_com([20, 30, 60], &[1]));
        let conta = Conta { ranking: Some(topo), ..conta(fortes(&[10_000_101, 20, 30, 50, 51])) };
        let montagem = montar(&fichas, conta, Aba::Evoluir, &|| false).unwrap();
        let evolucao = montagem.evolucao.unwrap();
        assert_eq!(evolucao.times, 6);
        assert_eq!(evolucao.listas.iter().map(|lista| lista.titulo).collect::<Vec<_>>(), ["Para o PvP", "Para a Ilusão", "Para o PvE (chefes)"]);
        let pvp = &evolucao.listas[0];
        let alvos: Vec<_> = pvp.alvos.iter().map(|alvo| (&*alvo.nome, &*alvo.motivo, &*alvo.origem)).collect();
        assert_eq!(alvos, [("C [Versão]", "Em 3 times do ranking.", "Fragmentos nas instâncias de elite.")], "{evolucao:#?}");
        assert!(pvp.alvos[0].ganho.starts_with('+') && pvp.alvos[0].time.contains(&"C [Versão]".to_owned()));
        // O nome com a versão não pode parecer outro ninja.
        assert!(!pvp.sobre.contains("mas a conta não"), "{}", pvp.sobre);
        // Fechar a corrente também rende na Ilusão de Perseguição.
        assert_eq!((&*evolucao.listas[1].alvos[0].nome, &*evolucao.listas[1].alvos[0].motivo), ("C [Versão]", "Na de Perseguição."), "{evolucao:#?}");
        assert_eq!(evolucao.principais.iter().filter(|principal| principal.atual).count(), 1);
        // Sem o ranking não há com o que comparar.
        assert!(montar(&fichas, self::conta(fortes(&[10_000_101, 20, 30, 50])), Aba::Evoluir, &|| false).unwrap_err().contains("ranking"));
    }

    #[test]
    fn diz_o_que_pegar_nos_pacotes() {
        let ninjas: [(u32, &str, &[u32]); 6] =
            [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[3]), (40, "C", &[4, 6]), (50, "D", &[6]), (60, "E", &[])];
        let mut fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        fichas.pacotes = Some(pacotes::testes::catalogo());
        let com = |topo: Vec<TimeDoRanking>, itens: &[(u32, u32)], cartas: &[(u32, u32)]| {
            let itens = itens.iter().map(|(id, quantos)| (*id, *quantos, String::new())).collect();
            let bolsa = Some(pacotes::Bolsa { itens, cartas: cartas.to_vec(), ..Default::default() });
            let conta = Conta { ranking: Some(topo), bolsa, ..conta(fortes(&[10_000_101, 20, 30, 50])) };
            montar(&fichas, conta, Aba::Evoluir, &|| false).unwrap().evolucao.unwrap()
        };
        // O C fecha a corrente e é a escolha; o E não ajuda. Vale mesmo se o ranking não usa o C.
        for time in [[20, 30, 40], [20, 30, 50]] {
            let evolucao = com(topo_com(time, &[1]), &[(1, 2), (3, 1)], &[(400, 25)]);
            let [resgate, outra] = &evolucao.resgates[..] else { panic!("{evolucao:#?}") };
            assert_eq!((&*resgate.nome, resgate.recruta, &*resgate.como), ("C", true, "Escolha em Um (2 unidades): fica com 85 de 80 fragmentos."));
            assert!(outra.nome == "E" && !outra.recruta && outra.como.starts_with("Outra opção d"), "{outra:?}");
            assert!(evolucao.sobre_os_resgates.contains("Outros pacotes (1)"), "{}", evolucao.sobre_os_resgates);
            assert_eq!(evolucao.listas[0].alvos[0].origem, "Já dá para recrutar com o que está na sua bolsa.");
        }
        let evolucao = com(topo_com([20, 30, 40], &[1]), &[(1, 1)], &[(400, 25)]);
        assert!(!evolucao.resgates[0].recruta && evolucao.sobre_os_resgates.starts_with("Nenhum pacote fecha"));
        assert!(evolucao.listas[0].alvos[0].origem.ends_with("Você tem 25 de 80 fragmentos."), "{evolucao:#?}");
        // Sem ninguém que ajude, as opções do pacote aparecem do mesmo jeito.
        let evolucao = com(topo_com([20, 30, 40], &[1]), &[(3, 1)], &[]);
        assert_eq!(evolucao.resgates.iter().map(|resgate| &*resgate.nome).collect::<Vec<_>>(), ["E"]);
        assert!(evolucao.sobre_os_resgates.starts_with("Nenhum ninja novo"), "{}", evolucao.sobre_os_resgates);
        // O pacote dentro do pacote entra na conta, e quem não cabe nela é dito.
        let evolucao = com(topo_com([20, 30, 40], &[1]), &[(6, 1)], &[(400, 60)]);
        assert_eq!((&*evolucao.resgates[0].nome, &*evolucao.resgates[0].como), ("C", "Escolha em Grande, no Um: fica com 90 de 80 fragmentos."));
        // Fragmentos soltos, sem pacote, não entram.
        assert!(com(topo_com([20, 30, 40], &[1]), &[(9, 1)], &[(400, 80)]).resgates.is_empty());
    }

    #[test]
    fn diz_que_invocacao_pegar_no_bau() {
        let ninjas: [(u32, &str, &[u32]); 4] = [(10_000_101, "", &[]), (20, "A", &[2]), (30, "B", &[3]), (50, "D", &[6])];
        let mut fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        fichas.pacotes = Some(pacotes::testes::catalogo());
        // Só a Lesma, a 24, segue os ataques do time.
        let invocacao = |id: u32| Habilidade { id, ..habilidade(1) };
        for id in [20_000_633, 20_000_635] {
            fichas.habilidades.insert(id, invocacao(id));
        }
        fichas.habilidades.insert(20_000_634, Habilidade { persegue: BAIXA | ALTA | QUEDA | REPULSA, alvos: 4, vezes: 2, rende: [4.0; REGRAS.len()], ..invocacao(20_000_634) });
        let com = |quantos: u32, minhas: Option<Vec<u32>>| {
            let bolsa = Some(pacotes::Bolsa { itens: vec![(5, quantos, String::new())], ..Default::default() });
            // Uma de outra classe é a mesma invocação.
            let ranking = Some(topo_com([20, 30, 50], &[1, 20_000_734]));
            let conta = Conta { ranking, bolsa, invocacoes: minhas, ..conta(fortes(&[10_000_101, 20, 30, 50])) };
            montar(&fichas, conta, Aba::Evoluir, &|| false).unwrap().evolucao.unwrap()
        };
        let evolucao = com(1, Some(Vec::new()));
        let [lesma, cobra, _] = &evolucao.invocacoes[..] else { panic!("{evolucao:#?}") };
        assert_eq!((&*lesma.nome, &*lesma.como, &*lesma.retrato), ("Lesma", "Escolha em Baú: fica com 80 de 80 fragmentos. Em 3 times do ranking.", "assets/bag/item/20000024.png"));
        assert!(lesma.ganho > cobra.ganho && cobra.como.starts_with("Outra opção de Baú:"), "{evolucao:#?}");
        // Com dois baús pega as duas; a que já tem não aparece.
        assert!(com(2, Some(Vec::new())).invocacoes[..2].iter().all(|uma| uma.como.starts_with("Escolha em")));
        let evolucao = com(1, Some(vec![20_000_024]));
        assert_eq!(evolucao.invocacoes.iter().map(|uma| &*uma.nome).collect::<Vec<_>>(), ["Cobra", "Touro"]);
        assert!(evolucao.sobre_as_invocacoes.contains("Lesma, que você já tem"), "{}", evolucao.sobre_as_invocacoes);
        assert!(com(1, None).sobre_as_invocacoes.contains("confira"));
        assert!(com(1, Some(vec![20_000_023, 20_000_024, 20_000_025])).sobre_as_invocacoes.starts_with("Você já tem todas"));
        // Só com fragmentos ela não fica completa, e o texto diz isso.
        let evolucao = com(1, Some(vec![20_000_023, 20_000_024]));
        assert!(evolucao.invocacoes[0].como.contains("fica com 5 de 80") && evolucao.sobre_as_invocacoes.contains("Nenhuma fica completa"), "{evolucao:#?}");
        assert!(com(0, None).sobre_as_invocacoes.starts_with("Você não tem baús"));
    }

    #[test]
    fn diz_se_vale_trocar_de_principal() {
        // Só o 201 começa a corrente que os ninjas do jogador perseguem.
        let ninjas: [(u32, &str, &[u32]); 5] = [(10_000_101, "[Azul]", &[]), (10_000_201, "[Rubro]", &[]), (20, "A", &[2]), (30, "B", &[3]), (40, "C", &[4])];
        let mut fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 6, 6, 6]));
        fichas.talentos.insert(10_000_201, vec![vec![1, 1, 1, 1]]);
        let conta = Conta { ranking: Some(topo_com([20, 30, 40], &[1])), ..conta(fortes(&[10_000_101, 20, 30, 40])) };
        let evolucao = montar(&fichas, conta, Aba::Evoluir, &|| false).unwrap().evolucao.unwrap();
        assert_eq!((&*evolucao.principais[0].nome, evolucao.principais[0].atual), ("Rubro", false), "{evolucao:#?}");
        assert!(evolucao.principais[0].vence > 55.0, "{evolucao:#?}");
        assert_eq!(evolucao.formacao, None);
    }

    #[test]
    fn evoluir_parte_da_comp_do_pvp() {
        let ninjas: [(u32, &str, &[u32]); 6] =
            [(10_000_101, "[Azul]", &[]), (20, "A", &[2]), (30, "B", &[3]), (40, "C", &[4]), (50, "D", &[6]), (60, "E", &[])];
        let fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[6, 1, 6, 6]));
        let com = |formacao: &[u32]| {
            let conta = Conta { ranking: Some(topo_com([20, 30, 40], &[1])), formacao: formacao.to_vec(), ..conta(fortes(&[10_000_101, 20, 30, 40, 50, 60])) };
            let mut pvp: Vec<String> = montar_em(&fichas, conta.clone(), Aba::Pvp).ninjas.iter().map(|ninja| ninja.nome.clone()).collect();
            pvp.retain(|nome| nome != "Seu personagem");
            (pvp, montar(&fichas, conta, Aba::Evoluir, &|| false).unwrap().evolucao.unwrap())
        };
        let (pvp, evolucao) = com(&[30, 50, 60]);
        assert!(pvp.len() == 3 && pvp.iter().all(|nome| evolucao.time_de_hoje.contains(nome)), "{pvp:?} {evolucao:#?}");
        // A comp do PvP é a régua, e fica no meio dela: contar vitórias fáceis esconderia qualquer melhora.
        let meu = evolucao.principais.iter().find(|principal| principal.atual).unwrap();
        // Com três rivais iguais o placar anda de terço em terço: um dos dois do meio é o mais perto da metade.
        assert!((30.0..70.0).contains(&meu.vence), "{evolucao:#?}");
        assert!(evolucao.formacao.unwrap().vence < meu.vence);
        // Formação igual, incompleta ou com um ninja que a lista não tem: não há com o que comparar.
        assert!([&[20, 30][..], &[20, 30, 99], &[20, 30, 40]].iter().all(|formacao| com(formacao).1.formacao.is_none()));
    }

    #[test]
    #[ignore = "precisa das fichas do jogo em FICHAS"]
    fn evoluir_com_as_fichas_do_jogo() {
        let pasta = std::env::var("FICHAS").unwrap();
        let ler = |nome: &str| std::fs::read(format!("{pasta}/{nome}")).unwrap();
        let arquivos = ["skillcfg.xml", "ninjaskillcfg.xml", "ninjainfocfg.xml", "talentskillconfigcfg.xml"].map(ler);
        let mut fichas = Fichas::ler(arquivos.each_ref().map(Vec::as_slice)).unwrap();
        fichas.ler_origens(&ler("ninjacollectninjacfg.xml"), &ler("ninjahirestorecfg.xml")).unwrap();
        let mut todos: Vec<_> = fichas.dos_ninjas.keys().copied().filter(|id| (11_000_000..11_100_000).contains(id)).collect();
        todos.sort_unstable();
        let topo: Vec<_> = (0..50usize).map(|i| {
            let classe = PRINCIPAL_DE_TESTE[i % 5];
            let talentos = fichas.talentos[&classe].iter().map(|linha| linha[i % 4]).collect();
            let ninjas = [5, 8, 1].iter().enumerate().map(|(j, casa)| (todos[(i * 53 + j * 131) % todos.len()], Some(*casa))).collect();
            TimeDoRanking { ninjas, principal: Some((classe, Some(2))), talentos, ..TimeDoRanking::default() }
        }).collect();
        let mut ids: Vec<_> = todos.iter().copied().step_by(9).take(80).collect();
        ids.push(10_000_301);
        let conta = Conta { ranking: Some(topo), ..conta(meus(&ids)) };
        for aba in [Aba::Pvp, Aba::Evoluir] {
            let inicio = std::time::Instant::now();
            let montagem = montar(&fichas, conta.clone(), aba, &|| false).unwrap();
            println!("{aba:?} em {:?}: {:#?}", inicio.elapsed(), montagem.evolucao);
            montagem.sugestoes.iter().for_each(|s| println!("{} {:?}", s.nota, s.placar.as_ref().map(|placar| placar.vitorias)));
        }
    }

    #[test]
    fn o_time_da_classe_so_desempata() {
        let nota = |classe: u32| {
            let ninjas: [(u32, &str, &[u32]); 5] = [(classe, "[Eu]", &[]), (11_009_721, "A", &[2]), (11_002_281, "B", &[3]), (11_002_371, "C", &[4]), (11_003_341, "D", &[6])];
            let fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[1]));
            let (mut busca, _) = preparar(&fichas, conta(meus(&ninjas.map(|ninja| ninja.0))), &[], Aba::Pvp, &|| false).unwrap();
            let casa = |id: u32| busca.unidades.iter().position(|unidade| unidade.id == id).unwrap();
            let time = |tres: Tres| Time { ordem: [casa(tres[0]), casa(tres[1]), casa(tres[2]), busca.principal], talentos: Vec::new(), ajuda: None, esotericas: [true; TAMANHO_DO_TIME], invocacao: None };
            let (dela, outro) = (time([11_002_371, 11_009_721, 11_002_281]), time([11_003_341, 11_009_721, 11_002_281]));
            // Sem ranking não há com o que desempatar.
            assert_eq!(busca.no_mundo(&dela), 0.0);
            busca.mundo = vec![0.5; busca.unidades.len()];
            busca.mundo[busca.principal] = 0.0;
            [busca.no_mundo(&dela), busca.no_mundo(&outro)]
        };
        assert_eq!(nota(10_000_101), [0.5 + DA_CLASSE, 0.5]);
        // Com outro principal, o mesmo time não ganha nada.
        assert_eq!(nota(10_000_501), [0.5, 0.5]);
    }

    #[test]
    fn o_topo_pesa_mais_que_o_fundo() {
        let ninjas: [(u32, &str, &[u32]); 5] = [(10_000_101, "[Azul]", &[]), (20, "A", &[2]), (30, "B [X]", &[3]), (40, "C", &[4]), (50, "D", &[6])];
        let fichas = com_vida(fichas(&HABILIDADES, &ninjas, &[1]));
        let time = |posicao: u32, ninjas: [u32; 3], casas: [usize; 4]| TimeDoRanking {
            ninjas: ninjas.into_iter().zip(casas.map(Some)).collect(),
            principal: Some((10_000_101, Some(casas[3]))),
            posicao,
            ..TimeDoRanking::default()
        };
        assert_eq!([0, 1, 10, 11, 25, 26].map(|posicao| time(posicao, [20, 30, 40], [2, 4, 7, 6]).peso()), [1, 3, 3, 2, 2, 1]);
        // Dois do fundo contra um do topo: vale a casa do topo.
        let ranking = vec![time(1, [20, 30, 40], [2, 4, 7, 6]), time(40, [20, 30, 40], [5, 1, 8, 3]), time(41, [20, 30, 40], [5, 1, 8, 3]), time(42, [20, 30, 50], [5, 1, 8, 3])];
        let conta = Conta { ranking: Some(ranking), ..conta(fortes(&[10_000_101, 20, 30, 40])) };
        let sugestao = montar_em(&fichas, conta.clone(), Aba::Pvp);
        assert_eq!(sugestao.ninjas.iter().map(|ninja| ninja.casa).collect::<Vec<_>>(), [2, 4, 7, 6]);
        let montagem = montar(&fichas, conta.clone(), Aba::Padrao, &|| false).unwrap();
        let padrao = montagem.padrao.unwrap();
        assert_eq!(padrao.modelo.iter().map(|ninja| (&*ninja.nome, ninja.casa)).collect::<Vec<_>>(), [("A", 2), ("B [X]", 4), ("C", 7), ("Seu personagem", 6)]);
        assert!(padrao.sobre_o_modelo.contains("do 1º do ranking, que usa a sua classe"), "{}", padrao.sobre_o_modelo);
        let usados: Vec<_> = padrao.ninjas.iter().map(|ninja| (&*ninja.nome, ninja.times, ninja.no_topo, ninja.tem)).collect();
        assert_eq!(usados, [("A", 4, 1, true), ("B [X]", 4, 1, true), ("C", 3, 1, true), ("D", 1, 0, false)]);
        assert_eq!(padrao.ninjas[0].onde, "Age em 1º (4). Casa mais usada: na frente no centro (3).");
        assert_eq!((padrao.trios[0].times, padrao.trios[0].no_topo, &padrao.trios[1].faltam[..]), (3, 1, &["D".to_owned()][..]));
        assert_eq!((&*padrao.principais, &*padrao.vezes[0].quem, &*padrao.vezes[0].onde), ("Azul 4", "A 4", "Fica na frente 4."));
        assert_eq!(padrao.vezes[3].quem, "Personagem principal 4");
        // Com menos de 10 times não há meta; com 11, saem os percentis 50, 75 e 90 da soma.
        assert!(padrao.stack.is_empty());
        let com_fichas = |i: u32| {
            let fichas = [20, 30, 40, 10_000_101].map(|id| Ninja { id, iniciativa: Some(f64::from(100 + i)), ..Ninja::default() });
            TimeDoRanking { fichas: fichas.to_vec(), ..time(i + 1, [20, 30, 40], [2, 4, 7, 6]) }
        };
        let onze = Conta { ranking: Some((0..11).map(com_fichas).collect()), ..conta.clone() };
        let stack = montar(&fichas, onze, Aba::Stack, &|| false).unwrap().padrao.unwrap().stack;
        assert!(stack[0].onde.starts_with("Ranking: 420 / 430 / 436 (11 times)."), "{stack:#?}");
        assert_eq!((stack.len(), &*stack[1].onde), (5, "1º ataque 105 / 108 / 109"));
        // Com o time do jogador: onde ele está, quanto falta para passar mais cinco e o que upar em cada um.
        let mut minha = Conta { ranking: Some((0..11).map(com_fichas).collect()), formacao: vec![20, 30, 40], ..conta.clone() };
        minha.ninjas.iter_mut().for_each(|ninja| ninja.iniciativa = Some(102.0));
        let stack = montar(&fichas, minha, Aba::Stack, &|| false).unwrap().padrao.unwrap().stack;
        assert!(stack[0].onde.ends_with("na frente de 18% deles. Com +17 de 1º ataque você passa mais 5."), "{stack:#?}");
        assert_eq!((stack.len(), &*stack[1].onde), (9, "Falta 1º ataque +6 (5%), contra o mesmo ninja no ranking."));
        // Sem as casas ou sem o ranking não inventa nada.
        let sem = |ranking| montar(&fichas, Conta { ranking, ..conta.clone() }, Aba::Padrao, &|| false);
        let vazio = sem(Some(vec![sem_casas(vec![20, 30, 40]); 3])).unwrap().padrao.unwrap();
        assert!(vazio.modelo.is_empty() && vazio.vezes.is_empty() && vazio.ninjas[0].onde.is_empty());
        assert!(sem(None).unwrap_err().contains("ranking"));
    }

    const PRINCIPAL_DE_TESTE: [u32; 5] = [10_000_101, 10_000_201, 10_000_301, 10_000_401, 10_000_501];

    #[test]
    #[ignore = "precisa das fichas do jogo em FICHAS"]
    fn com_as_fichas_do_jogo() {
        let pasta = std::env::var("FICHAS").unwrap();
        let ler = |nome: &str| std::fs::read(format!("{pasta}/{nome}")).unwrap();
        let arquivos = ["config__skill__SkillCFG.xml", "config__skill__NinjaSkillCFG.xml", "config__user__NinjaInfoCFG.xml", "config__skill__TalentSkillConfigCFG.xml"].map(ler);
        let inicio = std::time::Instant::now();
        let fichas = Fichas::ler(arquivos.each_ref().map(Vec::as_slice)).unwrap();
        println!("leitura {:?}", inicio.elapsed());
        let mut todos: Vec<_> = fichas.dos_ninjas.keys().copied().filter(|id| (11_000_000..11_100_000).contains(id)).collect();
        todos.sort_unstable();
        // Quantos golpes de cada tipo machucam, e quantos inimigos acertam.
        let mut contagem = std::collections::BTreeMap::new();
        for h in fichas.habilidades.values().filter(|h| h.tipo < 3) {
            *contagem.entry((h.tipo, h.rende[Aba::Pvp as usize] as u32)).or_insert(0) += 1;
        }
        println!("(tipo, alvos no PvP): {contagem:?}");
        for (passo, quantos, exato) in [(61, 9, true), (47, 9, true), (5, 120, false)] {
            let mut ids: Vec<_> = todos.iter().copied().step_by(passo).take(quantos).collect();
            ids.push(10_000_301);
            let mut meus = meus(&ids);
            meus.iter_mut().for_each(|ninja| ninja.nivel = 90);
            let inicio = std::time::Instant::now();
            let ajudas = [18, 17, 52, 37, 1, 10, 35, 22];
            let conta = Conta {
                ninjas: meus.clone(),
                taticas: (!exato).then(|| (0..12).map(|i| tatica(&format!("T{i}"), i % 9, 2, 10.0)).collect()),
                ajudas: (!exato).then(|| ajudas.map(|id| (id, 8)).to_vec()),
                ..Conta::default()
            };
            let para_as_outras = conta.clone();
            let montagem = na_forca(&fichas, conta);
            println!("{quantos} ninjas em {:?}: {montagem:#?}", inicio.elapsed());
            for aba in [Aba::Coracao, Aba::Vontade, Aba::Pvp, Aba::Raposa].into_iter().filter(|_| !exato) {
                let inicio = std::time::Instant::now();
                let montagem = montar(&fichas, para_as_outras.clone(), aba, &|| false).unwrap();
                println!("{aba:?} em {:?}", inicio.elapsed());
                for s in montagem.sugestoes {
                    println!("  {} {:?} {:?} {}", s.nota, s.ninjas, s.ajuda, s.observacao);
                }
            }
            if !exato || montagem.is_err() {
                continue;
            }
            let mut unidades: Vec<_> = meus.iter().filter_map(|n| Unidade::nova(&fichas, n, SEM_ESCALA)).collect();
            unidades.retain(|u| principal(u.id).is_some() || u.serve());
            let principal = unidades.len() - 1;
            let talentos = Talentos { linhas: fichas.talentos[&10_000_301].clone(), invocacao: None };
            let busca = busca(&fichas, unidades, principal, talentos);
            let achado = busca.melhores(&|| false)[0].1;
            let n = busca.unidades.len();
            let mut melhor = 0f64;
            for codigo in 0..n.pow(4) {
                let ordem = std::array::from_fn(|i| codigo / n.pow(i as u32) % n);
                for t in 0..1024usize {
                    let talentos = (0..5).map(|i| t >> (2 * i) & 3).collect();
                    let time = Time { ordem, talentos, ajuda: None, esotericas: [true; 4], invocacao: None };
                    if !ordem.contains(&principal) || !busca.permitido(&time) {
                        break;
                    }
                    melhor = melhor.max(busca.lutar(&time).dano);
                }
            }
            println!("busca {achado}, todos {melhor}");
            assert!(achado >= melhor * 0.98);
        }
    }
}
