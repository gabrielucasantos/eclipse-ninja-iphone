//! Onde gastar os materiais para ganhar 1º ataque: a Ajuda Ninja, o Pergaminho Secreto e os `extras`. Os custos e os ganhos vêm das
//! tabelas do jogo; o que o jogador já tem, do que o jogo mostrou. Só aconselha: não gasta nada.

use super::padrao::Vez;
use super::*;

pub mod extras;

/// Os nós da Ajuda Ninja, os pergaminhos e as folhas deles, na ordem que `Tabelas::ler` espera.
pub const ARQUIVOS: [&str; 3] =
    ["config/ninjaaid/ninjaaidcfg.xml", "config/secretroll/secretrollitemcfg.xml", "config/secretroll/secretcanjuanitemcfg.xml"];

/// O número na bolsa e o nome de cada material, na ordem de `Passo::custo`.
const MATERIAIS: [(u32, &str); 3] =
    [(10_190_675, "Poções de Treino"), (10_190_903, "Páginas do Pergaminho"), (10_190_904, "Elixires de Mantra")];
/// Quantas linhas mostrar de cada sistema do que já dá para fazer, e do que falta juntar.
const LINHAS: usize = 6;
const PROXIMOS: usize = 2;

/// Os pergaminhos na ordem de prioridade do jogador, que desempata os que rendem igual: o nome no arquivo do jogo e em
/// português.
const ESTUDO: [(&str, &str); 40] = [
    ("Intense Power", "Força da Fúria"),
    ("Potential Destruction", "Força Destruidora"),
    ("Burst", "Detonação"),
    ("Ferocity", "Perseverança"),
    ("Lethal Attack", "Ataque Fatal"),
    ("Vital Strike", "Golpe Fatal (Shuriken)"),
    ("Continuous Attack", "Golpe em Cadeia"),
    ("Consecutive Attacks", "Acertos Consecutivos"),
    ("Absolute Stealth", "Jutsu Secreto Mortal"),
    ("Thriving Growth", "Prosperidade"),
    ("Confusion Jutsu", "Jutsu de Desorientação"),
    ("Ninjutsu Shield", "Escudo de Ninjutsu"),
    ("Stabbing", "Empalamento"),
    ("Guardian", "Redução de Dano"),
    ("Rejuvenation", "Regeneração"),
    ("Ninjutsu Master", "Maestria"),
    ("One-hit Shatter", "Ataque Rompedor"),
    ("Defense Enhancement", "Bênção da Defesa"),
    ("Impale Capability", "Punção Ninja"),
    ("Storm Break", "Ruptura Penetrante"),
    ("Recovery Technique", "Jutsu de Cura"),
    ("Ninjutsu Burst", "Explosão de Ninjutsu"),
    ("Fatal Strike", "Golpe Fatal (Mãozinha)"),
    ("Blazing Star", "Meteoro de Fogos Voadores"),
    ("Resistance Enhancement", "Proteção Ninja"),
    ("Physical Charge", "Agressão Física"),
    ("Adamantine Bastion", "Invulnerabilidade"),
    ("InnerStrength", "Fortaleza"),
    ("Energy Overflow", "Abundância de Energia"),
    ("Vitality", "Brilho de Vitalidade"),
    ("Severe Restraint", "Jutsu de Controle"),
    ("Ultimate Protection", "Guarda Forte"),
    ("Arcane Mastery", "Arcane Mastery"),
    ("Stoneskin", "Pele de Pedra"),
    ("Damage Protection", "Proteção Contra Dano"),
    ("Preservation", "Defesa Firme"),
    ("Inner Focus", "Destreza"),
    ("Fighter", "Combatividade"),
    ("Restraint", "Técnica do Acorrentamento"),
    ("Shadow Barrage", "Golpes Consecutivos"),
];

/// Até onde o jogador já foi em cada sistema.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recursos {
    pub ajuda: Vec<Assistente>,
    pub pergaminhos: Vec<Pergaminho>,
    pub invocacoes: Vec<extras::Invocacao>,
    pub pecas: Vec<extras::Peca>,
    /// As joias e runas da bolsa: o número, a exp e quantas.
    pub joias: Vec<(u32, u32, u32)>,
}

