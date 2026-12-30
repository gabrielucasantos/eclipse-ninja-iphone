//! Os pacotes de escolha da bolsa: de qual pegar qual ninja ou invocação, somando os fragmentos que o jogador já tem.

use super::*;

/// As cartas e fragmentos, os itens comuns, o tipo de cada prêmio, o que vem em cada um e as invocações. Os prêmios também estão
/// em `rewardtransfercfg.xml`, mas lá faltam os dos pacotes mais novos.
pub const ARQUIVOS: [&str; 5] = [
    "config/bag/conf/carditemcfg.xml",
    "config/bag/conf/commonitemcfg.xml",
    "config/reward/rewardconfig.xml",
    "config/reward/rewarditemconfig.xml",
    "config/throughthebeast/summonbeastfragmentcfg.xml",
];
/// `reandomType` (assim mesmo, no arquivo) do prêmio em que o jogador escolhe; nos outros é sorteio, fora o que vem sempre.
const ESCOLHE: u32 = 3;
/// Quantos pacotes um dentro do outro seguir até o que se procura.
const FUNDO: u32 = 3;

/// O que o jogador tem na bolsa: o número e quantos de cada, e nos itens o nome que o jogo mostra.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bolsa {
    pub itens: Vec<(u32, u32, String)>,
    pub cartas: Vec<(u32, u32)>,
    /// Os fragmentos de invocação.
    pub fragmentos: Vec<(u32, u32)>,
}

/// Um pacote que dá, sem sorteio, o que se procura: fragmentos de ninja ou de invocação, ou itens do Monte Myoboku.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Pacote {
    pub nome: String,
    /// Os ninjas, as invocações ou os itens, e quantos vêm de cada um.
    pub vem: Vec<(u32, u32)>,
    /// Os que vêm em outro pacote dentro deste, e o nome dele.
    dentro: HashMap<u32, String>,
    /// Só vem um deles, à escolha.
    pub escolhe: bool,
    /// Escolher um deles é deixar de escolher outra coisa.
    pub misto: bool,
}

/// O que há em cada prêmio, enquanto se lê o catálogo.
#[derive(Default)]
struct Premios {
    /// O prêmio e o nome de cada pacote.
    de: HashMap<u32, (u32, String)>,
    /// O item, quantos vêm e se vem sempre.
    vem: HashMap<u32, Vec<(u32, u32, bool)>>,
    de_escolher: HashSet<u32>,
}

impl Premios {
    /// O que o pacote dá do que se procura; `qual` diz o que é cada item.
    fn abrir(&self, item: u32, fundo: u32, qual: &dyn Fn(u32) -> Option<u32>) -> Option<Pacote> {
        let (premio, nome) = self.de.get(&item).filter(|_| fundo > 0)?;
        let escolhe = self.de_escolher.contains(premio);
        let certos = self.vem.get(premio)?.iter().filter(|(_, quantos, sempre)| *quantos > 0 && (escolhe || *sempre));
        let mut novo = Pacote { nome: nome.clone(), escolhe, ..Pacote::default() };
        let (mut achados, mut outros) = (Vec::new(), false);
        for (item, quantos, _) in certos {
            if let Some(qual) = qual(*item) {
                achados.push((qual, *quantos, None));
            } else if let Some(dentro) = self.abrir(*item, fundo - 1, qual) {
                novo.escolhe |= dentro.escolhe;
                novo.misto |= dentro.misto;
                achados.extend(dentro.vem.iter().map(|(qual, vem)| (*qual, vem * quantos, Some(dentro.nome.clone()))));
            } else {
                outros = true;
            }
        }
        novo.misto |= escolhe && outros;
        for (qual, quantos, dentro) in achados {
            match novo.vem.iter_mut().find(|(outro, _)| *outro == qual) {
                Some((_, soma)) if !novo.escolhe => *soma += quantos,
                Some((_, maior)) if *maior >= quantos => {}
                Some((_, maior)) => {
                    *maior = quantos;
                    novo.dentro.remove(&qual);
                    novo.dentro.extend(dentro.map(|dentro| (qual, dentro)));
                }
                None => {
                    novo.vem.push((qual, quantos));
                    novo.dentro.extend(dentro.map(|dentro| (qual, dentro)));
                }
            }
        }
        Some(novo).filter(|novo| !novo.vem.is_empty())
    }
}

