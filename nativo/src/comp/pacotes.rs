//! Os pacotes de escolha da bolsa: de qual pegar qual ninja, somando os fragmentos que o jogador já tem.

use super::*;

/// As cartas e fragmentos, os itens comuns, o tipo de cada prêmio e o que vem em cada um.
pub const ARQUIVOS: [&str; 4] = [
    "config/bag/conf/carditemcfg.xml",
    "config/bag/conf/commonitemcfg.xml",
    "config/reward/rewardtransfercfg.xml",
    "config/reward/rewarditemtransfercfg.xml",
];
/// `randomType` do prêmio em que o jogador escolhe; nos outros é sorteio.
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
}

impl Catalogo {
    /// Os arquivos na ordem de `ARQUIVOS`.
    pub fn ler(arquivos: [&[u8]; 4]) -> Result<Self, String> {
        let [cartas, itens, premios, vem] = arquivos;
        let mut novo = Self::default();
        linhas(cartas, |linha| {
            let (carta, ninja, precisa) = (numero(linha, "id"), numero(linha, "ninja"), numero(linha, "cardFragNum"));
            if ninja > 0 && precisa > 0 {
                novo.cartas.insert(carta, ninja);
                novo.precisa.insert(ninja, precisa);
            }
        })?;
        let mut de_escolher: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        linhas(premios, |linha| {
            if numero::<u32>(linha, "randomType") == ESCOLHE && numero::<u32>(linha, "randomNum") == 1 {
                de_escolher.insert(numero(linha, "id"), Vec::new());
            }
        })?;
        linhas(vem, |linha| {
            if let Some(ninjas) = de_escolher.get_mut(&numero(linha, "rewardId"))
                && let Some(ninja) = novo.cartas.get(&numero(linha, "itemId"))
            {
                ninjas.push((*ninja, numero(linha, "num")));
            }
        })?;
        linhas(itens, |linha| {
            if let Some(ninjas) = de_escolher.get(&numero(linha, "val2")).filter(|ninjas| !ninjas.is_empty()) {
                novo.pacotes.insert(numero(linha, "id"), Pacote { nome: um(linha, "name").to_owned(), ninjas: ninjas.clone() });
            }
        })?;
        Ok(novo)
    }
}

/// O que fazer com um pacote, ou com os fragmentos que já bastam.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Escolha {
    /// Vazio quando os fragmentos da bolsa já recrutam.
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

    /// Todos os ninjas que os pacotes ou os fragmentos podem dar.
    pub fn ninjas(&self) -> Vec<u32> {
        let dos_pacotes = self.pacotes.iter().flat_map(|(_, _, pacote)| pacote.ninjas.iter().map(|(ninja, _)| *ninja));
        let mut todos: Vec<u32> = dos_pacotes.chain(self.fragmentos.keys().copied()).collect();
        todos.sort_unstable();
        todos.dedup();
        todos
    }

    /// Gasta os pacotes nos ninjas na ordem dada, sem passar do que cada um precisa, e diz quantos sobraram.
    pub fn gastar(&self, ninjas: &[u32]) -> (Vec<Escolha>, usize) {
        let mut restam: Vec<u32> = self.pacotes.iter().map(|(_, quantos, _)| *quantos).collect();
        let mut escolhas = Vec::new();
        for &ninja in ninjas {
            let Some((mut fica, _, precisa)) = self.alcance(ninja) else {
                continue;
            };
            if fica >= precisa {
                escolhas.push(Escolha { pacote: String::new(), quantos: 0, ninja, fica, precisa });
                continue;
            }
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

    fn fechar(linhas: &[&str]) -> Vec<u8> {
        let mut fechado = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        for linha in linhas {
            let campos = linha.split(' ').map(|campo| campo.split_once('=').unwrap());
            let campos: String = campos.map(|(nome, valor)| format!("<{nome}>{valor}</{nome}>\n")).collect();
            fechado.write_all(format!("<row>\n{campos}</row>\n").as_bytes()).unwrap();
        }
        fechado.finish().unwrap()
    }

    /// O pacote 1 dá 30 do ninja 40 ou 10 do 60; o 2 é sorteio; o 3 dá 5 do 60.
    pub fn catalogo() -> Catalogo {
        let cartas = fechar(&["id=600 ninja=60 cardFragNum=80", "id=400 ninja=40 cardFragNum=80", "id=700 ninja=0 cardFragNum=80"]);
        let itens = fechar(&["id=1 name=Um val2=11", "id=2 name=Dois val2=12", "id=3 name=Três val2=13", "id=4 name=Outro val2=0"]);
        let premios = fechar(&["id=11 randomType=3 randomNum=1", "id=12 randomType=1 randomNum=1", "id=13 randomType=3 randomNum=1"]);
        let vem = fechar(&["rewardId=11 itemId=400 num=30", "rewardId=11 itemId=600 num=10", "rewardId=12 itemId=400 num=80", "rewardId=13 itemId=600 num=5"]);
        Catalogo::ler([&cartas, &itens, &premios, &vem]).unwrap()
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
        // Com os fragmentos já completos não gasta pacote nenhum.
        let pronto = Bolsa { cartas: vec![(400, 80)], ..bolsa };
        let (escolhas, sobram) = Guardados::novos(&catalogo, &pronto).gastar(&[40]);
        assert_eq!((escolhas[0].pacote.is_empty(), escolhas.len(), sobram), (true, 1, 4));
    }
}