/// Um ninja liberado da Ajuda Ninja.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Assistente {
    pub numero: u32,
    /// O nível que está abrindo, e quantos nós dele já abriu.
    pub nivel: u32,
    pub abertos: u32,
    /// Quanto o jogo cobra pelo próximo nó: confere se a tabela foi lida do lugar certo.
    pub custo: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pergaminho {
    pub id: u32,
    pub nivel: u32,
    /// O número e o nível de cada folha.
    pub folhas: Vec<(u32, u32)>,
}

impl Recursos {
    /// Os números na ordem de `DADOS_DOS_NOS`, em jogo.rs.
    pub fn da_ajuda(lista: &[Vec<Vec<f64>>]) -> Vec<Assistente> {
        let ler = |dados: &Vec<Vec<f64>>| {
            let numero = |i: usize| dados[i].first().map_or(0, |valor| *valor as u32);
            let abertos = dados[4].iter().filter(|aberto| **aberto > 0.0).count() as u32;
            (numero(1) > 0).then(|| Assistente { numero: numero(0), nivel: numero(2), abertos, custo: numero(3) })
        };
        lista.iter().filter_map(ler).collect()
    }

    /// Os números na ordem de `DADOS_DOS_PERGAMINHOS`, em jogo.rs.
    pub fn dos_pergaminhos(lista: &[Vec<Vec<f64>>]) -> Vec<Pergaminho> {
        let ler = |dados: &Vec<Vec<f64>>| {
            let numero = |i: usize| dados[i].first().map_or(0, |valor| *valor as u32);
            let folhas = dados[3].iter().zip(&dados[4]).map(|(id, nivel)| (*id as u32, *nivel as u32)).collect();
            (numero(2) == 1 && dados[3].len() == dados[4].len()).then(|| Pergaminho { id: numero(0), nivel: numero(1), folhas })
        };
        lista.iter().filter_map(ler).collect()
    }
}

#[derive(Debug, Default)]
struct No {
    nivel: u32,
    no: u32,
    custo: u32,
    /// O 1º ataque de todos os nós até este.
    iniciativa: u32,
}

/// Quanto custa chegar em um nível, e o 1º ataque que ele dá no total.
#[derive(Clone, Debug, Default)]
struct Nivel {
    custos: Vec<u32>,
    iniciativa: u32,
}

#[derive(Debug, Default)]
pub struct Tabelas {
    /// O ninja e os nós dele, na ordem de abrir, pelo número que o servidor usa.
    ajuda: HashMap<u32, (u32, Vec<No>)>,
    /// O nome no arquivo e os níveis: páginas e elixires.
    pergaminhos: HashMap<u32, (String, BTreeMap<u32, Nivel>)>,
    /// Páginas e moedas.
    folhas: HashMap<u32, BTreeMap<u32, Nivel>>,
    /// Sem elas o resto ainda vale.
    pub extras: Option<extras::Tabelas>,
}

impl Tabelas {
    /// Os arquivos na ordem de `ARQUIVOS`.
    pub fn ler(arquivos: [&[u8]; 3]) -> Result<Self, String> {
        let [ajuda, pergaminhos, folhas] = arquivos;
        let mut novas = Self::default();
        linhas(ajuda, |linha| {
            // 1 054 10 13: o número do ninja, o nível e o nó.
            let numero_dele = um(linha, "id").get(1..4).and_then(|numero| numero.parse().ok()).unwrap_or(0);
            let no = No { nivel: numero(linha, "level"), no: numero(linha, "node"), custo: numero(linha, "cost"), iniciativa: numero(linha, "attribute6") };
            novas.ajuda.entry(numero_dele).or_insert_with(|| (numero(linha, "ninjaId"), Vec::new())).1.push(no);
        })?;
        novas.ajuda.values_mut().for_each(|(_, nos)| nos.sort_by_key(|no| (no.nivel, no.no)));
        let nivel = |linha: &Linha| Nivel { custos: numeros(linha, "needCosts"), iniciativa: numero(linha, "attrValue6") };
        linhas(pergaminhos, |linha| {
            let nome = || (um(linha, "itemName").replace('\u{a0}', " "), BTreeMap::new());
            novas.pergaminhos.entry(numero(linha, "itemId")).or_insert_with(nome).1.insert(numero(linha, "lvl"), nivel(linha));
        })?;
        linhas(folhas, |linha| {
            novas.folhas.entry(numero(linha, "itemId")).or_default().insert(numero(linha, "lvl"), nivel(linha));
        })?;
        let vazia = novas.ajuda.is_empty() || novas.pergaminhos.is_empty() || novas.folhas.is_empty();
        if vazia { Err("As tabelas de custo mudaram de formato.".into()) } else { Ok(novas) }
    }

