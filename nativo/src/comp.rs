//! Monta o melhor time para a aba Força da Ilusão Infinita, a que aumenta o dano de perseguição, com os
//! ninjas do jogador. Só sugere: nada muda no jogo.
//!
//! A conta de verdade é do servidor. Aqui a luta é simulada com as fichas do jogo, com os bônus que os
//! textos das passivas descrevem e com as regras do simulador de correntes da tela de talentos.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::sync::OnceLock;

const HABILIDADES: &str = "config/skill/skillcfg.xml";
const DOS_NINJAS: &str = "config/skill/ninjaskillcfg.xml";
const NINJAS: &str = "config/user/ninjainfocfg.xml";
const TALENTOS: &str = "config/skill/talentskillconfigcfg.xml";
/// Na ordem que `Fichas::ler` espera.
pub const ARQUIVOS: [&str; 4] = [HABILIDADES, DOS_NINJAS, NINJAS, TALENTOS];

/// O principal e mais três.
const TAMANHO_DO_TIME: usize = 4;
/// O jogo encerra a luta depois desta rodada.
const RODADAS: usize = 10;
/// O chakra chega a 20 na primeira rodada, 40 na segunda, até o limite.
const CHAKRA_POR_RODADA: i32 = 20;
const CHAKRA_MAXIMO: i32 = 100;
/// A aba Força dá +1000% ao dano de perseguição.
const PESO_DA_PERSEGUICAO: f64 = 11.0;
/// O chefe da aba, Gamachu, pode ser derrubado e lançado; é imune a buffs e debuffs, e fraco contra terra.
const FRAQUEZA: u32 = 5;
const DANO_NA_FRAQUEZA: f64 = 0.2;
const TALENTOS_POR_LINHA: usize = 4;
const SUGESTOES: usize = 3;
/// A busca divide o trabalho; o jogo continua aberto atrás.
const LINHAS_DE_EXECUCAO: usize = 4;
/// Onde fica quem age em 1º, 2º, 3º e 4º: as casas vão de 0 a 8, por linhas, e a coluna da direita é a da frente.
const CASAS: [usize; TAMANHO_DO_TIME] = [2, 5, 8, 1];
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
    contra_fraqueza: f64,
}