#[derive(Debug, Default)]
pub struct Catalogo {
    /// De que ninja é cada carta.
    cartas: HashMap<u32, u32>,
    /// Quantos fragmentos recrutam cada ninja.
    precisa: HashMap<u32, u32>,
    pacotes: HashMap<u32, Pacote>,
    /// O nome de cada invocação.
    pub(super) invocacoes: HashMap<u32, String>,
    /// De que invocação é cada fragmento, quantos a completam e os baús e pacotes que os dão.
    fragmentos: HashMap<u32, u32>,
    completa: HashMap<u32, u32>,
    de_invocar: HashMap<u32, Pacote>,
    pub(super) de_treino: HashMap<u32, Pacote>,
}

/// Os arquivos de prêmios têm um elemento por linha, com os valores em atributos.
fn elementos(fechado: &[u8], mut cada: impl FnMut(&Linha)) -> Result<(), String> {
    let aberto = flate2::read::ZlibDecoder::new(fechado).take(256 << 20);
    for texto in BufReader::new(aberto).split(b'\n') {
        let texto = texto.map_err(|_| "Os prêmios do jogo estão danificados.")?;
        let texto = String::from_utf8_lossy(&texto);
        let mut elemento = Linha::new();
        // Entre aspas: nome, valor, nome, valor.
        let mut partes = texto.split('"');
        while let (Some(nome), Some(valor)) = (partes.next(), partes.next()) {
            let nome = nome.trim().trim_end_matches('=').rsplit(' ').next().unwrap_or_default();
            elemento.entry(nome.to_owned()).or_default().push(valor.to_owned());
        }
        if !elemento.is_empty() {
            cada(&elemento);
        }
    }
    Ok(())
}

impl Catalogo {
    /// Os arquivos na ordem de `ARQUIVOS`.
    pub fn ler(arquivos: [&[u8]; 5]) -> Result<Self, String> {
        let [cartas, itens, premios, vem, invocacoes] = arquivos;
        let mut novo = Self::default();
        linhas(cartas, |linha| {
            let (carta, ninja, precisa) = (numero(linha, "id"), numero(linha, "ninja"), numero(linha, "cardFragNum"));
            if ninja > 0 && precisa > 0 {
                novo.cartas.insert(carta, ninja);
                novo.precisa.insert(ninja, precisa);
            }
        })?;
        linhas(invocacoes, |linha| {
            let (qual, precisa) = (numero(linha, "beastId"), numero(linha, "beastFragmentNum"));
            if qual > 0 && precisa > 0 {
                novo.fragmentos.insert(numero(linha, "id"), qual);
                novo.completa.insert(qual, precisa);
                novo.invocacoes.insert(qual, um(linha, "name").trim().to_owned());
            }
        })?;
        let mut tudo = Premios::default();
        elementos(premios, |linha| {
            if numero::<u32>(linha, "reandomType") == ESCOLHE && numero::<u32>(linha, "randomNum") == 1 {
                tudo.de_escolher.insert(numero(linha, "id"));
            }
        })?;
        elementos(vem, |linha| {
            let vem = (numero(linha, "itemId"), numero(linha, "num"), um(linha, "sure") == "1");
            tudo.vem.entry(numero(linha, "id")).or_default().push(vem);
        })?;
        linhas(itens, |linha| {
            let premio = numero(linha, "val2");
            if tudo.vem.contains_key(&premio) {
                tudo.de.insert(numero(linha, "id"), (premio, um(linha, "name").to_owned()));
            }
        })?;
        let todos = |qual: &dyn Fn(u32) -> Option<u32>| tudo.de.keys().filter_map(|id| Some((*id, tudo.abrir(*id, FUNDO, qual)?))).collect::<HashMap<_, _>>();
        novo.pacotes = todos(&|item| novo.cartas.get(&item).copied());
        novo.de_invocar = todos(&|item| novo.fragmentos.get(&item).copied());
        for (id, pacote) in &mut novo.de_invocar {
            pacote.misto = pacote.escolhe && novo.pacotes.contains_key(id);
        }
        novo.de_treino = todos(&|item| alocar::myoboku::TREINOS.iter().any(|(_, dele, _)| *dele == item).then_some(item));
        Ok(novo)
    }
}

