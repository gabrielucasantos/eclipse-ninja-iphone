//! Onde gastar os materiais para ganhar 1º ataque: a Ajuda Ninja, o Pergaminho Secreto e os `extras`. Os custos e os ganhos vêm das
//! tabelas do jogo; o que o jogador já tem, do que o jogo mostrou. Só aconselha: não gasta nada.

use super::*;

pub mod extras;
pub mod myoboku;
mod objetivo;

/// Os nós da Ajuda Ninja, os pergaminhos e as folhas deles, na ordem que `Tabelas::ler` espera.
pub const ARQUIVOS: [&str; 3] =
    ["config/ninjaaid/ninjaaidcfg.xml", "config/secretroll/secretrollitemcfg.xml", "config/secretroll/secretcanjuanitemcfg.xml"];

/// O número na bolsa e o nome de cada material, na ordem de `Passo::custo`.
const MATERIAIS: [(u32, &str); 3] =
    [(10_190_675, "Poções de Treino"), (10_190_903, "Páginas do Pergaminho"), (10_190_904, "Elixires de Mantra")];
/// Quantos passos mostrar em cada cartão.
const PASSOS: usize = 3;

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

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Quando {
    Agora,
    Juntar,
    /// Não dá 1º ataque.
    Outros,
}

/// Um cartão da tela: o que fazer com um sistema.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Foco {
    pub quando: Quando,
    pub titulo: String,
    pub imagem: String,
    pub ganho: String,
    pub sobre: String,
    pub passos: Vec<Etapa>,
    /// O maior vem primeiro.
    #[serde(skip)]
    peso: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Etapa {
    pub imagem: String,
    pub nome: String,
    pub texto: String,
    pub ganho: String,
}

/// O que focar, do mais importante ao menos, e o que o app não conseguiu ver.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Plano {
    pub resumo: String,
    /// Nada se o ranking ou o time do jogador não vieram com as peças.
    pub objetivo: Option<objetivo::Objetivo>,
    pub focos: Vec<Foco>,
    pub avisos: Vec<String>,
}

impl Plano {
    pub fn imagens(&self) -> impl Iterator<Item = &str> {
        let dos_focos = self.focos.iter().flat_map(|foco| std::iter::once(&*foco.imagem).chain(foco.passos.iter().map(|passo| &*passo.imagem)));
        self.objetivo.iter().flat_map(objetivo::Objetivo::imagens).chain(dos_focos)
    }
}