    /// O que falta abrir a este ninja. Nada se o custo que o jogo cobra não é o da tabela.
    fn da_ajuda(&self, dele: &Assistente, fichas: &Fichas) -> Option<Caminho> {
        let (ninja, nos) = self.ajuda.get(&dele.numero)?;
        let feitos = nos.iter().filter(|no| no.nivel < dele.nivel).count() + dele.abertos as usize;
        if nos.get(feitos)?.custo != dele.custo {
            return None;
        }
        let mut antes = feitos.checked_sub(1).map_or(0, |i| nos[i].iniciativa);
        let passos = nos[feitos..].iter().map(|no| {
            let ganho = no.iniciativa.saturating_sub(antes);
            antes = no.iniciativa;
            Passo { custo: [no.custo, 0, 0], moedas: 0, ganho, ate: format!("nível {} nó {}", no.nivel, no.no) }
        });
        let nome = fichas.ninjas.get(ninja).map_or("Ninja sem nome", |ficha| ficha.nome.trim());
        Some(Caminho { sistema: "Ajuda Ninja", nome: nome.to_owned(), de: format!("nível {} nó {}", dele.nivel, dele.abertos), passos: passos.collect() })
    }

    /// Para o pergaminho subir, todas as folhas dele precisam estar no nível seguinte.
    fn do_pergaminho(&self, dele: &Pergaminho) -> Option<Caminho> {
        let (nome, niveis) = self.pergaminhos.get(&dele.id)?;
        let mut antes = niveis.get(&dele.nivel)?.iniciativa;
        let mut passos = Vec::new();
        for (nivel, tabela) in niveis.range(dele.nivel + 1..) {
            let [paginas, elixires] = tabela.custos[..] else {
                return None;
            };
            let mut passo = Passo { custo: [0, paginas, elixires], moedas: 0, ganho: tabela.iniciativa.saturating_sub(antes), ate: format!("nível {nivel}") };
            antes = tabela.iniciativa;
            // As que já passaram deste nível não custam nada.
            for (folha, _) in dele.folhas.iter().filter(|(_, tem)| tem < nivel) {
                let [paginas, moedas] = self.folhas.get(folha)?.get(nivel)?.custos[..] else {
                    return None;
                };
                passo.custo[1] += paginas;
                passo.moedas += u64::from(moedas);
            }
            passos.push(passo);
        }
        let nome = ESTUDO.iter().find(|(ingles, _)| ingles == nome).map_or(&**nome, |(_, nosso)| nosso);
        Some(Caminho { sistema: "Pergaminho", nome: nome.to_owned(), de: format!("nível {}", dele.nivel), passos })
    }