/// O que fazer com um pacote.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Escolha {
    pub pacote: String,
    pub quantos: u32,
    pub ninja: u32,
    /// Com quantos fragmentos fica depois deste pacote e dos anteriores, e de quantos precisa.
    pub fica: u32,
    pub precisa: u32,
    pub misto: bool,
    /// O pacote de dentro em que ele vem, se não é neste mesmo.
    pub dentro: Option<String>,
    /// Vem sempre, sem escolher.
    pub inteiro: bool,
}

impl Escolha {
    /// "Escolha em X (2 unidades), no Y".
    pub fn onde(&self) -> String {
        let unidades = if self.quantos > 1 { format!(" ({} unidades)", self.quantos) } else { String::new() };
        let dentro = self.dentro.as_ref().map_or_else(String::new, |dentro| format!(", no {dentro}"));
        format!("{}{unidades}{dentro}", self.pacote)
    }
}

/// Os pacotes da bolsa que dão ninja à escolha, e o que o jogador já tem de cada ninja. O mesmo vale para as invocações.
pub(super) struct Guardados<'a> {
    pacotes: Vec<(String, u32, &'a Pacote)>,
    fragmentos: HashMap<u32, u32>,
    precisa: &'a HashMap<u32, u32>,
}

impl<'a> Guardados<'a> {
    pub fn novos(catalogo: &'a Catalogo, bolsa: &Bolsa) -> Self {
        Self::contar(&catalogo.pacotes, &catalogo.cartas, &catalogo.precisa, bolsa, &bolsa.cartas)
    }

    pub fn de_invocar(catalogo: &'a Catalogo, bolsa: &Bolsa) -> Self {
        Self::contar(&catalogo.de_invocar, &catalogo.fragmentos, &catalogo.completa, bolsa, &bolsa.fragmentos)
    }

    fn contar(todos: &'a HashMap<u32, Pacote>, de_quem: &HashMap<u32, u32>, precisa: &'a HashMap<u32, u32>, bolsa: &Bolsa, soltos: &[(u32, u32)]) -> Self {
        let mut pacotes: Vec<(u32, String, u32, &Pacote)> = Vec::new();
        for (id, quantos, nome) in &bolsa.itens {
            let Some(pacote) = todos.get(id).filter(|_| *quantos > 0) else {
                continue;
            };
            // O jogo separa em pilhas o que não cabe em uma casa.
            match pacotes.iter_mut().find(|(outro, ..)| outro == id) {
                Some((_, _, soma, _)) => *soma += quantos,
                None => pacotes.push((*id, if nome.is_empty() { pacote.nome.clone() } else { nome.clone() }, *quantos, pacote)),
            }
        }
        let mut fragmentos = HashMap::new();
        for (carta, quantos) in soltos {
            if let Some(ninja) = de_quem.get(carta) {
                *fragmentos.entry(*ninja).or_default() += quantos;
            }
        }
        Self { pacotes: pacotes.into_iter().map(|(_, nome, quantos, pacote)| (nome, quantos, pacote)).collect(), fragmentos, precisa }
    }

    pub fn pacotes(&self) -> usize {
        self.pacotes.iter().map(|(_, quantos, _)| *quantos as usize).sum()
    }

