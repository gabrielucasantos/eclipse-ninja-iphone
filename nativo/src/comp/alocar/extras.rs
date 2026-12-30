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
const DA_INVOCACAO: [(u32, &str); 2] = [(DESBLOQUEIO, "Unbound Runes"), (CONTRATO, "Summon Contracts")];
const CHAVE_DA_CAVERNA: u32 = 10_800_057;
/// O encantamento da cabeça; os das outras peças não dão 1º ataque.
pub(super) const ENCANTO_DA_CABECA: u32 = 10_800_066;
/// A runa de cada faixa de refino, e até que nível da peça ela serve.
pub(super) const REFINO: [(u32, &str, u32); 4] = [
    (12_300_008, "Basic Refine Rune", 4),
    (12_300_009, "Medium Refine Rune", 7),
    (12_300_010, "Advanced Refine Rune", 10),
    (12_300_011, "Epic Refine Rune", u32::MAX),
];
pub(super) const LUGARES: [&str; 5] = ["cabeça", "arma", "armadura", "pergaminho", "acessório"];
/// O tipo é o número do item sem os três últimos algarismos.
pub(super) const INICIATIVA: u32 = 44_006;
/// O tipo e o que ele dá.
pub(super) const MAGATAMAS: [(u32, &str); 6] =
    [(40_702, " ataque"), (40_704, " ninjutsu"), (40_701, " vida"), (40_703, " defesa"), (40_705, " resistência"), (40_706, " somados")];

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
        Some(Caminho { imagem: desenho(dela.id), nome: nome.clone(), de: format!("livro {} com {feitas} casas", dela.livro), passos })
    }

    fn joia(&self, id: u32) -> Option<&Joia> {
        // 44 006 05 01, e do 9 em diante 44 006 9 1 1: o nível só vem certo da tabela.
        let nivel = id / 100 % 10;
        let nivel = if nivel == 9 { 9 + id / 10 % 10 } else { nivel };
        self.joias.get(&tipo(id))?.get(&nivel)
    }

    /// O nível de uma joia, se é de um dos tipos.
    pub(super) fn nivel(&self, id: u32, tipos: &[u32]) -> Option<u32> {
        self.joia(id).filter(|_| tipos.contains(&tipo(id))).map(|joia| joia.nivel)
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
        Some(Caminho { imagem: desenho(id), nome: onde_fica(peca, fichas), de: format!("nível {}", joia.nivel), passos: passos.collect() })
    }

    /// O que fazer com as joias deste tipo que estão na bolsa. As mais fortes que a mais fraca em uso não se gastam: se
    /// encaixam no lugar dela.
    fn das_joias(&self, deste: u32, usadas: &[&Peca], bolsa: &[(u32, u32, u32)], fichas: &Fichas) -> DasJoias {
        let em_uso = || usadas.iter().flat_map(|peca| peca.joias.iter().map(move |joia| (*peca, *joia))).filter(|(_, (id, _))| tipo(*id) == deste);
        let fraca = em_uso().filter_map(|(peca, (id, _))| Some((self.joia(id)?, peca))).min_by_key(|(joia, _)| joia.nivel);
        let mut exp = 0;
        let mut forte: Option<(u32, &Joia)> = None;
        for (id, tem, quantas) in bolsa.iter().filter(|(id, ..)| tipo(*id) == deste) {
            let Some(joia) = self.joia(*id) else { continue };
            if forte.is_none_or(|(_, forte)| joia.nivel > forte.nivel) {
                forte = Some((*id, joia));
            }
            if fraca.is_some_and(|(fraca, _)| joia.nivel <= fraca.nivel) {
                exp += (joia.vale + tem) * quantas;
            }
        }
        let caminhos: Vec<_> = em_uso().filter_map(|(peca, joia)| self.da_joia(peca, joia, fichas)).collect();
        let trocar = forte.filter(|(_, forte)| fraca.is_none_or(|(fraca, _)| forte.nivel > fraca.nivel)).map(|(id, forte)| match fraca {
            Some((fraca, peca)) => (id, format!("Troque: {}", onde_fica(peca, fichas)), format!("nível {} → a de nível {} da bolsa", fraca.nivel, forte.nivel), forte.valor - fraca.valor),
            None => (id, "Encaixe: ninguém do time usa".into(), format!("a de nível {} da bolsa", forte.nivel), forte.valor),
        });
        let (agora, depois, sobra) = alocar(&caminhos, [exp, 0, 0]);
        // Em runas do nível 1, que é mais fácil de entender que a exp.
        let falta = depois.first().map(|(_, passo)| {
            let vale = self.joias.get(&deste).and_then(|niveis| niveis.values().next()).map_or(1, |joia| joia.vale.max(1));
            (passo.falta(sobra)[0].div_ceil(vale), quanto_falta(passo.custo, passo.falta(sobra)))
        });
        DasJoias { trocar, caminhos, agora, depois, falta }
    }
}

