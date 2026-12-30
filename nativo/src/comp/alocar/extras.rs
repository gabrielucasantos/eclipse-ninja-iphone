//! O resto de onde gastar: Invocação, runas da Caverna, encantamento, refino e magatamas. Só a Invocação, a runa de
//! Iniciativa e o encantamento da cabeça dão 1º ataque; o refino e as magatamas dão os outros atributos.

use super::*;

/// As joias e runas, as invocações, os livros de cada uma, as casas de cada livro, o custo delas e o de mudar de livro.
pub const ARQUIVOS: [&str; 6] = [
    "config/bag/conf/gemitemcfg.xml",
    "config/throughthebeast/summonmonstercfg.xml",
    "config/throughthebeast/beastdevelopcfg.xml",
    "config/throughthebeast/beastdevelopgraphcfg.xml",
    "config/throughthebeast/beastdevelopgridcfg.xml",
    "config/throughthebeast/beastdeveloppromotecfg.xml",
];

/// Os dados de cada peça usada, na ordem que `Peca::do_jogo` espera.
pub const DADOS_DA_PECA: [&str; 12] = [
    "id", "forgeLevel", "forgeLevelMax",
    "fumoInfo.fumoLevel", "fumoInfo.maxLevel", "fumoInfo.levelAttr.speed", "fumoInfo.levelAttr.nowLevelForgeRate", "fumoInfo.levelAttr.nextLevelForgeRate",
    "gems.id", "gems.exp", "stones.id", "stones.exp",
];