    /// Quantos fragmentos o jogador tem do ninja, quantos teria com todos os pacotes nele e de quantos precisa.
    pub fn alcance(&self, ninja: u32) -> Option<(u32, u32, u32)> {
        let tem = self.fragmentos.get(&ninja).copied().unwrap_or(0);
        let vem = |pacote: &Pacote| pacote.vem.iter().find(|(id, _)| *id == ninja).map_or(0, |(_, vem)| *vem);
        let com_todos = tem + self.pacotes.iter().map(|(_, quantos, pacote)| quantos * vem(pacote)).sum::<u32>();
        Some((tem, com_todos, *self.precisa.get(&ninja)?))
    }

    /// Os ninjas que os pacotes podem dar, menos os que os fragmentos da bolsa já recrutam: neles o pacote se perde.
    pub fn ninjas(&self) -> Vec<u32> {
        let mut todos: Vec<u32> = self.pacotes.iter().flat_map(|(_, _, pacote)| pacote.vem.iter().map(|(ninja, _)| *ninja)).collect();
        todos.retain(|ninja| self.alcance(*ninja).is_some_and(|(tem, _, precisa)| tem < precisa));
        todos.sort_unstable();
        todos.dedup();
        todos
    }

    /// O que um ninja ganha com os pacotes que mais dão fragmentos dele, sem contar os outros ninjas.
    pub fn so_nele(&self, ninja: u32) -> Option<Escolha> {
        let (escolhas, _) = self.gastar(&[ninja]);
        escolhas.into_iter().next()
    }

    /// Gasta os pacotes nos ninjas na ordem dada, sem passar do que cada um precisa, e diz quantos sobraram.
    pub fn gastar(&self, ninjas: &[u32]) -> (Vec<Escolha>, usize) {
        let mut restam: Vec<u32> = self.pacotes.iter().map(|(_, quantos, _)| *quantos).collect();
        let mut escolhas = Vec::new();
        for &ninja in ninjas {
            let Some((mut fica, _, precisa)) = self.alcance(ninja) else {
                continue;
            };
            // Primeiro os que dão mais fragmentos dele.
            let vem = |i: usize| self.pacotes[i].2.vem.iter().find(|(id, _)| *id == ninja).map_or(0, |(_, vem)| *vem);
            let mut quais: Vec<usize> = (0..restam.len()).filter(|&i| vem(i) > 0).collect();
            quais.sort_by_key(|&i| std::cmp::Reverse(vem(i)));
            for i in quais {
                let quantos = restam[i].min(precisa.saturating_sub(fica).div_ceil(vem(i)));
                if quantos > 0 {
                    restam[i] -= quantos;
                    fica += quantos * vem(i);
                    let (nome, _, pacote) = &self.pacotes[i];
                    let dentro = pacote.dentro.get(&ninja).cloned();
                    escolhas.push(Escolha { pacote: nome.clone(), quantos, ninja, fica, precisa, misto: pacote.misto, dentro, inteiro: !pacote.escolhe });
                }
            }
        }
        (escolhas, restam.iter().map(|quantos| *quantos as usize).sum())
    }
}

#[cfg(test)]
pub(super) mod testes {
    use super::*;
    use std::io::Write;

    fn comprimir(texto: &str) -> Vec<u8> {
        let mut fechado = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        fechado.write_all(texto.as_bytes()).unwrap();
        fechado.finish().unwrap()
    }

    fn fechar(linhas: &[&str]) -> Vec<u8> {
        let mut texto = String::new();
        for linha in linhas {
            let campos = linha.split(' ').map(|campo| campo.split_once('=').unwrap());
            let campos: String = campos.map(|(nome, valor)| format!("<{nome}>{valor}</{nome}>\n")).collect();
            texto += &format!("<row>\n{campos}</row>\n");
        }
        comprimir(&texto)
    }