#[derive(Clone, Debug, Default)]
struct Ficha {
    nome: String,
    /// Valor inicial e crescimento, para quando o jogo ainda não mandou os atributos.
    ataque: (f64, f64),
    ninjutsu: (f64, f64),
    /// Dois da mesma série não entram juntos.
    serie: u32,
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
#[derive(Clone, Debug, Default, Deserialize)]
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
    /// Vale uma vez por ninja do time que está em `grupos`.
    por_membro: bool,
    /// O chakra é por ninja que recebe, e não um só para o time.
    cada: bool,
    #[serde(flatten)]
    soma: Soma,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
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

#[derive(Default)]
pub struct Fichas {
    habilidades: HashMap<u32, Habilidade>,
    dos_ninjas: HashMap<u32, Vec<u32>>,
    ninjas: HashMap<u32, Ficha>,
    /// Cinco linhas de quatro: esotérica, ataque padrão e três de habilidades.
    talentos: HashMap<u32, Vec<Vec<u32>>>,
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

fn ler_habilidade(linha: &Linha) -> Habilidade {
    let descricao = limpo(um(linha, "desc"));
    let causas = numeros(linha, "exStates");
    let perseguidos = numeros(linha, "beHitState1");
    // As duas listas usam números diferentes para os mesmos estados.
    let somar = |valores: &[u32], tabela: [(u32, u8); 4]| {
        tabela.iter().filter(|(numero, _)| valores.contains(numero)).fold(0, |soma, (_, bit)| soma | bit)
    };
    let por_combo = perseguidos.contains(&4);
    let elementos = numeros(linha, "ninJutsuTypeList");
    let fracos = elementos.iter().filter(|elemento| **elemento == FRAQUEZA).count();
    Habilidade {
        id: numero(linha, "id"),
        nome: um(linha, "name").to_owned(),
        icone: numero(linha, "iconId"),
        aparece: um(linha, "showIcon") == "1",
        tipo: numero(linha, "type"),
        taijutsu: numeros(linha, "type1").first() == Some(&0),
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
        contra_fraqueza: 1.0 + DANO_NA_FRAQUEZA * fracos as f64 / elementos.len().max(1) as f64,
    }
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
            // Dos três golpes do ataque padrão, é o último que causa o estado.
            let mut todas = numeros(linha, "specials");
            todas.extend(numeros(linha, "normals").last());
            todas.extend(numeros(linha, "skills"));
            fichas.dos_ninjas.insert(numero(linha, "id"), todas);
        })?;
        linhas(ninjas, |linha| {
            let nome = [um(linha, "name"), um(linha, "title")].join(" ").trim().to_owned();
            let atributo = |inicio, crescimento| (numero(linha, inicio), numero(linha, crescimento));
            let ficha = Ficha {
                nome,
                ataque: atributo("baseBodyAttack", "growthBodyAttack"),
                ninjutsu: atributo("baseNinjaAttack", "growthNinjaAttack"),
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
#[derive(Clone, Debug, Default)]
pub struct Ninja {
    pub id: u32,
    pub nivel: u32,
    pub ataque: Option<f64>,
    pub ninjutsu: Option<f64>,
    /// As habilidades depois do segundo despertar, que substituem as da ficha.
    pub despertas: Vec<u32>,
    /// As habilidades da carta de assistência, que substituem as da ficha de quem não despertou.
    pub assistencia: Vec<u32>,
}

impl Ninja {
    /// Os números na ordem de `DADOS_DO_NINJA`, em jogo.rs.
    pub fn do_jogo(dados: &[Vec<f64>]) -> Option<Self> {
        let [id, nivel, ataque, ninjutsu, despertas, assistencia] = dados else {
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
            despertas: ids(despertas),
            assistencia: ids(assistencia),
        })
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

struct Unidade<'a> {
    id: u32,
    nome: &'a str,
    /// O nome sem a versão: "Itachi Uchiha [Susanoo]" é Itachi Uchiha.
    pessoa: &'a str,
    serie: u32,
    grupos: &'a [i32],
    ataque: f64,
    ninjutsu: f64,
    habilidades: Vec<&'a Habilidade>,
}

/// O que o jogo já mandou, dividido pela estimativa, para os que ele não mandou ficarem na mesma escala.
#[derive(Clone, Copy)]
struct Escala {
    ataque: f64,
    ninjutsu: f64,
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
            razoes.get(razoes.len() / 2).copied().unwrap_or(1.0)
        };
        Self { ataque: medir(|n| n.ataque, |f| f.ataque), ninjutsu: medir(|n| n.ninjutsu, |f| f.ninjutsu) }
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
            despertas.retain(|h| h.aparece);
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
        Some(Self {
            id: ninja.id,
            nome: &ficha.nome,
            pessoa: ficha.nome.split(['[', '【']).next().unwrap_or_default().trim(),
            serie: ficha.serie,
            grupos: &ficha.grupos,
            ataque: ninja.ataque.unwrap_or_else(|| estimar(ficha.ataque, ninja.nivel) * escala.ataque),
            ninjutsu: ninja.ninjutsu.unwrap_or_else(|| estimar(ficha.ninjutsu, ninja.nivel) * escala.ninjutsu),
            habilidades,
        })
    }

    fn dano(&self, habilidade: &Habilidade, soma: &Soma) -> f64 {
        let (atributo, aumento) =
            if habilidade.taijutsu { (self.ataque, soma.ataque) } else { (self.ninjutsu, soma.ninjutsu) };
        let (peso, do_tipo) = match habilidade.tipo {
            1 => (PESO_DA_PERSEGUICAO, soma.perseguicao),
            2 => (1.0, soma.esoterica),
            _ => (1.0, soma.padrao),
        };
        // O crítico dá metade do dano a mais.
        let aumentos = (1.0 + aumento / 100.0) * (1.0 + (do_tipo + soma.dano) / 100.0) * (1.0 + soma.critico / 200.0);
        atributo * peso * aumentos * habilidade.contra_fraqueza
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
    /// Quem solta a esotérica; os outros guardam o chakra do time.
    esotericas: [bool; TAMANHO_DO_TIME],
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
    unidades: [&'a Unidade<'a>; TAMANHO_DO_TIME],
    habilidades: Vec<Vec<&'a Habilidade>>,
    usos: Vec<Vec<u32>>,
    ativos: Vec<Ativo<'a>>,
    somas: [Soma; TAMANHO_DO_TIME],
    chakra: i32,
    resultado: Resultado,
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
    perseguicoes: u32,
    /// A corrente mais longa: quem começou, com o quê, e os que perseguiram.
    corrente: Vec<Passo>,
    /// Quem chegou a soltar a esotérica.
    soltaram: [bool; TAMANHO_DO_TIME],
}

impl Luta<'_> {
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

    /// Os que valem desde o começo só por algumas rodadas.
    fn vencer(&mut self, rodada: usize) {
        for ativo in &self.ativos {
            if ativo.bonus.quando.is_empty() && ativo.bonus.dura > 0 && ativo.bonus.dura == rodada {
                for (soma, _) in self.somas.iter_mut().zip(ativo.recebe).filter(|(_, recebe)| *recebe) {
                    soma.somar(&ativo.bonus.soma, -ativo.vezes);
                }
            }
        }
    }

    fn lutar(mut self, esotericas: [bool; TAMANHO_DO_TIME]) -> Resultado {
        // O que o time ganha no começo da luta soma ao chakra da primeira rodada.
        self.chakra = CHAKRA_POR_RODADA;
        self.acontecer(Quando::Sempre, None, 0);
        let mut pronta: Vec<usize> = Vec::new();
        for lista in &self.habilidades {
            pronta.push(lista.iter().find(|h| h.tipo == 2).map_or(0, |h| h.entrada));
        }
        for rodada in 0..RODADAS {
            self.vencer(rodada);
            self.chakra = self.chakra.max((CHAKRA_POR_RODADA * (rodada as i32 + 1)).min(CHAKRA_MAXIMO));
            self.acontecer(Quando::Rodada, None, rodada);
            self.usos.iter_mut().for_each(|usos| usos.fill(0));
            for quem in 0..TAMANHO_DO_TIME {
                let achar = |tipo| self.habilidades[quem].iter().position(|h| h.tipo == tipo);
                let (esoterica, padrao) = (achar(2), achar(0));
                let mut ataca = true;
                if let Some(i) = esoterica {
                    let habilidade = self.habilidades[quem][i];
                    if esotericas[quem] && rodada >= pronta[quem] && self.chakra >= habilidade.chakra {
                        self.chakra -= habilidade.chakra;
                        pronta[quem] = rodada + habilidade.recarga.max(1);
                        ataca = habilidade.imediata;
                        self.resultado.soltaram[quem] = true;
                        self.atacar(quem, i, rodada);
                        self.acontecer(Quando::Esoterica, Some(quem), rodada);
                    }
                }
                if let Some(i) = padrao.filter(|_| ataca) {
                    self.atacar(quem, i, rodada);
                    self.acontecer(Quando::Atacar, Some(quem), rodada);
                }
            }
        }
        self.resultado
    }

    fn atacar(&mut self, dono: usize, i: usize, rodada: usize) {
        let inicial = self.habilidades[dono][i];
        self.resultado.dano += self.unidades[dono].dano(inicial, &self.somas[dono]);
        // O estado costuma sair no golpe repetido, que depende do combo.
        let aumento = if inicial.tipo == 0 { 1.0 + self.somas[dono].combo / 100.0 } else { 1.0 };
        let chance = (inicial.chance * aumento).min(1.0);
        let (mut estado, mut combo) = (inicial.causa, inicial.golpes);
        let mut corrente = vec![Passo { quem: dono, habilidade: i, estado, combo }];
        loop {
            // A vez de perseguir começa em quem atacou e segue a ordem de ação; os que dependem só do
            // combo entram se ninguém persegue o estado.
            let achar = |serve: &dyn Fn(&Habilidade) -> bool| {
                (0..TAMANHO_DO_TIME).map(|passo| (dono + passo) % TAMANHO_DO_TIME).find_map(|quem| {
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
            self.resultado.dano += chance * self.unidades[quem].dano(habilidade, &self.somas[quem]);
            self.resultado.perseguicoes += 1;
            corrente.push(Passo { quem, habilidade: i, estado, combo });
            self.acontecer(Quando::Perseguir, Some(quem), rodada);
        }
        if corrente.len() > self.resultado.corrente.len() {
            self.resultado.corrente = corrente;
        }
    }
}

struct Busca<'a> {
    fichas: &'a Fichas,
    unidades: Vec<Unidade<'a>>,
    principal: usize,
    talentos: Talentos,
}

impl<'a> Busca<'a> {
    fn habilidades(&self, time: &Time) -> Vec<Vec<&'a Habilidade>> {
        let da_posicao = |&quem: &usize| {
            if quem != self.principal {
                return self.unidades[quem].habilidades.clone();
            }
            let escolhidos = self.talentos.linhas.iter().zip(&time.talentos).filter_map(|(linha, &i)| linha.get(i));
            escolhidos.chain(&self.talentos.invocacao).filter_map(|id| self.fichas.habilidades.get(id)).collect()
        };
        time.ordem.iter().map(da_posicao).collect()
    }

    fn lutar(&self, time: &Time) -> Resultado {
        let habilidades = self.habilidades(time);
        let unidades = time.ordem.map(|quem| &self.unidades[quem]);
        let mut ativos = Vec::new();
        for (dono, lista) in habilidades.iter().enumerate() {
            let mut textos = Vec::new();
            for (texto, efeitos) in lista.iter().filter(|h| h.tipo > 2).filter_map(|h| bonus_da(h.id)) {
                if textos.contains(&texto) {
                    continue;
                }
                textos.push(texto);
                for bonus in efeitos {
                    let membros = || unidades.iter().filter(|u| u.tem(&bonus.grupos)).count() as f64;
                    let limite = if bonus.limite == 0 { TAMANHO_DO_TIME } else { bonus.limite };
                    let mut dados = 0;
                    let recebe = std::array::from_fn(|i| {
                        let serve = match bonus.para {
                            Para::Eu => i == dono,
                            Para::Quem => false,
                            Para::Time => bonus.por_membro || unidades[i].tem(&bonus.grupos),
                        };
                        dados += usize::from(serve);
                        serve && dados <= limite
                    });
                    let vezes = if bonus.por_membro { membros() } else { 1.0 };
                    let aciona: [bool; TAMANHO_DO_TIME] =
                        std::array::from_fn(|i| {
                            bonus.de.as_ref().map_or(i == dono, |de| unidades[i].tem(de) && !(bonus.outros && i == dono))
                        });
                    if bonus.para != Para::Quem {
                        ativos.push(Ativo { bonus, aciona, recebe, vezes, acumulos: 0 });
                        continue;
                    }
                    // Cada um acumula o seu.
                    for quem in (0..TAMANHO_DO_TIME).filter(|quem| aciona[*quem]) {
                        let so_ele = std::array::from_fn(|i| i == quem);
                        ativos.push(Ativo { bonus, aciona: so_ele, recebe: so_ele, vezes, acumulos: 0 });
                    }
                }
            }
        }
        let usos = habilidades.iter().map(|lista| vec![0; lista.len()]).collect();
        let resultado = Resultado::default();
        let luta = Luta { unidades, habilidades, usos, ativos, somas: Default::default(), chakra: 0, resultado };
        luta.lutar(time.esotericas)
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
                for quem in 0..self.unidades.len() {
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
        vizinhos.retain(|novo| novo != time && self.permitido(novo));
        vizinhos
    }

    fn melhorar(&self, mut time: Time) -> (Time, f64) {
        let mut nota = self.lutar(&time).dano;
        loop {
            let notas = self.vizinhos(&time).into_iter().map(|novo| {
                let nota = self.lutar(&novo).dano;
                (novo, nota)
            });
            match notas.max_by(|a, b| a.1.total_cmp(&b.1)) {
                Some((novo, melhor)) if melhor > nota => (time, nota) = (novo, melhor),
                _ => return (time, nota),
            }
        }
    }

    /// Os melhores times, com ninjas diferentes entre si.
    fn melhores(&self) -> Vec<(Time, f64)> {
        let outros: Vec<_> = (0..self.unidades.len()).filter(|&i| i != self.principal).collect();
        let mut partidas = Vec::new();
        // Cada ninja puxa a busca de pontos diferentes: um só às vezes para longe do melhor.
        for vez in 0..outros.len() * PARTIDAS {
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
                partidas.push(Time { ordem, talentos, esotericas: [true; TAMANHO_DO_TIME] });
            }
        }
        let parte = partidas.len().div_ceil(LINHAS_DE_EXECUCAO).max(1);
        let mut achados: Vec<(Time, f64)> = std::thread::scope(|escopo| {
            let buscar = |times: &[Time]| times.iter().map(|time| self.melhorar(time.clone())).collect::<Vec<_>>();
            let partes: Vec<_> = partidas.chunks(parte).map(|times| escopo.spawn(move || buscar(times))).collect();
            partes.into_iter().flat_map(|parte| parte.join().unwrap()).collect()
        });
        achados.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut vistos: Vec<Vec<usize>> = Vec::new();
        achados.retain(|(time, nota)| {
            let mut ninjas = time.ordem.to_vec();
            ninjas.sort_unstable();
            let novo = *nota > 0.0 && !vistos.contains(&ninjas);
            if novo {
                vistos.push(ninjas);
            }
            novo
        });
        achados.truncate(SUGESTOES);
        achados
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Membro {
    pub nome: String,
    /// De 0 a 8, por linhas; a coluna da direita é a da frente.
    pub casa: usize,
    pub retrato: String,
    /// A esotérica que ele deve usar.
    pub esoterica: Option<String>,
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

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Sugestao {
    /// Comparada com a melhor, que vale 100.
    pub nota: u32,
    pub perseguicoes_por_rodada: f64,
    /// Na ordem de ação.
    pub ninjas: Vec<Membro>,
    pub talentos: Vec<Item>,
    pub corrente: Vec<Elo>,
}

impl Sugestao {
    /// Os desenhos que a tela mostra.
    pub fn imagens(&self) -> impl Iterator<Item = &str> {
        let itens = self.talentos.iter().chain(self.corrente.iter().map(|elo| &elo.habilidade));
        self.ninjas.iter().map(|ninja| &*ninja.retrato).chain(itens.map(|item| &*item.icone))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Montagem {
    /// O que faltou o jogo mandar, e por isso foi estimado.
    pub aviso: Option<String>,
    pub sugestoes: Vec<Sugestao>,
}

const ABRA: &str = "Abra a formação da Ilusão Infinita uma vez e tente de novo.";

pub fn montar(fichas: &Fichas, ninjas: &[Ninja], talentos: Option<Talentos>) -> Result<Montagem, String> {
    let escala = Escala::nova(fichas, ninjas);
    let mut unidades: Vec<Unidade> = Vec::new();
    for unidade in ninjas.iter().filter_map(|ninja| Unidade::nova(fichas, ninja, escala)) {
        // O jogo às vezes repete um ninja enquanto ele muda de lugar.
        let nova = unidades.iter().all(|outra| outra.id != unidade.id);
        if nova && (principal(unidade.id).is_some() || unidade.serve()) {
            unidades.push(unidade);
        }
    }
    let do_principal = unidades.iter().position(|unidade| principal(unidade.id).is_some());
    let do_principal = do_principal.ok_or_else(|| format!("O jogo ainda não mandou seu personagem. {ABRA}"))?;
    if unidades.len() < TAMANHO_DO_TIME {
        return Err(format!("O jogo ainda não mandou seus ninjas. {ABRA}"));
    }
    let id = unidades[do_principal].id;
    let nivel = ninjas.iter().find(|ninja| ninja.id == id).map_or(1, |ninja| ninja.nivel);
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
    let aviso = (!faltas.is_empty()).then(|| format!("O jogo ainda não mandou {}: foi estimado. {ABRA}", faltas.join(" e ")));
    let busca = Busca { fichas, unidades, principal: do_principal, talentos };
    let melhores = busca.melhores();
    let maior = melhores.first().ok_or("Nenhum time com seus ninjas forma uma corrente de perseguições.")?.1;
    let sugestoes = melhores.iter().map(|(time, nota)| busca.descrever(time, *nota / maior)).collect();
    Ok(Montagem { aviso, sugestoes })
}

fn item(habilidade: &Habilidade) -> Item {
    Item { nome: habilidade.nome.clone(), icone: format!("assets/skill/40/{}.png", habilidade.icone) }
}

impl Busca<'_> {
    fn descrever(&self, time: &Time, nota: f64) -> Sugestao {
        let nome = |posicao: usize| match time.ordem[posicao] {
            quem if quem == self.principal => "Seu personagem",
            quem => self.unidades[quem].nome,
        };
        let habilidades = self.habilidades(time);
        let resultado = self.lutar(time);
        let corrente = resultado.corrente.iter().map(|passo| Elo {
            quem: nome(passo.quem).to_owned(),
            habilidade: item(habilidades[passo.quem][passo.habilidade]),
            depois: match nome_do_estado(passo.estado) {
                "" => format!("{} de combo", passo.combo),
                estado => estado.to_owned(),
            },
        });
        let ninjas = (0..TAMANHO_DO_TIME).map(|posicao| {
            let esoterica = habilidades[posicao].iter().find(|h| h.tipo == 2);
            Membro {
                nome: nome(posicao).to_owned(),
                casa: CASAS[posicao],
                retrato: format!("assets/battle/role/head_110_100/{}.png", self.unidades[time.ordem[posicao]].id),
                esoterica: esoterica.filter(|_| resultado.soltaram[posicao]).map(|h| h.nome.clone()),
            }
        });
        let talentos = self.talentos.linhas.iter().zip(&time.talentos).filter_map(|(linha, &i)| linha.get(i));
        Sugestao {
            nota: (nota * 100.0).round() as u32,
            perseguicoes_por_rodada: f64::from(resultado.perseguicoes) / RODADAS as f64,
            ninjas: ninjas.collect(),
            talentos: talentos.filter_map(|id| self.fichas.habilidades.get(id)).map(item).collect(),
            corrente: corrente.collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    const SEM_ESCALA: Escala = Escala { ataque: 1.0, ninjutsu: 1.0 };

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
        let montagem = montar(&fichas, &meus(&[10_000_101, 20, 30, 31, 40, 50]), None).unwrap();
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
        assert_eq!(unidade.dano(unidade.habilidades[0], &Soma::default()), 500.0 * PESO_DA_PERSEGUICAO);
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
        let dados = [vec![20.0], vec![90.0], vec![507.0], vec![0.0], vec![21_013_104.0], vec![0.0, 5.0]];
        let ninja = Ninja::do_jogo(&dados).unwrap();
        assert_eq!((ninja.id, ninja.nivel, ninja.ataque, ninja.ninjutsu), (20, 90, Some(507.0), None));
        assert_eq!((ninja.despertas, ninja.assistencia), (vec![21_013_104], vec![5]));
        assert!(Ninja::do_jogo(&vec![vec![]; 6]).is_none());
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
        let busca = Busca { fichas: &fichas, unidades, principal: 0, talentos };
        let resultado = busca.lutar(&Time { ordem: [0, 1, 2, 3], talentos: vec![0], esotericas: [true; 4] });
        assert_eq!(resultado.corrente.iter().map(|passo| passo.quem).collect::<Vec<_>>(), [2, 2]);
        // Por rodada, a 9 de quem atacou e três ataques de 10.
        assert_eq!(resultado.dano, RODADAS as f64 * (10.0 * PESO_DA_PERSEGUICAO + 30.0));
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
            habilidades: Vec::new(),
        };
        let usos = habilidades.iter().map(|lista| vec![0; lista.len()]).collect();
        let resultado = Resultado::default();
        let habilidades = habilidades.to_vec();
        let unidades = [&unidade; 4];
        Luta { unidades, habilidades, usos, ativos, somas: Default::default(), chakra: 0, resultado }.lutar([true; 4])
    }

    fn habilidade(tipo: u32) -> Habilidade {
        Habilidade { tipo, taijutsu: true, chance: 1.0, golpes: 1, vezes: 1, imediata: true, contra_fraqueza: 1.0, ..Default::default() }
    }

    #[test]
    fn a_esoterica_espera_o_chakra_e_a_recarga() {
        let padrao = habilidade(0);
        let ataques = |esoterica: &Habilidade| {
            let dano = lutar([vec![esoterica, &padrao], vec![], vec![], vec![]], Vec::new()).dano;
            (dano / 100.0).round() as usize - RODADAS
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
            assert!(montar(&fichas, &meus(&ids), None).is_ok(), "{quantos} ninjas");
        }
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
        assert!(montar(&fichas, &[], None).unwrap_err().contains("personagem"));
        assert!(montar(&fichas, &meus(&[10_000_101, 20]), None).unwrap_err().contains("ninjas"));
        assert!(Fichas::ler([b"x", b"x", b"x", b"x"]).is_err());
    }

    /// A busca por vizinhos acha o mesmo que testar todos os times.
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
        for (passo, quantos, exato) in [(61, 9, true), (47, 9, true), (5, 120, false)] {
            let mut ids: Vec<_> = todos.iter().copied().step_by(passo).take(quantos).collect();
            ids.push(10_000_301);
            let mut meus = meus(&ids);
            meus.iter_mut().for_each(|ninja| ninja.nivel = 90);
            let inicio = std::time::Instant::now();
            let montagem = montar(&fichas, &meus, None);
            println!("{quantos} ninjas em {:?}: {montagem:#?}", inicio.elapsed());
            if !exato || montagem.is_err() {
                continue;
            }
            let mut unidades: Vec<_> = meus.iter().filter_map(|n| Unidade::nova(&fichas, n, SEM_ESCALA)).collect();
            unidades.retain(|u| principal(u.id).is_some() || u.serve());
            let principal = unidades.len() - 1;
            let talentos = Talentos { linhas: fichas.talentos[&10_000_301].clone(), invocacao: None };
            let busca = Busca { fichas: &fichas, principal, talentos, unidades };
            let achado = busca.melhores()[0].1;
            let n = busca.unidades.len();
            let mut melhor = 0f64;
            for codigo in 0..n.pow(4) {
                let ordem = std::array::from_fn(|i| codigo / n.pow(i as u32) % n);
                for t in 0..1024usize {
                    let talentos = (0..5).map(|i| t >> (2 * i) & 3).collect();
                    let time = Time { ordem, talentos, esotericas: [true; 4] };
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
