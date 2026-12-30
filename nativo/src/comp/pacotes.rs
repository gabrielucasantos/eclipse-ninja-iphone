//! Os pacotes de escolha da bolsa: de qual pegar qual ninja, somando os fragmentos que o jogador já tem, e os baús que
//! dão uma invocação inteira.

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
/// `reandomType` (assim mesmo, no arquivo) do prêmio em que o jogador escolhe; nos outros é sorteio.
const ESCOLHE: u32 = 3;

/// O que o jogador tem na bolsa: o número e quantos de cada, e nos itens o nome que o jogo mostra.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bolsa {
    pub itens: Vec<(u32, u32, String)>,
    pub cartas: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Pacote {
    nome: String,
    /// Os ninjas que dá para escolher e quantos fragmentos vêm de cada um.
    ninjas: Vec<(u32, u32)>,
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
    /// O nome dos baús que dão uma invocação inteira, e quais.
    baus: HashMap<u32, (String, Vec<u32>)>,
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
        // De que invocação é cada fragmento, e de quantos ela precisa.
        let mut fragmentos: HashMap<u32, (u32, u32)> = HashMap::new();
        linhas(invocacoes, |linha| {
            let (qual, precisa) = (numero(linha, "beastId"), numero(linha, "beastFragmentNum"));
            if qual > 0 && precisa > 0 {
                fragmentos.insert(numero(linha, "id"), (qual, precisa));
                novo.invocacoes.insert(qual, um(linha, "name").trim().to_owned());
            }
        })?;
        let mut inteiras: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut de_escolher: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        elementos(premios, |linha| {
            if numero::<u32>(linha, "reandomType") == ESCOLHE && numero::<u32>(linha, "randomNum") == 1 {
                de_escolher.insert(numero(linha, "id"), Vec::new());
            }
        })?;
        elementos(vem, |linha| {
            let (premio, item, quantos) = (numero(linha, "id"), numero(linha, "itemId"), numero(linha, "num"));
            let Some(ninjas) = de_escolher.get_mut(&premio) else { return };
            if let Some(ninja) = novo.cartas.get(&item) {
                ninjas.push((*ninja, quantos));
            } else if let Some((qual, _)) = fragmentos.get(&item).filter(|(_, precisa)| quantos >= *precisa) {
                inteiras.entry(premio).or_default().push(*qual);
            }
        })?;
        linhas(itens, |linha| {
            if let Some(ninjas) = de_escolher.get(&numero(linha, "val2")).filter(|ninjas| !ninjas.is_empty()) {
                novo.pacotes.insert(numero(linha, "id"), Pacote { nome: um(linha, "name").to_owned(), ninjas: ninjas.clone() });
            }
            if let Some(quais) = inteiras.get(&numero(linha, "val2")) {
                novo.baus.insert(numero(linha, "id"), (um(linha, "name").to_owned(), quais.clone()));
            }
        })?;
        Ok(novo)
    }

    /// Os baús da bolsa que dão uma invocação inteira à escolha: o nome, quantos e as opções.
    pub(super) fn baus<'a>(&'a self, bolsa: &'a Bolsa) -> Vec<(&'a str, u32, &'a [u32])> {
        let mut baus: Vec<(u32, &str, u32, &[u32])> = Vec::new();
        for (id, quantos, nome) in bolsa.itens.iter().filter(|(_, quantos, _)| *quantos > 0) {
            let Some((do_arquivo, quais)) = self.baus.get(id) else { continue };
            let nome = if nome.is_empty() { do_arquivo } else { nome };
            // O jogo separa em pilhas o que não cabe em uma casa.
            match baus.iter_mut().find(|(outro, ..)| outro == id) {
                Some(bau) => (bau.1, bau.2) = (nome, bau.2 + quantos),
                None => baus.push((*id, nome, *quantos, quais)),
            }
        }
        baus.into_iter().map(|(_, nome, quantos, quais)| (nome, quantos, quais)).collect()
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
}

/// Os pacotes da bolsa que dão ninja à escolha, e o que o jogador já tem de cada ninja.
pub(super) struct Guardados<'a> {
    pacotes: Vec<(String, u32, &'a Pacote)>,
    fragmentos: HashMap<u32, u32>,
    precisa: &'a HashMap<u32, u32>,
}

impl<'a> Guardados<'a> {
    pub fn novos(catalogo: &'a Catalogo, bolsa: &Bolsa) -> Self {
        let mut pacotes: Vec<(u32, String, u32, &Pacote)> = Vec::new();
        for (id, quantos, nome) in &bolsa.itens {
            let Some(pacote) = catalogo.pacotes.get(id).filter(|_| *quantos > 0) else {
                continue;
            };
            // O jogo separa em pilhas o que não cabe em uma casa.
            match pacotes.iter_mut().find(|(outro, ..)| outro == id) {
                Some((_, _, soma, _)) => *soma += quantos,
                None => pacotes.push((*id, if nome.is_empty() { pacote.nome.clone() } else { nome.clone() }, *quantos, pacote)),
            }
        }
        let mut fragmentos = HashMap::new();
        for (carta, quantos) in &bolsa.cartas {
            if let Some(ninja) = catalogo.cartas.get(carta) {
                *fragmentos.entry(*ninja).or_default() += quantos;
            }
        }
        Self { pacotes: pacotes.into_iter().map(|(_, nome, quantos, pacote)| (nome, quantos, pacote)).collect(), fragmentos, precisa: &catalogo.precisa }
    }