/// O desenho de um item da bolsa. A poção usa o de outro número.
fn desenho(item: u32) -> String {
    format!("assets/bag/item/{}.png", if item == 10_190_675 { 10_840_089 } else { item })
}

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
    /// Quem está na formação normal e em que casa.
    pub casas: Vec<(u32, usize)>,
    /// A página de cada treino do Monte Myoboku que já abriu.
    pub myoboku: Vec<myoboku::Treino>,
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
    /// O nome no arquivo, o desenho, que não segue o número dele, e os níveis: páginas e elixires.
    pergaminhos: HashMap<u32, (String, u32, BTreeMap<u32, Nivel>)>,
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
            let nome = || (um(linha, "itemName").replace('\u{a0}', " "), numero(linha, "icon"), BTreeMap::new());
            novas.pergaminhos.entry(numero(linha, "itemId")).or_insert_with(nome).2.insert(numero(linha, "lvl"), nivel(linha));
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
        Some(Caminho { imagem: retrato(*ninja), nome: nome.to_owned(), de: format!("nível {} nó {}", dele.nivel, dele.abertos), passos: passos.collect() })
    }

    /// Para o pergaminho subir, todas as folhas dele precisam estar no nível seguinte.
    fn do_pergaminho(&self, dele: &Pergaminho) -> Option<Caminho> {
        let (nome, icone, niveis) = self.pergaminhos.get(&dele.id)?;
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
        Some(Caminho { imagem: format!("assets/secretroll/{icone}.png"), nome: nome.to_owned(), de: format!("nível {}", dele.nivel), passos })
    }

    /// Os pergaminhos do jogador, na ordem do estudo.
    fn dos_pergaminhos(&self, recursos: &Recursos) -> Vec<Caminho> {
        let prioridade = |dele: &&Pergaminho| {
            let nome = self.pergaminhos.get(&dele.id).map_or("", |(nome, ..)| nome);
            ESTUDO.iter().position(|(ingles, _)| *ingles == nome).unwrap_or(ESTUDO.len())
        };
        let mut pergaminhos: Vec<_> = recursos.pergaminhos.iter().collect();
        pergaminhos.sort_by_key(prioridade);
        pergaminhos.into_iter().filter_map(|dele| self.do_pergaminho(dele)).collect()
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
    imagem: String,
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

/// Os `quantos` passos que mais rendem.
fn etapas(caminhos: &[Caminho], trechos: &[Trecho], atributo: &str, quantos: usize) -> Vec<Etapa> {
    let etapa = |(qual, passo): &Trecho| {
        let caminho = &caminhos[*qual];
        Etapa { imagem: caminho.imagem.clone(), nome: caminho.nome.clone(), texto: format!("{} → {}", caminho.de, passo.ate), ganho: format!("+{}{atributo}", passo.ganho) }
    };
    let mut trechos: Vec<_> = trechos.iter().collect();
    trechos.sort_by_key(|(_, passo)| std::cmp::Reverse(passo.ganho));
    trechos.into_iter().take(quantos).map(etapa).collect()
}

/// Os cartões de um sistema: o que já dá para fazer e o próximo a juntar. Cada um gasta materiais só dele.
fn focos(plano: &mut Plano, titulo: &str, caminhos: &[Caminho], tem: [u32; 3], materiais: &[(u32, &str)]) {
    let (agora, depois, sobra) = alocar(caminhos, tem);
    let nomes = |valores: [u32; 3], texto: &dyn Fn(usize, u32, &str) -> String| {
        let partes = materiais.iter().zip(valores).enumerate().filter(|(_, (_, valor))| *valor > 0);
        partes.map(|(i, ((_, nome), valor))| texto(i, valor, nome)).collect::<Vec<_>>().join(", ")
    };
    // O desenho é o do material que mais pesa.
    let imagem = |valores: [u32; 3]| desenho((0..materiais.len()).max_by_key(|i| (valores[*i], std::cmp::Reverse(*i))).map_or(0, |i| materiais[i].0));
    if !agora.is_empty() {
        let mut total = Passo::default();
        agora.iter().for_each(|(_, passo)| total.somar(passo));
        let moedas = if total.moedas > 0 { format!(" e {} moedas", total.moedas) } else { String::new() };
        let mais = if agora.len() > PASSOS { format!(" Aqui estão os {PASSOS} melhores de {}; faça e monte de novo.", agora.len()) } else { String::new() };
        plano.focos.push(Foco {
            quando: Quando::Agora,
            titulo: titulo.into(),
            imagem: imagem(total.custo),
            ganho: format!("+{}", total.ganho),
            sobre: format!("Gasta {}{moedas}.{mais}", nomes(total.custo, &|i, gasta, nome| format!("{gasta} de {} {nome}", tem[i]))),
            passos: etapas(caminhos, &agora, "", PASSOS),
            peso: f64::from(total.ganho),
        });
    }
    if let Some((_, passo)) = depois.first() {
        let falta = passo.falta(sobra);
        plano.focos.push(Foco {
            quando: Quando::Juntar,
            titulo: titulo.into(),
            imagem: imagem(falta),
            ganho: format!("+{}", passo.ganho),
            sobre: format!("Falta juntar {}.", nomes(falta, &|_, falta, nome| format!("{falta} {nome}"))),
            passos: etapas(caminhos, &depois[..1], "", 1),
            peso: -quanto_falta(passo.custo, falta),
        });
    }
}

/// De 0, já tem tudo, a 1, não tem nada: o que está mais perto de completar vem primeiro.
fn quanto_falta(custo: [u32; 3], falta: [u32; 3]) -> f64 {
    (0..3).map(|i| f64::from(falta[i]) / f64::from(custo[i].max(1))).fold(0.0, f64::max)
}

fn na_bolsa(conta: &Conta, id: u32) -> u32 {
    let itens = conta.bolsa.iter().flat_map(|bolsa| &bolsa.itens);
    itens.filter(|(item, ..)| *item == id).map(|(_, quantos, _)| quantos).sum()
}

/// O que focar na aba Stack.
pub(super) fn montar(fichas: &Fichas, conta: &Conta) -> Plano {
    let mut plano = Plano::default();
    let Some(tabelas) = &fichas.custos else {
        plano.resumo = "O jogo não entregou os custos agora. Tente de novo mais tarde.".into();
        return plano;
    };
    if conta.bolsa.is_none() {
        plano.avisos.push("Sua bolsa não veio: a conta é como se ela estivesse vazia. Abra a bolsa no jogo e monte de novo.".into());
    }
    let recursos = &conta.recursos;
    let [pocoes, paginas, elixires] = MATERIAIS.map(|(id, _)| na_bolsa(conta, id));
    let da_ajuda: Vec<_> = recursos.ajuda.iter().filter_map(|dele| tabelas.da_ajuda(dele, fichas)).collect();
    focos(&mut plano, "Evolua a Ajuda Ninja", &da_ajuda, [pocoes, 0, 0], &MATERIAIS[..1]);
    focos(&mut plano, "Suba os Pergaminhos Secretos", &tabelas.dos_pergaminhos(recursos), [0, paginas, elixires], &MATERIAIS);
    let fora = recursos.ajuda.iter().filter(|dele| dele.custo > 0 && tabelas.da_ajuda(dele, fichas).is_none()).count();
    if recursos.ajuda.is_empty() {
        plano.avisos.push("Não deu para ler sua Ajuda Ninja. Abra a tela dela no jogo e monte de novo.".into());
    } else if fora > 0 {
        plano.avisos.push(format!("Ajuda Ninja: {fora} ninjas ficaram de fora, porque o custo que o jogo cobra não bate com a tabela."));
    }
    if recursos.pergaminhos.is_empty() {
        plano.avisos.push("Abra a tela do Pergaminho Secreto no jogo e monte de novo: o app só vê seus níveis por ela.".into());
    }
    myoboku::montar(fichas.pacotes.as_ref(), conta, &mut plano);
    match &tabelas.extras {
        Some(extras) => {
            extras::montar(extras, fichas, conta, &mut plano);
            match objetivo::montar(extras, fichas, conta) {
                Ok(objetivo) => plano.objetivo = Some(objetivo),
                Err(aviso) => plano.avisos.push(aviso),
            }
        }
        None => plano.avisos.push("O jogo não entregou as tabelas de invocação, runas e magatamas agora. Tente de novo mais tarde.".into()),
    }
    plano.focos.sort_by(|a, b| (a.quando as u8).cmp(&(b.quando as u8)).then(b.peso.total_cmp(&a.peso)));
    plano.resumo = match plano.focos.first() {
        Some(foco) if foco.quando == Quando::Agora => format!("Comece pelo 1: é o que mais dá 1º ataque ({}) com o que já está na sua bolsa.", foco.ganho),
        Some(foco) if foco.quando == Quando::Juntar => "Nada que dê 1º ataque cabe na sua bolsa hoje. Junte o primeiro da lista: é o que está mais perto.".into(),
        _ => "Nada para gastar em 1º ataque agora.".into(),
    };
    plano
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
        for (id, nome, icone) in [("1000001", "Shadow Barrage", "1000001"), ("1000002", "Arcane\u{a0}Mastery", "1000003")] {
            pergaminhos += &linha(&[("itemId", id), ("itemName", nome), ("icon", icone), ("lvl", "1"), ("attrValue6", "0")]);
            pergaminhos += &linha(&[("itemId", id), ("itemName", nome), ("icon", icone), ("lvl", "2"), ("needCosts", "2"), ("needCosts", "4"), ("attrValue6", "18")]);
        }
        let folhas = linha(&[("itemId", "7"), ("lvl", "1")]) + &linha(&[("itemId", "7"), ("lvl", "2"), ("needCosts", "2"), ("needCosts", "50000")]);
        Tabelas::ler([&fechar(&ajuda), &fechar(&pergaminhos), &fechar(&folhas)]).unwrap()
    }

    fn assistente(numero: u32, nivel: u32, abertos: u32, custo: u32) -> Assistente {
        Assistente { numero, nivel, abertos, custo }
    }

    pub fn conta(bolsa: &[(u32, u32)], recursos: Recursos) -> Conta {
        let itens = bolsa.iter().map(|(id, quantos)| (*id, *quantos, String::new())).collect();
        Conta { bolsa: Some(pacotes::Bolsa { itens, ..Default::default() }), recursos, ..Conta::default() }
    }

    pub fn foco<'a>(plano: &'a Plano, quando: Quando, titulo: &str) -> &'a Foco {
        plano.focos.iter().find(|foco| foco.quando == quando && foco.titulo == titulo).unwrap_or_else(|| panic!("{titulo}: {plano:#?}"))
    }

    /// O nome, o caminho e o ganho de cada passo.
    pub fn passos(foco: &Foco) -> Vec<String> {
        foco.passos.iter().map(|passo| format!("{}: {} {}", passo.nome, passo.texto, passo.ganho)).collect()
    }

    const AJUDA: &str = "Evolua a Ajuda Ninja";
    const PERGAMINHOS: &str = "Suba os Pergaminhos Secretos";

    #[test]
    fn gasta_primeiro_onde_rende_mais() {
        let fichas = Fichas { custos: Some(tabelas()), ..Fichas::default() };
        // O 1 está no fim do nível 1; o 2, no começo dele, onde cada poção rende mais.
        let recursos = Recursos { ajuda: vec![assistente(1, 2, 0, 8), assistente(2, 1, 0, 3)], ..Recursos::default() };
        let plano = montar(&fichas, &conta(&[(10_190_675, 7)], recursos.clone()));
        let agora = foco(&plano, Quando::Agora, AJUDA);
        assert_eq!((&*agora.ganho, &*agora.sobre), ("+22", "Gasta 6 de 7 Poções de Treino."));
        assert_eq!(passos(agora), ["Ninja sem nome: nível 1 nó 0 → nível 1 nó 2 +22"]);
        assert_eq!((&*agora.imagem, &*agora.passos[0].imagem), ("assets/bag/item/10840089.png", &*retrato(30)));
        assert!(plano.imagens().any(|imagem| imagem == retrato(30)));
        assert!(plano.resumo.starts_with("Comece pelo 1") && plano.resumo.contains("(+22)"), "{}", plano.resumo);
        // Sobra uma poção: para os 50 do nível 2 faltam 15.
        let depois = foco(&plano, Quando::Juntar, AJUDA);
        assert_eq!((&*depois.ganho, &*depois.sobre), ("+50", "Falta juntar 15 Poções de Treino."));
        // As pilhas da bolsa somam, e com 38 dá para tudo.
        let plano = montar(&fichas, &conta(&[(10_190_675, 30), (10_190_675, 8)], recursos));
        assert_eq!(foco(&plano, Quando::Agora, AJUDA).ganho, "+122");
        assert!(plano.focos.iter().all(|foco| foco.quando == Quando::Agora), "{plano:#?}");
    }

    #[test]
    fn o_que_da_mais_vem_primeiro() {
        let fichas = Fichas { custos: Some(tabelas()), ..Fichas::default() };
        let recursos = Recursos { ajuda: vec![assistente(2, 1, 0, 3)], pergaminhos: vec![Pergaminho { id: 1_000_001, nivel: 1, folhas: vec![(7, 2)] }], ..Recursos::default() };
        let titulos = |bolsa: &[(u32, u32)]| -> Vec<(Quando, String)> { montar(&fichas, &conta(bolsa, recursos.clone())).focos.into_iter().map(|foco| (foco.quando, foco.titulo)).collect() };
        let bolsa = [(10_190_675, 6), (10_190_903, 9), (10_190_904, 9)];
        assert_eq!(titulos(&bolsa), [(Quando::Agora, AJUDA.into()), (Quando::Agora, PERGAMINHOS.into()), (Quando::Juntar, AJUDA.into())]);
        // Sem nada pronto, primeiro o que está mais perto: ao pergaminho falta um de quatro elixires.
        assert_eq!(titulos(&[(10_190_675, 1), (10_190_903, 9), (10_190_904, 3)]), [(Quando::Juntar, PERGAMINHOS.into()), (Quando::Juntar, AJUDA.into())]);
    }

    #[test]
    fn o_estudo_desempata_os_pergaminhos() {
        let fichas = Fichas { custos: Some(tabelas()), ..Fichas::default() };
        let pergaminho = |id: u32, folha: u32| Pergaminho { id, nivel: 1, folhas: vec![(7, folha)] };
        let de = |lista| conta(&[(10_190_903, 4), (10_190_904, 4)], Recursos { pergaminhos: lista, ..Recursos::default() });
        let plano = montar(&fichas, &de(vec![pergaminho(1_000_001, 1), pergaminho(1_000_002, 1)]));
        let agora = foco(&plano, Quando::Agora, PERGAMINHOS);
        assert_eq!(passos(agora), ["Arcane Mastery: nível 1 → nível 2 +18"]);
        assert_eq!(agora.sobre, "Gasta 4 de 4 Páginas do Pergaminho, 4 de 4 Elixires de Mantra e 50000 moedas.");
        assert_eq!(agora.passos[0].imagem, "assets/secretroll/1000003.png");
        assert_eq!(foco(&plano, Quando::Juntar, PERGAMINHOS).passos[0].nome, "Golpes Consecutivos");
        // O que já tem a folha pronta custa menos e passa na frente.
        let plano = montar(&fichas, &de(vec![pergaminho(1_000_001, 2), pergaminho(1_000_002, 1)]));
        assert_eq!(foco(&plano, Quando::Agora, PERGAMINHOS).passos[0].nome, "Golpes Consecutivos");
    }

    #[test]
    fn nao_inventa_quando_o_custo_nao_bate() {
        let fichas = Fichas { custos: Some(tabelas()), ..Fichas::default() };
        let recursos = Recursos { ajuda: vec![assistente(1, 1, 0, 99), assistente(2, 2, 2, 0)], ..Recursos::default() };
        let plano = montar(&fichas, &conta(&[(10_190_675, 100)], recursos));
        assert!(plano.focos.is_empty() && plano.resumo.starts_with("Nada"), "{plano:#?}");
        assert!(plano.avisos.iter().any(|aviso| aviso.contains("1 ninjas ficaram de fora")), "{plano:#?}");
        assert!(plano.avisos.iter().any(|aviso| aviso.contains("Pergaminho Secreto")));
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
        assert!(tabelas.pergaminhos.values().all(|(nome, ..)| ESTUDO.iter().any(|(ingles, _)| ingles == nome)));
        let ajuda = (1..=54).map(|numero| assistente(numero, 1, 0, 3)).collect();
        let pergaminhos = tabelas.pergaminhos.keys().map(|id| Pergaminho { id: *id, nivel: 1, folhas: vec![(1_000_001, 1), (1_000_002, 1)] }).collect();
        let fichas = Fichas { custos: Some(tabelas), ..Fichas::default() };
        let inicio = std::time::Instant::now();
        let plano = montar(&fichas, &conta(&[(10_190_675, 60_000), (10_190_903, 9_000), (10_190_904, 5_000)], Recursos { ajuda, pergaminhos, ..Recursos::default() }));
        println!("{:?} {plano:#?}", inicio.elapsed());
    }
}