struct DasJoias {
    /// O item, o que fazer, os níveis e o ganho.
    trocar: Option<(u32, String, String, u32)>,
    caminhos: Vec<Caminho>,
    agora: Vec<Trecho>,
    depois: Vec<Trecho>,
    /// Quantas do nível 1 faltam para o primeiro de `depois`, e a parte que isso é do custo.
    falta: Option<(u32, f64)>,
}

impl DasJoias {
    fn etapas(&self, atributo: &str, quantos: usize) -> Vec<Etapa> {
        let trocar = self.trocar.iter().map(|(id, nome, texto, ganho)| Etapa { imagem: desenho(*id), nome: nome.clone(), texto: texto.clone(), ganho: format!("+{ganho}{atributo}") });
        trocar.chain(etapas(&self.caminhos, &self.agora, atributo, quantos)).take(quantos).collect()
    }

    fn ganho(&self) -> u32 {
        self.trocar.iter().map(|(.., ganho)| ganho).chain(self.agora.iter().map(|(_, passo)| &passo.ganho)).sum()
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

pub(super) fn montar(tabelas: &Tabelas, fichas: &Fichas, conta: &Conta, plano: &mut Plano) {
    let recursos = &conta.recursos;
    let tem = |id: u32| na_bolsa(conta, id);

    if recursos.invocacoes.is_empty() {
        plano.avisos.push("O jogo não mostrou suas invocações agora. Monte de novo.".into());
    } else {
        let caminhos: Vec<_> = recursos.invocacoes.iter().filter_map(|dela| tabelas.da_invocacao(dela)).collect();
        focos(plano, "Treine a Invocação", &caminhos, [tem(DESBLOQUEIO), tem(CONTRATO), 0], &DA_INVOCACAO);
    }

    let chaves = tem(CHAVE_DA_CAVERNA);
    let (quando, sobre) = if chaves > 0 { (Quando::Agora, format!("Você tem {chaves} Cave Keys.")) } else { (Quando::Juntar, "Você está sem Cave Keys.".into()) };
    plano.focos.push(Foco {
        quando,
        titulo: "Explore a Caverna".into(),
        imagem: desenho(CHAVE_DA_CAVERNA),
        ganho: "Sorteio".into(),
        sobre: format!("{sobre} Ela sorteia runas do nível 2 ao 5; só a de Iniciativa dá 1º ataque."),
        passos: Vec::new(),
        peso: -1.0,
    });

    let do_time = |peca: &&Peca| conta.formacao.is_empty() || principal(peca.ninja).is_some() || conta.formacao.contains(&peca.ninja);
    let usadas: Vec<&Peca> = recursos.pecas.iter().filter(do_time).collect();
    if usadas.is_empty() {
        plano.avisos.push("O jogo não mostrou seus equipamentos agora: runas, encantamento, refino e magatamas ficaram de fora. Monte de novo.".into());
        return;
    }
    let runas = tabelas.das_joias(INICIATIVA, &usadas, &recursos.joias, fichas);
    let titulo = "Suba as Runas de Iniciativa";
    let imagem = desenho(INICIATIVA * 1000 + 101);
    if runas.ganho() > 0 {
        let sobre = "Use as runas de Iniciativa que estão na bolsa.".into();
        plano.focos.push(Foco { quando: Quando::Agora, titulo: titulo.into(), imagem: imagem.clone(), ganho: format!("+{}", runas.ganho()), sobre, passos: runas.etapas("", PASSOS), peso: f64::from(runas.ganho()) });
    }
    if let (Some((_, passo)), Some((faltam, parte))) = (runas.depois.first(), runas.falta) {
        let sobre = format!("Falta juntar o equivalente a {faltam} runas de Iniciativa nível 1. A Caverna dá.");
        plano.focos.push(Foco { quando: Quando::Juntar, titulo: titulo.into(), imagem, ganho: format!("+{}", passo.ganho), sobre, passos: etapas(&runas.caminhos, &runas.depois[..1], "", 1), peso: -parte });
    }

    // O jogo sorteia o sucesso: dá para dizer onde, mas não quanto gasta.
    let mut cabecas: Vec<_> = usadas.iter().filter(|peca| peca.encanto < peca.encanto_maximo && peca.encanto_ganho > 0).collect();
    cabecas.sort_by_key(|peca| std::cmp::Reverse(peca.encanto_ganho));
    if let Some(melhor) = cabecas.first() {
        let encantos = tem(ENCANTO_DA_CABECA);
        let quando = if encantos > 0 { Quando::Agora } else { Quando::Juntar };
        let etapa = |peca: &&&Peca| Etapa {
            imagem: retrato(peca.ninja),
            nome: do_ninja(peca.ninja, fichas).to_owned(),
            texto: format!("nível {} → nível {}", peca.encanto, peca.encanto + 1),
            ganho: format!("+{}", peca.encanto_ganho),
        };
        plano.focos.push(Foco {
            quando,
            titulo: "Encante a peça da cabeça".into(),
            imagem: desenho(ENCANTO_DA_CABECA),
            ganho: format!("+{}", melhor.encanto_ganho),
            sobre: format!("Você tem {encantos} Headband Charms. Quantos gasta por nível é sorteio."),
            passos: cabecas.iter().take(PASSOS).map(etapa).collect(),
            peso: if encantos > 0 { f64::from(melhor.encanto_ganho) } else { -1.0 },
        });
    }

    let mut desde = 0;
    let mut refinos = Vec::new();
    for (id, nome, ate) in REFINO {
        let daqui = usadas.iter().filter(|peca| (desde..ate).contains(&peca.refino) && peca.refino < peca.refino_maximo).min_by_key(|peca| peca.refino);
        desde = ate;
        if let Some(peca) = daqui.filter(|_| tem(id) > 0) {
            let texto = format!("nível {} → nível {}. Você tem {} {nome}", peca.refino, peca.refino + 1, tem(id));
            refinos.push(Etapa { imagem: desenho(id), nome: onde_fica(peca, fichas), texto, ganho: String::new() });
        }
    }
    let mut outros = |titulo: &str, sobre: &str, passos: Vec<Etapa>, peso: f64| {
        if let Some(primeira) = passos.first() {
            plano.focos.push(Foco { quando: Quando::Outros, titulo: titulo.into(), imagem: primeira.imagem.clone(), ganho: String::new(), sobre: sobre.into(), passos, peso });
        }
    };
    outros("Refine os equipamentos", "A peça mais fraca que cada runa sua refina. Quantas gasta é sorteio.", refinos, 1.0);
    let magatamas = MAGATAMAS.iter().flat_map(|(deste, atributo)| tabelas.das_joias(*deste, &usadas, &recursos.joias, fichas).etapas(atributo, 1));
    outros("Suba as magatamas", "O melhor uso das que estão na bolsa, uma de cada tipo.", magatamas.collect(), 0.0);
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tests::{conta, fechar, foco, linha, passos};
    use super::*;

    pub fn tabelas() -> Tabelas {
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

    fn plano_de(conta: &Conta) -> Plano {
        let mut plano = Plano::default();
        montar(&tabelas(), &Fichas::default(), conta, &mut plano);
        plano
    }

    const INVOCACAO: &str = "Treine a Invocação";
    const RUNAS: &str = "Suba as Runas de Iniciativa";

    #[test]
    fn a_invocacao_gasta_nas_casas_que_ja_pode_abrir() {
        let recursos = Recursos { invocacoes: vec![Invocacao { id: 20, livro: 1, feitas: vec![3], prontas: vec![1, 2] }], ..Recursos::default() };
        let plano = plano_de(&conta(&[(DESBLOQUEIO, 5)], recursos.clone()));
        let agora = foco(&plano, Quando::Agora, INVOCACAO);
        assert_eq!(passos(agora), ["Tonton: livro 1 com 1 casas → livro 1 com 2 casas +2"]);
        assert_eq!(agora.sobre, "Gasta 3 de 5 Unbound Runes e 100 moedas.");
        // Sobram duas: falta a casa 2, os contratos e o livro seguinte, sem a casa especial.
        let depois = foco(&plano, Quando::Juntar, INVOCACAO);
        assert_eq!((&*depois.ganho, &*depois.sobre), ("+9", "Falta juntar 9 Unbound Runes, 2 Summon Contracts."));
        let plano = plano_de(&conta(&[(DESBLOQUEIO, 14), (CONTRATO, 2)], recursos));
        assert_eq!(passos(foco(&plano, Quando::Agora, INVOCACAO)), ["Tonton: livro 1 com 1 casas → livro 2 completo +11"]);
    }

    #[test]
    fn as_runas_sobem_com_as_da_bolsa() {
        let peca = |joias| Peca { ninja: 10_000_201, lugar: 1, joias, ..Peca::default() };
        // Faltam 3 de exp para o nível 2, e mais 10 para o 3.
        let com = |bolsa| plano_de(&conta(&[], Recursos { pecas: vec![peca(vec![(44_006_101, 2)])], joias: bolsa, ..Recursos::default() }));
        let plano = com(vec![(44_006_101, 0, 1), (44_007_101, 0, 50)]);
        assert_eq!(passos(foco(&plano, Quando::Agora, RUNAS)), ["cabeça de seu personagem: nível 1 → nível 2 +20"]);
        // Sobram 2 de exp: faltam 8, que são duas runas do nível 1.
        let depois = foco(&plano, Quando::Juntar, RUNAS);
        assert!(depois.ganho == "+15" && depois.sobre.contains("equivalente a 2 runas"), "{depois:#?}");
        // A da bolsa é mais forte: encaixar, não gastar.
        let plano = com(vec![(44_006_301, 0, 1)]);
        assert_eq!(passos(foco(&plano, Quando::Agora, RUNAS)), ["Troque: cabeça de seu personagem: nível 1 → a de nível 3 da bolsa +35"]);
        // Sem nenhuma em uso.
        let plano = plano_de(&conta(&[], Recursos { pecas: vec![peca(Vec::new())], joias: vec![(44_006_201, 0, 1)], ..Recursos::default() }));
        assert_eq!(passos(foco(&plano, Quando::Agora, RUNAS)), ["Encaixe: ninguém do time usa: a de nível 2 da bolsa +40"]);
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
        let plano = plano_de(&conta);
        assert_eq!(passos(foco(&plano, Quando::Agora, "Encante a peça da cabeça")), ["seu personagem: nível 2 → nível 3 +6"]);
        assert_eq!(passos(foco(&plano, Quando::Outros, "Refine os equipamentos")), ["cabeça de seu personagem: nível 4 → nível 5. Você tem 7 Medium Refine Rune "]);
        assert_eq!(passos(foco(&plano, Quando::Outros, "Suba as magatamas")), ["cabeça de seu personagem: nível 1 → nível 2 +20 ataque"]);
        assert!(foco(&plano, Quando::Agora, "Explore a Caverna").sobre.starts_with("Você tem 12 Cave Keys."));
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
        let mut plano = Plano::default();
        montar(&tabelas, &Fichas::default(), &conta(&[(DESBLOQUEIO, 3000), (CONTRATO, 40)], Recursos { invocacoes, pecas, joias, ..Recursos::default() }), &mut plano);
        println!("{:?} {plano:#?}", inicio.elapsed());
    }
}