const DESBLOQUEIO: u32 = 10_840_001;
const CONTRATO: u32 = 10_840_002;
const DA_INVOCACAO: [&str; 3] = ["Unbound Runes", "Summon Contracts", ""];
const CHAVE_DA_CAVERNA: u32 = 10_800_057;
/// O encantamento da cabeça; os das outras peças não dão 1º ataque.
const ENCANTO_DA_CABECA: u32 = 10_800_066;
/// A runa de cada faixa de refino, e até que nível da peça ela serve.
const REFINO: [(u32, &str, u32); 4] = [
    (12_300_008, "Basic Refine Rune", 4),
    (12_300_009, "Medium Refine Rune", 7),
    (12_300_010, "Advanced Refine Rune", 10),
    (12_300_011, "Epic Refine Rune", u32::MAX),
];
const LUGARES: [&str; 5] = ["cabeça", "arma", "armadura", "pergaminho", "acessório"];
/// O tipo é o número do item sem os três últimos algarismos.
const INICIATIVA: u32 = 44_006;
/// O tipo, o nome e o que ele dá.
const MAGATAMAS: [(u32, &str, &str); 6] = [
    (40_702, "Magatama de Ataque", "ataque"),
    (40_704, "Magatama de Ninjutsu", "ninjutsu"),
    (40_701, "Magatama de Vida", "vida"),
    (40_703, "Magatama de Defesa", "defesa"),
    (40_705, "Magatama de Resistência", "resistência"),
    (40_706, "Magatama Arco-íris", "atributos somados"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Invocacao {
    pub id: u32,
    /// O livro que está aberto, a partir de 1.
    pub livro: u32,
    pub feitas: Vec<u32>,
    /// As que o jogo já deixa abrir.
    pub prontas: Vec<u32>,
}

/// Uma peça que um ninja usa.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Peca {
    pub ninja: u32,
    pub lugar: u32,
    pub refino: u32,
    pub refino_maximo: u32,
    pub encanto: u32,
    pub encanto_maximo: u32,
    /// O 1º ataque que o próximo nível do encantamento soma.
    pub encanto_ganho: u32,
    /// O número e a exp de cada joia e runa.
    pub joias: Vec<(u32, u32)>,
}

impl Peca {
    /// Os números na ordem de `DADOS_DA_PECA`.
    pub fn do_jogo(ninja: u32, dados: &[Vec<f64>]) -> Self {
        let decimal = |i: usize| dados[i].first().copied().unwrap_or(0.0);
        let numero = |i: usize| decimal(i) as u32;
        // A mesma conta da tela do jogo, que arredonda cada nível para baixo.
        let encanto = |taxa: usize| (decimal(5) * decimal(taxa) / 100.0).floor() as u32;
        let lugar = numero(0) / 1000 % 10;
        let par = |i: usize| dados[i].iter().zip(&dados[i + 1]).map(|(id, exp)| (*id as u32, *exp as u32));
        Self {
            ninja,
            lugar,
            refino: numero(1),
            refino_maximo: numero(2),
            encanto: numero(3),
            encanto_maximo: numero(4),
            encanto_ganho: if lugar == 1 { encanto(7).saturating_sub(encanto(6)) } else { 0 },
            joias: par(8).chain(par(10)).collect(),
        }
    }
}

#[derive(Debug, Default)]
struct Joia {
    nivel: u32,
    /// Quanta exp falta deste nível ao próximo, e quanta ela dá quando é gasta.
    sobe: u32,
    vale: u32,
    valor: u32,
}

#[derive(Debug, Default)]
struct Casa {
    desbloqueio: u32,
    moedas: u32,
    iniciativa: u32,
}

#[derive(Debug, Default)]
pub struct Tabelas {
    /// De cada tipo, por nível.
    joias: HashMap<u32, BTreeMap<u32, Joia>>,
    /// O nome e as casas comuns de cada livro.
    invocacoes: HashMap<u32, (String, Vec<Vec<u32>>)>,
    casas: HashMap<u32, Casa>,
    /// Quantos contratos para sair de cada livro.
    avancos: HashMap<u32, u32>,
}

fn tipo(joia: u32) -> u32 {
    joia / 1000
}

impl Tabelas {
    /// Os arquivos na ordem de `ARQUIVOS`.
    pub fn ler(arquivos: [&[u8]; 6]) -> Result<Self, String> {
        let [joias, invocacoes, livros, desenhos, casas, avancos] = arquivos;
        let mut novas = Self::default();
        linhas(joias, |linha| {
            let id = numero(linha, "id");
            let valor = if tipo(id) == INICIATIVA { numero(linha, "val6") } else { (1..=5).map(|i| numero::<u32>(linha, &format!("val{i}"))).sum() };
            let joia = Joia { nivel: numero(linha, "quality"), sobe: numero(linha, "levelExp"), vale: numero(linha, "matExp"), valor };
            novas.joias.entry(tipo(id)).or_default().insert(joia.nivel, joia);
        })?;
        let mut nomes = HashMap::new();
        linhas(invocacoes, |linha| {
            nomes.insert(numero::<u32>(linha, "id"), um(linha, "name").trim().to_owned());
        })?;
        let mut por_desenho = HashMap::new();
        linhas(desenhos, |linha| {
            if um(linha, "opened") == "1" {
                let casas: Vec<u32> = um(linha, "grids").split(';').filter_map(|casa| casa.parse().ok()).collect();
                por_desenho.insert(numero::<u32>(linha, "id"), casas);
            }
        })?;
        linhas(livros, |linha| {
            let id = numero(linha, "id");
            let dela = (0..8).map_while(|i| por_desenho.get(&numero::<u32>(linha, &format!("level{i}"))).cloned()).collect();
            novas.invocacoes.insert(id, (nomes.remove(&id).unwrap_or_else(|| "Invocação".into()), dela));
        })?;
        linhas(casas, |linha| {
            // As que pedem outro item são as especiais, que o livro não exige.
            if ["", "10840001"].contains(&um(linha, "costItem0")) {
                let casa = Casa { desbloqueio: numero(linha, "costItemNum0"), moedas: numero(linha, "costItemNum1"), iniciativa: numero(linha, "speed") };
                novas.casas.insert(numero(linha, "id"), casa);
            }
        })?;
        linhas(avancos, |linha| {
            novas.avancos.insert(numero(linha, "id"), numero(linha, "costNum"));
        })?;
        let vazia = novas.joias.is_empty() || novas.invocacoes.is_empty() || novas.casas.is_empty() || novas.avancos.is_empty();
        if vazia { Err("As tabelas de joias e invocações mudaram de formato.".into()) } else { Ok(novas) }
    }

    /// As casas que já dá para abrir, uma por vez; depois o resto do livro, e os livros seguintes inteiros.
    fn da_invocacao(&self, dela: &Invocacao) -> Option<Caminho> {
        let (nome, livros) = self.invocacoes.get(&dela.id)?;
        let aberto = dela.livro.checked_sub(1)? as usize;
        let do_livro = livros.get(aberto)?;
        let passo = |casas: &[u32], contratos: u32, ate: String| {
            let mut passo = Passo { custo: [0, contratos, 0], ate, ..Passo::default() };
            for casa in casas {
                let casa = self.casas.get(casa)?;
                passo.custo[0] += casa.desbloqueio;
                passo.moedas += u64::from(casa.moedas);
                passo.ganho += casa.iniciativa;
            }
            Some(passo)
        };
        let faltam: Vec<u32> = do_livro.iter().copied().filter(|casa| !dela.feitas.contains(casa)).collect();
        let feitas = do_livro.len() - faltam.len();
        let rende = |casa: &u32| self.casas.get(casa).map_or(0.0, |casa| f64::from(casa.iniciativa) / f64::from(casa.desbloqueio.max(1)));
        let (mut prontas, resto): (Vec<u32>, Vec<u32>) = faltam.into_iter().partition(|casa| dela.prontas.contains(casa) && rende(casa) > 0.0);
        prontas.sort_by(|a, b| rende(b).total_cmp(&rende(a)));
        let mut passos = Vec::new();
        for (i, casa) in prontas.iter().enumerate() {
            passos.push(passo(&[*casa], 0, format!("livro {} com {} casas", dela.livro, feitas + i + 1))?);
        }
        if !resto.is_empty() {
            passos.push(passo(&resto, 0, format!("livro {} completo", dela.livro))?);
        }
        for (i, casas) in livros.iter().enumerate().skip(aberto + 1) {
            passos.push(passo(casas, *self.avancos.get(&(i as u32))?, format!("livro {} completo", i + 1))?);
        }
        Some(Caminho { sistema: "Invocação", nome: nome.clone(), de: format!("livro {} com {feitas} casas", dela.livro), passos })
    }

    fn joia(&self, id: u32) -> Option<&Joia> {
        // 44 006 05 01, e do 9 em diante 44 006 9 1 1: o nível só vem certo da tabela.
        let nivel = id / 100 % 10;
        let nivel = if nivel == 9 { 9 + id / 10 % 10 } else { nivel };
        self.joias.get(&tipo(id))?.get(&nivel)
    }

    fn da_joia(&self, peca: &Peca, (id, exp): (u32, u32), fichas: &Fichas) -> Option<Caminho> {
        let joia = self.joia(id)?;
        let mut antes = joia;
        let mut exp = exp;
        let passos = self.joias.get(&tipo(id))?.range(joia.nivel + 1..).map(|(nivel, joia)| {
            let passo = Passo {
                custo: [antes.sobe.saturating_sub(exp), 0, 0],
                moedas: 0,
                ganho: joia.valor.saturating_sub(antes.valor),
                ate: format!("nível {nivel}"),
            };
            (antes, exp) = (joia, 0);
            passo
        });
        Some(Caminho { sistema: "", nome: onde_fica(peca, fichas), de: format!("nível {}", joia.nivel), passos: passos.collect() })
    }

    /// Onde gastar as joias deste tipo que estão na bolsa. As mais fortes que a mais fraca em uso não se gastam: se
    /// encaixam no lugar dela.
    fn das_joias(&self, qual: (u32, &str, &str), usadas: &[&Peca], bolsa: &[(u32, u32, u32)], fichas: &Fichas, limites: (usize, usize)) -> Vec<Vez> {
        let (deste, nome, atributo) = qual;
        let em_uso = || usadas.iter().flat_map(|peca| peca.joias.iter().map(move |joia| (*peca, *joia))).filter(|(_, (id, _))| tipo(*id) == deste);
        let fraca = em_uso().filter_map(|(peca, (id, _))| Some((self.joia(id)?.nivel, peca))).min_by_key(|(nivel, _)| *nivel);
        let (mut exp, mut forte) = (0, 0);
        for (id, tem, quantas) in bolsa.iter().filter(|(id, ..)| tipo(*id) == deste) {
            let Some(joia) = self.joia(*id) else { continue };
            forte = forte.max(joia.nivel);
            if fraca.is_some_and(|(nivel, _)| joia.nivel <= nivel) {
                exp += (joia.vale + tem) * quantas;
            }
        }
        let Some((nivel, peca)) = fraca else {
            let tem = format!("Ninguém do time usa, e você tem até o nível {forte} na bolsa. Encaixe.");
            return if forte > 0 { vec![Vez { quem: nome.into(), onde: tem }] } else { Vec::new() };
        };
        let mut linhas = Vec::new();
        if forte > nivel {
            let onde = format!("Na bolsa há nível {forte}, e a de {} é nível {nivel}. Troque antes de gastar.", onde_fica(peca, fichas));
            linhas.push(Vez { quem: format!("{nome}: troque"), onde });
        }
        let caminhos: Vec<_> = em_uso().filter_map(|(peca, joia)| self.da_joia(peca, joia, fichas)).collect();
        let material = format!("de exp em {nome} da bolsa");
        let conta = alocar(&caminhos, [exp, 0, 0]);
        escrever(&mut linhas, nome, &caminhos, &conta, &[&material, "", ""], atributo, limites);
        linhas
    }
}

fn do_ninja(ninja: u32, fichas: &Fichas) -> &str {
    if principal(ninja).is_some() {
        return "seu personagem";
    }
    fichas.ninjas.get(&ninja).map_or("um ninja", |ficha| ficha.nome.trim())
}

fn onde_fica(peca: &Peca, fichas: &Fichas) -> String {
    let lugar = (peca.lugar as usize).checked_sub(1).and_then(|i| LUGARES.get(i)).unwrap_or(&"peça");
    format!("{lugar} de {}", do_ninja(peca.ninja, fichas))
}

/// Primeiro o que dá 1º ataque.
pub(super) fn montar(tabelas: &Tabelas, fichas: &Fichas, conta: &Conta) -> Vec<Vez> {
    let aviso = |quem: &str, onde: String| Vez { quem: quem.into(), onde };
    let recursos = &conta.recursos;
    let tem = |id: u32| na_bolsa(conta, id);
    let mut linhas = Vec::new();

    if recursos.invocacoes.is_empty() {
        linhas.push(aviso("Invocação", "O jogo não mostrou suas invocações agora. Monte de novo.".into()));
    } else {
        let caminhos: Vec<_> = recursos.invocacoes.iter().filter_map(|dela| tabelas.da_invocacao(dela)).collect();
        let tenho = [tem(DESBLOQUEIO), tem(CONTRATO), 0];
        linhas.push(aviso("Invocação: na bolsa", format!("{} Unbound Runes e {} Summon Contracts. Algumas casas também pedem uma tarefa.", tenho[0], tenho[1])));
        escrever(&mut linhas, "Invocação", &caminhos, &alocar(&caminhos, tenho), &DA_INVOCACAO, "1º ataque", (LINHAS, PROXIMOS));
    }

    let do_time = |peca: &&Peca| conta.formacao.is_empty() || principal(peca.ninja).is_some() || conta.formacao.contains(&peca.ninja);
    let usadas: Vec<&Peca> = recursos.pecas.iter().filter(do_time).collect();
    let chaves = tem(CHAVE_DA_CAVERNA);
    let caverna = if chaves > 0 { format!("Você tem {chaves} Cave Keys: use.") } else { "Você está sem Cave Keys.".into() };
    linhas.push(aviso("Caverna", format!("{caverna} Ela sorteia runas do nível 2 ao 5, e só a de Iniciativa dá 1º ataque. A chance fica no servidor.")));
    if usadas.is_empty() {
        linhas.push(aviso("Runas, encantamento, refino e magatamas", "O jogo não mostrou seus equipamentos agora. Monte de novo.".into()));
        return linhas;
    }
    linhas.extend(tabelas.das_joias((INICIATIVA, "Runa de Iniciativa", "1º ataque"), &usadas, &recursos.joias, fichas, (LINHAS, PROXIMOS)));

    // O jogo sorteia o sucesso: dá para dizer onde, mas não quanto gasta.
    let mut cabecas: Vec<_> = usadas.iter().filter(|peca| peca.encanto < peca.encanto_maximo && peca.encanto_ganho > 0).collect();
    cabecas.sort_by_key(|peca| std::cmp::Reverse(peca.encanto_ganho));
    if !cabecas.is_empty() {
        let quais = cabecas.iter().take(LINHAS).map(|peca| format!("{} do nível {} ao {}: +{}", do_ninja(peca.ninja, fichas), peca.encanto, peca.encanto + 1, peca.encanto_ganho));
        let quais = quais.collect::<Vec<_>>().join("; ");
        linhas.push(aviso("Encantamento da cabeça", format!("1º ataque de cada um: {quais}. Você tem {} Headband Charms; quantos gasta é sorteio.", tem(ENCANTO_DA_CABECA))));
    }

    let mut desde = 0;
    let mut refinou = false;
    for (id, nome, ate) in REFINO {
        let daqui = usadas.iter().filter(|peca| (desde..ate).contains(&peca.refino) && peca.refino < peca.refino_maximo).min_by_key(|peca| peca.refino);
        desde = ate;
        if let Some(peca) = daqui.filter(|_| tem(id) > 0) {
            refinou = true;
            let onde = format!("Do nível {} ao {}. Você tem {} {nome}; quantas gasta é sorteio. Não dá 1º ataque.", peca.refino, peca.refino + 1, tem(id));
            linhas.push(aviso(&format!("Refino: {}", onde_fica(peca, fichas)), onde));
        }
    }
    if !refinou {
        linhas.push(aviso("Refino", "Nenhuma runa de refino da bolsa serve nas peças do time. E ele não dá 1º ataque.".into()));
    }
    for qual in MAGATAMAS {
        linhas.extend(tabelas.das_joias(qual, &usadas, &recursos.joias, fichas, (2, 1)));
    }
    linhas
}

#[cfg(test)]
mod tests {
    use super::super::tests::{conta, fechar, linha};
    use super::*;

    fn tabelas() -> Tabelas {
        let mut joias = String::new();
        for (id, nivel, sobe, vale, valor) in [("44006101", "1", "5", "5", "20"), ("44006201", "2", "10", "10", "40"), ("44006301", "3", "20", "20", "55")] {
            joias += &linha(&[("id", id), ("quality", nivel), ("levelExp", sobe), ("matExp", vale), ("val6", valor)]);
        }
        for (id, nivel, valor) in [("40702101", "1", "10"), ("40702201", "2", "30")] {
            joias += &linha(&[("id", id), ("quality", nivel), ("levelExp", "10"), ("matExp", "5"), ("val2", valor)]);
        }
        let casa = |id: &str, item: &str, custo: &str, ganho: &str| linha(&[("id", id), ("costItem0", item), ("costItemNum0", custo), ("costItemNum1", "100"), ("speed", ganho)]);
        let casas = casa("1", "10840001", "3", "2") + &casa("2", "10840001", "1", "0") + &linha(&[("id", "3")]) + &casa("4", "10840001", "10", "9") + &casa("9", "10840014", "1", "5");
        let desenhos = linha(&[("id", "11"), ("grids", "1;2;3"), ("opened", "1")]) + &linha(&[("id", "12"), ("grids", "4"), ("specialGrid", "9"), ("opened", "1")]) + &linha(&[("id", "13"), ("grids", "4"), ("opened", "0")]);
        let arquivos = [
            joias,
            linha(&[("id", "20"), ("name", "Tonton")]),
            linha(&[("id", "20"), ("level0", "11"), ("level1", "12"), ("level2", "13")]),
            desenhos,
            casas,
            linha(&[("id", "1"), ("costNum", "2")]),
        ]
        .map(|texto| fechar(&texto));
        Tabelas::ler(std::array::from_fn(|i| &arquivos[i][..])).unwrap()
    }

    fn linhas_de(bolsa: &[(u32, u32)], recursos: Recursos) -> Vec<Vez> {
        montar(&tabelas(), &Fichas::default(), &conta(bolsa, recursos))
    }

    fn onde<'a>(linhas: &'a [Vez], quem: &str) -> &'a str {
        &linhas.iter().find(|linha| linha.quem == quem).unwrap_or_else(|| panic!("{quem}: {linhas:#?}")).onde
    }

    #[test]
    fn a_invocacao_gasta_nas_casas_que_ja_pode_abrir() {
        let recursos = Recursos { invocacoes: vec![Invocacao { id: 20, livro: 1, feitas: vec![3], prontas: vec![1, 2] }], ..Recursos::default() };
        let linhas = linhas_de(&[(DESBLOQUEIO, 5)], recursos.clone());
        assert_eq!(onde(&linhas, "1. Invocação: Tonton"), "Do livro 1 com 1 casas ao livro 1 com 2 casas: +2 de 1º ataque. Gasta 3 Unbound Runes e 100 moedas.");
        // Sobram duas: falta a casa 2, os contratos e o livro seguinte, sem a casa especial.
        assert_eq!(onde(&linhas, "Depois, Invocação: Tonton"), "Até o livro 2 completo: +9 de 1º ataque. Falta juntar 9 Unbound Runes, 2 Summon Contracts.");
        let linhas = linhas_de(&[(DESBLOQUEIO, 14), (CONTRATO, 2)], recursos);
        assert!(onde(&linhas, "1. Invocação: Tonton").starts_with("Do livro 1 com 1 casas ao livro 2 completo: +11 "), "{linhas:#?}");
    }

    #[test]
    fn as_runas_sobem_com_as_da_bolsa() {
        let peca = |joias| Peca { ninja: 10_000_201, lugar: 1, joias, ..Peca::default() };
        // Faltam 3 de exp para o nível 2, e mais 10 para o 3.
        let recursos = |bolsa| Recursos { pecas: vec![peca(vec![(44_006_101, 2)])], joias: bolsa, ..Recursos::default() };
        let linhas = linhas_de(&[], recursos(vec![(44_006_101, 0, 1), (44_007_101, 0, 50)]));
        assert_eq!(onde(&linhas, "1. Runa de Iniciativa: cabeça de seu personagem"), "Do nível 1 ao nível 2: +20 de 1º ataque. Gasta 3 de exp em Runa de Iniciativa da bolsa.");
        assert_eq!(onde(&linhas, "Depois, Runa de Iniciativa: cabeça de seu personagem"), "Até o nível 3: +15 de 1º ataque. Falta juntar 8 de exp em Runa de Iniciativa da bolsa.");
        // A da bolsa é mais forte: encaixar, não gastar.
        let linhas = linhas_de(&[], recursos(vec![(44_006_301, 0, 1)]));
        assert!(onde(&linhas, "Runa de Iniciativa: troque").contains("há nível 3"));
        assert!(linhas.iter().all(|linha| !linha.quem.starts_with("1. Runa")), "{linhas:#?}");
        // Sem nenhuma em uso.
        let vazia = Recursos { pecas: vec![peca(Vec::new())], joias: vec![(44_006_201, 0, 1)], ..Recursos::default() };
        assert!(onde(&linhas_de(&[], vazia), "Runa de Iniciativa").ends_with("Encaixe."));
    }

    #[test]
    fn encantamento_refino_e_magatama() {
        let mut dados = vec![vec![0.0]; DADOS_DA_PECA.len()];
        for (i, valor) in [41_001_001.0, 4.0, 13.0, 2.0, 30.0, 125.0, 10.0, 15.0].into_iter().enumerate() {
            dados[i] = vec![valor];
        }
        (dados[8], dados[9], dados[10], dados[11]) = (vec![40_702_101.0], vec![0.0], vec![], vec![]);
        let peca = Peca::do_jogo(10_000_201, &dados);
        assert_eq!((peca.lugar, peca.encanto_ganho, &peca.joias[..]), (1, 6, &[(40_702_101, 0)][..]));
        // Fora do time não conta.
        let outra = Peca { ninja: 55, refino: 0, refino_maximo: 13, ..peca.clone() };
        let recursos = Recursos { pecas: vec![outra, peca], joias: vec![(40_702_101, 0, 2)], ..Recursos::default() };
        let mut conta = conta(&[(12_300_008, 9), (12_300_009, 7), (ENCANTO_DA_CABECA, 3), (CHAVE_DA_CAVERNA, 12)], recursos);
        conta.formacao = vec![20];
        let linhas = montar(&tabelas(), &Fichas::default(), &conta);
        assert!(onde(&linhas, "Encantamento da cabeça").contains("seu personagem do nível 2 ao 3: +6. Você tem 3 "), "{linhas:#?}");
        assert!(onde(&linhas, "Refino: cabeça de seu personagem").starts_with("Do nível 4 ao 5. Você tem 7 Medium"), "{linhas:#?}");
        assert_eq!(linhas.iter().filter(|linha| linha.quem.starts_with("Refino")).count(), 1);
        assert_eq!(onde(&linhas, "1. Magatama de Ataque: cabeça de seu personagem"), "Do nível 1 ao nível 2: +20 de ataque. Gasta 10 de exp em Magatama de Ataque da bolsa.");
        assert!(onde(&linhas, "Caverna").starts_with("Você tem 12 Cave Keys: use."));
    }

    /// Com os arquivos de verdade, em `EN_TABELAS`, na ordem de `ARQUIVOS`.
    #[test]
    #[ignore]
    fn com_as_tabelas_do_jogo() {
        let pasta = std::path::PathBuf::from(std::env::var("EN_TABELAS").unwrap());
        let arquivos = ["joias", "invocacoes", "livros", "desenhos", "casas", "avancos"].map(|nome| std::fs::read(pasta.join(nome)).unwrap());
        let tabelas = Tabelas::ler(std::array::from_fn(|i| &arquivos[i][..])).unwrap();
        assert_eq!((tabelas.joias.len(), tabelas.joias[&INICIATIVA].len(), tabelas.invocacoes.len()), (11, 15, 53));
        for (id, nivel) in [(44_006_501, 5), (44_006_901, 9), (44_006_911, 10), (44_006_961, 15), (40_702_901, 9), (40_706_901, 9)] {
            assert_eq!(tabelas.joia(id).map(|joia| joia.nivel), Some(nivel), "{id}");
        }
        // Nenhuma casa comum pede um item fora da conta.
        let invocacoes: Vec<_> = tabelas.invocacoes.keys().map(|id| Invocacao { id: *id, livro: 1, feitas: Vec::new(), prontas: Vec::new() }).collect();
        assert!(invocacoes.iter().all(|dela| tabelas.da_invocacao(dela).is_some()));
        let pecas = (0..25).map(|i| Peca { ninja: 10_000_201, lugar: i % 5 + 1, joias: vec![(44_006_301, 0), (40_702_501, 0), (40_706_301, 0)], ..Peca::default() }).collect();
        let joias = vec![(44_006_101, 0, 200), (44_006_201, 0, 90), (40_702_301, 10, 60), (40_706_101, 0, 99)];
        let inicio = std::time::Instant::now();
        let linhas = montar(&tabelas, &Fichas::default(), &conta(&[(DESBLOQUEIO, 3000), (CONTRATO, 40)], Recursos { invocacoes, pecas, joias, ..Recursos::default() }));
        println!("{:?} {linhas:#?}", inicio.elapsed());
    }
}