    pub fn pacotes(&self) -> usize {
        self.pacotes.iter().map(|(_, quantos, _)| *quantos as usize).sum()
    }

    /// Quantos fragmentos o jogador tem do ninja, quantos teria com todos os pacotes nele e de quantos precisa.
    pub fn alcance(&self, ninja: u32) -> Option<(u32, u32, u32)> {
        let tem = self.fragmentos.get(&ninja).copied().unwrap_or(0);
        let vem = |pacote: &Pacote| pacote.ninjas.iter().find(|(id, _)| *id == ninja).map_or(0, |(_, vem)| *vem);
        let com_todos = tem + self.pacotes.iter().map(|(_, quantos, pacote)| quantos * vem(pacote)).sum::<u32>();
        Some((tem, com_todos, *self.precisa.get(&ninja)?))
    }

    /// Os ninjas que os pacotes podem dar, menos os que os fragmentos da bolsa já recrutam: neles o pacote se perde.
    pub fn ninjas(&self) -> Vec<u32> {
        let mut todos: Vec<u32> = self.pacotes.iter().flat_map(|(_, _, pacote)| pacote.ninjas.iter().map(|(ninja, _)| *ninja)).collect();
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
            let vem = |i: usize| self.pacotes[i].2.ninjas.iter().find(|(id, _)| *id == ninja).map_or(0, |(_, vem)| *vem);
            let mut quais: Vec<usize> = (0..restam.len()).filter(|&i| vem(i) > 0).collect();
            quais.sort_by_key(|&i| std::cmp::Reverse(vem(i)));
            for i in quais {
                let quantos = restam[i].min(precisa.saturating_sub(fica).div_ceil(vem(i)));
                if quantos > 0 {
                    restam[i] -= quantos;
                    fica += quantos * vem(i);
                    escolhas.push(Escolha { pacote: self.pacotes[i].0.clone(), quantos, ninja, fica, precisa });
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

    /// O pacote 1 dá 30 do ninja 40 ou 10 do 60; o 2 é sorteio; o 3 dá 5 do 60. O 5 dá a Cobra ou a Lesma inteiras, ou
    /// uns fragmentos do Touro.
    pub fn catalogo() -> Catalogo {
        let cartas = fechar(&["id=600 ninja=60 cardFragNum=80", "id=400 ninja=40 cardFragNum=80", "id=700 ninja=0 cardFragNum=80"]);
        let itens = fechar(&["id=1 name=Um val2=11", "id=2 name=Dois val2=12", "id=3 name=Três val2=13", "id=4 name=Outro val2=0", "id=5 name=Baú val2=14"]);
        let premios = [(11, 3), (12, 1), (13, 3), (14, 3)].map(|(id, tipo)| format!("<rewardCfg id=\"{id}\" reandomType=\"{tipo}\" randomNum=\"1\"/>\n"));
        let vem = [(11, 400, 30), (11, 600, 10), (12, 400, 80), (13, 600, 5), (14, 923, 80), (14, 924, 80), (14, 925, 5)];
        let vem = vem.map(|(id, item, num)| format!("\t<rewardItemCfg id=\"{id}\" itemId=\"{item}\" sure=\"\" num=\"{num}\" name=\"\"/>\n"));
        let (premios, vem) = (comprimir(&format!("<rewardConfig>\n{}</rewardConfig>\n", premios.concat())), comprimir(&vem.concat()));
        let invocacoes = [(923, "Cobra"), (924, "Lesma"), (925, "Touro")];
        let invocacoes = invocacoes.map(|(id, nome)| format!("id={id} name={nome} beastFragmentNum=80 beastId={}", 20_000_000 + id - 900));
        let invocacoes = fechar(&invocacoes.each_ref().map(String::as_str));
        Catalogo::ler([&cartas, &itens, &premios, &vem, &invocacoes]).unwrap()
    }

    #[test]
    fn so_o_bau_da_invocacao_inteira() {
        let bolsa = Bolsa { itens: vec![(5, 1, String::new()), (1, 9, String::new()), (5, 2, "Baú Raro".into())], cartas: Vec::new() };
        assert_eq!(catalogo().baus(&bolsa), [("Baú Raro", 3, &[20_000_023, 20_000_024][..])]);
        assert!(catalogo().baus(&Bolsa::default()).is_empty());
    }

    #[test]
    fn gasta_os_pacotes_no_que_mais_vale() {
        let catalogo = catalogo();
        let nada = || String::new();
        let bolsa = Bolsa { itens: vec![(1, 2, nada()), (1, 1, nada()), (2, 9, nada()), (3, 1, "Caixa".into()), (4, 5, nada())], cartas: vec![(400, 25), (700, 99)] };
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