    /// Os do Monte Myoboku: o 21 dá 10 do primeiro item e, por sorteio, o segundo; o 22 deixa escolher 5 de um dos dois;
    /// o 23 traz três do 22 e um item qualquer; o 24 deixa escolher 50 do primeiro ou outra coisa; o 25 é sorteio.
    pub fn de_treino() -> Catalogo {
        let (um, dois) = (10_840_044, 10_840_052);
        let itens = [21, 22, 23, 24, 25].map(|id| format!("id={id} name=P{id} val2={}", id + 100));
        let itens = fechar(&itens.each_ref().map(String::as_str));
        let premios = [(121, 1, 0), (122, 3, 1), (123, 1, 0), (124, 3, 1), (125, 1, 1)];
        let premios = premios.map(|(id, tipo, num)| format!("<rewardCfg id=\"{id}\" reandomType=\"{tipo}\" randomNum=\"{num}\"/>\n"));
        let vem = [(121, um, 1, 10), (121, dois, 0, 10), (122, um, 0, 5), (122, dois, 0, 5), (123, 22, 1, 3), (123, 7, 1, 1), (124, um, 0, 50), (124, 7, 0, 1), (125, um, 0, 99)];
        let vem = vem.map(|(id, item, sempre, num)| format!("\t<rewardItemCfg id=\"{id}\" itemId=\"{item}\" sure=\"{sempre}\" num=\"{num}\" name=\"\"/>\n"));
        Catalogo::ler([&fechar(&[]), &itens, &comprimir(&premios.concat()), &comprimir(&vem.concat()), &fechar(&[])]).unwrap()
    }

    #[test]
    fn acha_os_itens_do_myoboku_sem_contar_sorteio() {
        let catalogo = de_treino();
        let mut todos: Vec<_> = catalogo.de_treino.iter().map(|(id, pacote)| (*id, pacote.vem.clone(), pacote.escolhe, pacote.misto)).collect();
        todos.sort();
        let (um, dois) = (10_840_044, 10_840_052);
        let certo = [
            (21, vec![(um, 10)], false, false),
            (22, vec![(um, 5), (dois, 5)], true, false),
            (23, vec![(um, 15), (dois, 15)], true, false),
            (24, vec![(um, 50)], true, true),
        ];
        assert_eq!(todos, certo);
        let dentro = |id: u32| catalogo.de_treino[&id].dentro.get(&um).map(String::as_str);
        assert_eq!((&*catalogo.de_treino[&22].nome, dentro(22), dentro(23)), ("P22", None, Some("P22")));
    }

    /// O pacote 1 dá 30 do ninja 40 ou 10 do 60; o 2 é sorteio; o 3 dá 5 do 60. O 5 dá a Cobra ou a Lesma inteiras, ou
    /// uns fragmentos do Touro. O 6 deixa escolher entre o 1 e o 3; o 7 dá sempre 8 do 60.
    pub fn catalogo() -> Catalogo {
        let cartas = fechar(&["id=600 ninja=60 cardFragNum=80", "id=400 ninja=40 cardFragNum=80", "id=700 ninja=0 cardFragNum=80"]);
        let itens = fechar(&["id=1 name=Um val2=11", "id=2 name=Dois val2=12", "id=3 name=Três val2=13", "id=4 name=Outro val2=0", "id=5 name=Baú val2=14", "id=6 name=Grande val2=15", "id=7 name=Certo val2=16"]);
        let premios = [(11, 3), (12, 1), (13, 3), (14, 3), (15, 3), (16, 1)].map(|(id, tipo)| format!("<rewardCfg id=\"{id}\" reandomType=\"{tipo}\" randomNum=\"1\"/>\n"));
        let vem = [(11, 400, 30), (11, 600, 10), (12, 400, 80), (13, 600, 5), (14, 923, 80), (14, 924, 80), (14, 925, 5), (15, 1, 1), (15, 3, 4), (16, 600, 8)];
        let vem = vem.map(|(id, item, num)| format!("\t<rewardItemCfg id=\"{id}\" itemId=\"{item}\" sure=\"{}\" num=\"{num}\" name=\"\"/>\n", if id == 16 { "1" } else { "" }));
        let (premios, vem) = (comprimir(&format!("<rewardConfig>\n{}</rewardConfig>\n", premios.concat())), comprimir(&vem.concat()));
        let invocacoes = [(923, "Cobra"), (924, "Lesma"), (925, "Touro")];
        let invocacoes = invocacoes.map(|(id, nome)| format!("id={id} name={nome} beastFragmentNum=80 beastId={}", 20_000_000 + id - 900));
        let invocacoes = fechar(&invocacoes.each_ref().map(String::as_str));
        Catalogo::ler([&cartas, &itens, &premios, &vem, &invocacoes]).unwrap()
    }