    fn caminhos(&self, recursos: &Recursos, fichas: &Fichas) -> Vec<Caminho> {
        let prioridade = |dele: &&Pergaminho| {
            let nome = self.pergaminhos.get(&dele.id).map_or("", |(nome, _)| nome);
            ESTUDO.iter().position(|(ingles, _)| *ingles == nome).unwrap_or(ESTUDO.len())
        };
        let mut pergaminhos: Vec<_> = recursos.pergaminhos.iter().collect();
        pergaminhos.sort_by_key(prioridade);
        let da_ajuda = recursos.ajuda.iter().filter_map(|dele| self.da_ajuda(dele, fichas));
        da_ajuda.chain(pergaminhos.into_iter().filter_map(|dele| self.do_pergaminho(dele))).collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Passo {
    /// De cada um dos `MATERIAIS`.
    custo: [u32; 3],
    moedas: u64,
    ganho: u32,
    ate: String,
}

impl Passo {
    fn somar(&mut self, outro: &Self) {
        (0..3).for_each(|i| self.custo[i] += outro.custo[i]);
        self.moedas += outro.moedas;
        self.ganho += outro.ganho;
        self.ate.clone_from(&outro.ate);
    }

    fn falta(&self, tem: [u32; 3]) -> [u32; 3] {
        std::array::from_fn(|i| self.custo[i].saturating_sub(tem[i]))
    }
}

struct Caminho {
    sistema: &'static str,
    nome: String,
    de: String,
    passos: Vec<Passo>,
}

impl Caminho {
    /// A soma dos passos a partir de `feitos`, um a mais por vez.
    fn trechos(&self, feitos: usize) -> impl Iterator<Item = (usize, Passo)> {
        self.passos[feitos..].iter().enumerate().scan(Passo::default(), move |soma, (i, passo)| {
            soma.somar(passo);
            Some((feitos + i + 1, soma.clone()))
        })
    }
}

/// Um trecho de um caminho: o número dele e o que custa e rende.
type Trecho = (usize, Passo);
/// O que fazer agora, o que fazer depois e o que sobra.
type Alocado = (Vec<Trecho>, Vec<Trecho>, [u32; 3]);

/// O melhor uso de `tem`, um trecho por vez, sempre o que mais rende pelo que gasta; e, com o que sobrar, o que mais
/// rende pelo que falta juntar. No empate vale o primeiro caminho. Um material escasso pesa mais que um que sobra.
fn alocar(caminhos: &[Caminho], tem: [u32; 3]) -> Alocado {
    let valor = |custo: [u32; 3]| (0..3).map(|i| f64::from(custo[i]) / f64::from(tem[i].max(1))).sum::<f64>();
    let rende = |passo: &Passo, custo: [u32; 3]| f64::from(passo.ganho) / valor(custo);
    let melhor = |a: Option<(f64, usize, usize, Passo)>, b: (f64, usize, usize, Passo)| match a {
        Some(a) if a.0 >= b.0 => Some(a),
        _ => Some(b),
    };
    let mut resta = tem;
    let mut feitos = vec![0; caminhos.len()];
    let mut agora: Vec<Trecho> = Vec::new();
    loop {
        let cabem = caminhos.iter().enumerate().flat_map(|(i, caminho)| {
            let cabem = caminho.trechos(feitos[i]).take_while(|(_, passo)| passo.falta(resta) == [0; 3]);
            cabem.filter(|(_, passo)| passo.ganho > 0).map(move |(ate, passo)| (rende(&passo, passo.custo), i, ate, passo))
        });
        let Some((_, i, ate, passo)) = cabem.fold(None, melhor) else {
            break;
        };
        feitos[i] = ate;
        (0..3).for_each(|m| resta[m] -= passo.custo[m]);
        match agora.iter_mut().find(|(outro, _)| *outro == i) {
            Some((_, soma)) => soma.somar(&passo),
            None => agora.push((i, passo)),
        }
    }
    let mut depois: Vec<_> = caminhos.iter().enumerate().filter_map(|(i, caminho)| {
        let faltam = caminho.trechos(feitos[i]).filter(|(_, passo)| passo.ganho > 0 && passo.falta(resta) != [0; 3]);
        faltam.map(|(ate, passo)| (rende(&passo, passo.falta(resta)), i, ate, passo)).fold(None, melhor)
    }).collect();
    depois.sort_by(|a, b| b.0.total_cmp(&a.0));
    (agora, depois.into_iter().map(|(_, i, _, passo)| (i, passo)).collect(), resta)
}

fn quantos(custo: [u32; 3], nomes: &[&str; 3]) -> String {
    let partes = nomes.iter().zip(custo).filter(|(_, quantos)| *quantos > 0).map(|(nome, quantos)| format!("{quantos} {nome}"));
    partes.collect::<Vec<_>>().join(", ")
}

/// As linhas de um sistema: no máximo `limites` do que já dá para fazer e do que falta juntar.
fn escrever(linhas: &mut Vec<Vez>, sistema: &str, caminhos: &[Caminho], (agora, depois, sobra): &Alocado, nomes: &[&str; 3], atributo: &str, limites: (usize, usize)) {
    for (i, (qual, passo)) in agora.iter().take(limites.0).enumerate() {
        let moedas = if passo.moedas > 0 { format!(" e {} moedas", passo.moedas) } else { String::new() };
        let onde = format!("Do {} ao {}: +{} de {atributo}. Gasta {}{moedas}.", caminhos[*qual].de, passo.ate, passo.ganho, quantos(passo.custo, nomes));
        linhas.push(Vez { quem: format!("{}. {sistema}: {}", i + 1, caminhos[*qual].nome), onde });
    }
    let resto: Vec<u32> = agora.iter().skip(limites.0).map(|(_, passo)| passo.ganho).collect();
    if !resto.is_empty() {
        linhas.push(Vez { quem: format!("{sistema}: e mais {}", resto.len()), onde: format!("+{} de {atributo}. Gaste os de cima e monte de novo para ver.", resto.iter().sum::<u32>()) });
    }
    for (qual, passo) in depois.iter().take(limites.1) {
        let onde = format!("Até o {}: +{} de {atributo}. Falta juntar {}.", passo.ate, passo.ganho, quantos(passo.falta(*sobra), nomes));
        linhas.push(Vez { quem: format!("Depois, {sistema}: {}", caminhos[*qual].nome), onde });
    }
}

fn na_bolsa(conta: &Conta, id: u32) -> u32 {
    let itens = conta.bolsa.iter().flat_map(|bolsa| &bolsa.itens);
    itens.filter(|(item, ..)| *item == id).map(|(_, quantos, _)| quantos).sum()
}

/// As linhas da aba Stack que dizem onde gastar.
pub(super) fn montar(fichas: &Fichas, conta: &Conta) -> Vec<Vez> {
    let aviso = |quem: &str, onde: &str| Vez { quem: quem.into(), onde: onde.into() };
    let Some(tabelas) = &fichas.custos else {
        return vec![aviso("Sem as tabelas de custo", "O jogo não entregou os custos agora. Tente de novo mais tarde.")];
    };
    let mut linhas = Vec::new();
    if conta.bolsa.is_none() {
        linhas.push(aviso("Sua bolsa não veio", "Abra a bolsa no jogo e monte de novo: por enquanto a conta é como se ela estivesse vazia."));
    }
    let tem = MATERIAIS.map(|(id, _)| na_bolsa(conta, id));
    let caminhos = tabelas.caminhos(&conta.recursos, fichas);
    let (agora, depois, sobra) = alocar(&caminhos, tem);
    let materiais = MATERIAIS.iter().zip(tem).map(|((_, nome), quantos)| format!("{quantos} {nome}")).collect::<Vec<_>>().join(", ");
    let total: u32 = agora.iter().map(|(_, passo)| passo.ganho).sum();
    let resultado = if agora.is_empty() { "Nada que dê 1º ataque cabe nisso ainda.".to_owned() } else { format!("Gastando na ordem abaixo: +{total} de 1º ataque.") };
    linhas.push(Vez { quem: "Com o que você tem".into(), onde: format!("{materiais}. {resultado}") });
    // Cada sistema gasta o seu material: as linhas de um não podem esconder as do outro.
    let nomes = MATERIAIS.map(|(_, nome)| nome);
    for sistema in ["Ajuda Ninja", "Pergaminho"] {
        let dele = |trechos: &[Trecho]| trechos.iter().filter(|(qual, _)| caminhos[*qual].sistema == sistema).cloned().collect::<Vec<_>>();
        escrever(&mut linhas, sistema, &caminhos, &(dele(&agora), dele(&depois), sobra), &nomes, "1º ataque", (LINHAS, PROXIMOS));
    }
    if conta.recursos.ajuda.is_empty() {
        linhas.push(aviso("Ajuda Ninja", "Não deu para ler seus níveis. Abra uma vez a tela da Ajuda Ninja no jogo e monte de novo."));
    } else {
        let fora = conta.recursos.ajuda.iter().filter(|dele| dele.custo > 0 && tabelas.da_ajuda(dele, fichas).is_none()).count();
        if fora > 0 {
            linhas.push(Vez { quem: "Ajuda Ninja".into(), onde: format!("{fora} ninjas ficaram de fora: o custo que o jogo cobra não bate com a tabela.") });
        }
    }
    if conta.recursos.pergaminhos.is_empty() {
        linhas.push(aviso("Pergaminho Secreto", "Abra uma vez a tela do Pergaminho Secreto no jogo e monte de novo: o app só vê seus níveis por ela."));
    }
    match &tabelas.extras {
        Some(extras) => linhas.extend(extras::montar(extras, fichas, conta)),
        None => linhas.push(aviso("Invocação, runas e magatamas", "O jogo não entregou as tabelas agora. Tente de novo mais tarde.")),
    }
    linhas
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::io::Write;

    pub fn fechar(texto: &str) -> Vec<u8> {
        let mut fechado = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        fechado.write_all(texto.as_bytes()).unwrap();
        fechado.finish().unwrap()
    }

    pub fn linha(campos: &[(&str, &str)]) -> String {
        let campos: String = campos.iter().map(|(nome, valor)| format!("\t\t<{nome}>{valor}</{nome}>\n")).collect();
        format!("\t<row>\n{campos}\t</row>\n")
    }

    /// Dois ninjas com dois níveis de dois nós, e dois pergaminhos iguais de uma folha.
    fn tabelas() -> Tabelas {
        let mut ajuda = String::new();
        for (numero, ninja) in [("001", "20"), ("002", "30")] {
            for (nivel, no, custo, iniciativa) in [("01", "01", "3", "0"), ("01", "02", "3", "22"), ("02", "01", "8", "22"), ("02", "02", "8", "72")] {
                let id = format!("1{numero}{nivel}{no}");
                ajuda += &linha(&[("id", &id), ("ninjaId", ninja), ("level", nivel), ("node", no), ("cost", custo), ("attribute6", iniciativa)]);
            }
        }
        let mut pergaminhos = String::new();
        for (id, nome) in [("1000001", "Shadow Barrage"), ("1000002", "Arcane\u{a0}Mastery")] {
            pergaminhos += &linha(&[("itemId", id), ("itemName", nome), ("lvl", "1"), ("attrValue6", "0")]);
            pergaminhos += &linha(&[("itemId", id), ("itemName", nome), ("lvl", "2"), ("needCosts", "2"), ("needCosts", "4"), ("attrValue6", "18")]);
        }
        let folhas = linha(&[("itemId", "7"), ("lvl", "1")]) + &linha(&[("itemId", "7"), ("lvl", "2"), ("needCosts", "2"), ("needCosts", "50000")]);
        Tabelas::ler([&fechar(&ajuda), &fechar(&pergaminhos), &fechar(&folhas)]).unwrap()
    }

    fn assistente(numero: u32, nivel: u32, abertos: u32, custo: u32) -> Assistente {
        Assistente { numero, nivel, abertos, custo }
    }

    pub fn conta(bolsa: &[(u32, u32)], recursos: Recursos) -> Conta {
        let itens = bolsa.iter().map(|(id, quantos)| (*id, *quantos, String::new())).collect();
        Conta { bolsa: Some(pacotes::Bolsa { itens, cartas: Vec::new() }), recursos, ..Conta::default() }
    }

    #[test]
    fn gasta_primeiro_onde_rende_mais() {
        let fichas = Fichas { custos: Some(tabelas()), ..Fichas::default() };
        // O 1 está no fim do nível 1; o 2, no começo dele, onde cada poção rende mais.
        let recursos = Recursos { ajuda: vec![assistente(1, 2, 0, 8), assistente(2, 1, 0, 3)], ..Recursos::default() };
        let linhas = montar(&fichas, &conta(&[(10_190_675, 7)], recursos.clone()));
        assert_eq!(linhas[1].onde, "Do nível 1 nó 0 ao nível 1 nó 2: +22 de 1º ataque. Gasta 6 Poções de Treino.");
        // Sobra uma poção: para os 50 do nível 2 faltam 15.
        assert_eq!(linhas[2].onde, "Até o nível 2 nó 2: +50 de 1º ataque. Falta juntar 15 Poções de Treino.");
        // As pilhas da bolsa somam, e com 38 dá para tudo.
        let linhas = montar(&fichas, &conta(&[(10_190_675, 30), (10_190_675, 8)], recursos));
        assert!(linhas[0].onde.contains("38 Poções de Treino") && linhas[0].onde.ends_with("+122 de 1º ataque."), "{linhas:#?}");
        assert!(linhas.iter().all(|linha| !linha.quem.starts_with("Depois")), "{linhas:#?}");
    }

    #[test]
    fn o_estudo_desempata_os_pergaminhos() {
        let fichas = Fichas { custos: Some(tabelas()), ..Fichas::default() };
        let pergaminho = |id: u32, folha: u32| Pergaminho { id, nivel: 1, folhas: vec![(7, folha)] };
        let de = |lista| conta(&[(10_190_903, 4), (10_190_904, 4)], Recursos { pergaminhos: lista, ..Recursos::default() });
        let linhas = montar(&fichas, &de(vec![pergaminho(1_000_001, 1), pergaminho(1_000_002, 1)]));
        assert_eq!(linhas[1].quem, "1. Pergaminho: Arcane Mastery");
        assert_eq!(linhas[1].onde, "Do nível 1 ao nível 2: +18 de 1º ataque. Gasta 4 Páginas do Pergaminho, 4 Elixires de Mantra e 50000 moedas.");
        assert_eq!(linhas[2].quem, "Depois, Pergaminho: Golpes Consecutivos");
        // O que já tem a folha pronta custa menos e passa na frente.
        let linhas = montar(&fichas, &de(vec![pergaminho(1_000_001, 2), pergaminho(1_000_002, 1)]));
        assert_eq!(linhas[1].quem, "1. Pergaminho: Golpes Consecutivos");
    }

    #[test]
    fn nao_inventa_quando_o_custo_nao_bate() {
        let fichas = Fichas { custos: Some(tabelas()), ..Fichas::default() };
        let recursos = Recursos { ajuda: vec![assistente(1, 1, 0, 99), assistente(2, 2, 2, 0)], ..Recursos::default() };
        let linhas = montar(&fichas, &conta(&[(10_190_675, 100)], recursos));
        assert!(linhas[0].onde.contains("Nada que dê 1º ataque"), "{linhas:#?}");
        assert!(linhas.iter().any(|linha| linha.onde.starts_with("1 ninjas ficaram de fora")), "{linhas:#?}");
        assert!(linhas.iter().any(|linha| linha.quem == "Pergaminho Secreto"));
    }

    #[test]
    fn le_o_que_o_jogo_mostra() {
        let lista = [vec![vec![1.0], vec![1.0], vec![2.0], vec![8.0], vec![1.0, 0.0]], vec![vec![2.0], vec![0.0], vec![1.0], vec![3.0], vec![0.0, 0.0]]];
        assert_eq!(Recursos::da_ajuda(&lista), [assistente(1, 2, 1, 8)]);
        let lista = [vec![vec![5.0], vec![3.0], vec![1.0], vec![7.0, 8.0], vec![4.0, 3.0]], vec![vec![6.0], vec![1.0], vec![0.0], vec![], vec![]]];
        assert_eq!(Recursos::dos_pergaminhos(&lista), [Pergaminho { id: 5, nivel: 3, folhas: vec![(7, 4), (8, 3)] }]);
    }

    /// Com os arquivos de verdade, em `EN_TABELAS`, na ordem de `ARQUIVOS`.
    #[test]
    #[ignore]
    fn com_as_tabelas_do_jogo() {
        let pasta = std::path::PathBuf::from(std::env::var("EN_TABELAS").unwrap());
        let ler = |nome: &str| std::fs::read(pasta.join(nome)).unwrap();
        let tabelas = Tabelas::ler([&ler("ajuda"), &ler("pergaminhos"), &ler("folhas")]).unwrap();
        assert_eq!((tabelas.ajuda.len(), tabelas.pergaminhos.len(), tabelas.folhas.len()), (54, 40, 18));
        assert!(tabelas.pergaminhos.values().all(|(nome, _)| ESTUDO.iter().any(|(ingles, _)| ingles == nome)));
        let ajuda = (1..=54).map(|numero| assistente(numero, 1, 0, 3)).collect();
        let pergaminhos = tabelas.pergaminhos.keys().map(|id| Pergaminho { id: *id, nivel: 1, folhas: vec![(1_000_001, 1), (1_000_002, 1)] }).collect();
        let fichas = Fichas { custos: Some(tabelas), ..Fichas::default() };
        let inicio = std::time::Instant::now();
        let linhas = montar(&fichas, &conta(&[(10_190_675, 60_000), (10_190_903, 9_000), (10_190_904, 5_000)], Recursos { ajuda, pergaminhos, ..Recursos::default() }));
        println!("{:?} {linhas:#?}", inicio.elapsed());
    }
}