    #[test]
    fn soma_os_fragmentos_de_invocacao() {
        let catalogo = catalogo();
        let bolsa = Bolsa { itens: vec![(5, 2, String::new()), (1, 9, String::new())], fragmentos: vec![(925, 72), (924, 80)], ..Bolsa::default() };
        let guardados = Guardados::de_invocar(&catalogo, &bolsa);
        // A Lesma já está completa: o baú se perderia nela.
        assert_eq!((guardados.pacotes(), guardados.ninjas()), (2, vec![20_000_023, 20_000_025]));
        let (escolhas, sobram) = guardados.gastar(&[20_000_025]);
        assert_eq!((escolhas[0].quantos, escolhas[0].fica, escolhas[0].precisa, sobram), (2, 82, 80, 0));
        assert!(!escolhas[0].misto);
        assert_eq!(Guardados::de_invocar(&catalogo, &Bolsa::default()).pacotes(), 0);
    }

    #[test]
    fn olha_o_pacote_dentro_do_pacote() {
        let catalogo = catalogo();
        let bolsa = Bolsa { itens: vec![(6, 2, String::new()), (7, 1, String::new())], ..Bolsa::default() };
        let guardados = Guardados::novos(&catalogo, &bolsa);
        assert_eq!(guardados.ninjas(), [40, 60]);
        // O 60 vem nos dois de dentro: vale o que dá mais, os quatro do 3.
        assert_eq!((guardados.alcance(40), guardados.alcance(60)), (Some((0, 60, 80)), Some((0, 48, 80))));
        let onde: Vec<_> = guardados.gastar(&[60]).0.iter().map(|escolha| (escolha.onde(), escolha.inteiro)).collect();
        assert_eq!(onde, [("Grande (2 unidades), no Três".to_owned(), false), ("Certo".to_owned(), true)]);
        assert_eq!(guardados.so_nele(40).unwrap().onde(), "Grande (2 unidades), no Um");
    }

    #[test]
    fn gasta_os_pacotes_no_que_mais_vale() {
        let catalogo = catalogo();
        let nada = || String::new();
        let bolsa = Bolsa { itens: vec![(1, 2, nada()), (1, 1, nada()), (2, 9, nada()), (3, 1, "Caixa".into()), (4, 5, nada())], cartas: vec![(400, 25), (700, 99)], ..Bolsa::default() };
        let guardados = Guardados::novos(&catalogo, &bolsa);
        // Sorteios não entram, e as pilhas do mesmo pacote somam.
        assert_eq!(guardados.pacotes(), 4);
        assert_eq!(guardados.ninjas(), [40, 60]);
        assert_eq!((guardados.alcance(40), guardados.alcance(60), guardados.alcance(70)), (Some((25, 115, 80)), Some((0, 35, 80)), None));
        let (escolhas, sobram) = guardados.gastar(&[40, 60]);
        let resumo: Vec<_> = escolhas.iter().map(|e| (&*e.pacote, e.quantos, e.ninja, e.fica)).collect();
        // Dois bastam para o 40; o terceiro vai para o 60.
        assert_eq!(resumo, [("Um", 2, 40, 85), ("Um", 1, 60, 10), ("Caixa", 1, 60, 15)]);
        assert_eq!(sobram, 0);
        assert_eq!(guardados.gastar(&[]).1, 4);
        // Com os fragmentos já completos o ninja não aparece, e fragmento sem pacote também não.
        let pronto = Bolsa { cartas: vec![(400, 80)], ..bolsa };
        let guardados = Guardados::novos(&catalogo, &pronto);
        assert_eq!((guardados.ninjas(), guardados.gastar(&[40])), (vec![60], (Vec::new(), 4)));
        assert!(Guardados::novos(&catalogo, &Bolsa { itens: Vec::new(), ..pronto }).ninjas().is_empty());
    }
}
