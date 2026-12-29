//! O Teste do Ápice: o jogo empresta todos os ninjas no nível 100 com a mesma vida, e cada patente tem um limite de
//! fichas. Para a patente que o jogador escolhe, procura os times que mais vencem os outros bons que cabem no mesmo
//! limite. Lá não valem tática nem ajuda ninja, e o ranking do servidor, limitado pelo que cada um tem, não entra na
//! conta. Quem é forte no PvP vem de `meta.txt`: a simulação sozinha escolhe quem fecha a corrente, e não quem vence.
//! As lutas do próprio jogador (`registro.rs`) corrigem os dois.

use super::duelo::{Adversario, Adversarios, Lado};
use super::meta::META;
use super::*;

/// O título da folha e o limite de cada uma.
const PATENTES: [(&str, &str, u32); 6] = [
    ("Teste do Ápice · Genin", "Genin", 14),
    ("Teste do Ápice · Chunin", "Chunin", 17),
    ("Teste do Ápice · Jonin", "Jonin", 20),
    ("Teste do Ápice · Kage", "Kage", 23),
    ("Teste do Ápice · Super Kage", "Super Kage", 26),
    ("Teste do Ápice · Sábio", "Sábio", 30),
];
/// O bônus de natureza: quanto custa, e quanto aumenta o dano de quem é do elemento.
const PRECO_DA_NATUREZA: u32 = 3;
const DA_NATUREZA: f64 = 0.1;
const NATUREZAS: [&str; 6] = ["", "Água", "Fogo", "Vento", "Relâmpago", "Terra"];
/// Todos têm a mesma vida; só importa que esteja na escala dos outros atributos.
const VIDA: f64 = 34_000.0;
/// Os ninjas que entram na busca, de todos e entre os baratos.
const CANDIDATOS: usize = 28;
const BARATOS: usize = 18;
const BARATO: u32 = 4;
/// De quantos times a busca sai, e contra quantos cada um luta.
const SAIDAS: usize = 12;
const RIVAIS: usize = 8;
const VOLTAS: usize = 3;
/// De quantos dos times que perderam a busca também sai.
const REPROVADOS: usize = 2;
/// O multiplicador de dano de cada golpe fica no servidor, e a simulação não o vê. Quem o jogo cobra mais caro costuma
/// ser mais forte do que ela diz: quanto vale cada ficha.
const DA_FICHA: f64 = 0.01;
/// Quanto pesam a força dos três no PvP e jogarem juntos de verdade, onde vencer todas as lutas vale 1. O tier pesa mais:
/// a simulação exagera quem só persegue.
const DO_PVP: f64 = 2.0;
const JUNTOS: f64 = 0.15;
/// Quanto pesa ser um dos times mais usados com o principal dele.
const COM_O_PRINCIPAL: f64 = 0.1;
/// Quanto pesa o que as lutas dele ensinaram.
const DO_REGISTRO: f64 = 1.5;
/// Quantos dos times de verdade entram na busca e lutam contra os outros.
const DE_VERDADE: usize = 8;
/// As invocações nas fichas de habilidades. O evento libera todas.
const INVOCACOES: std::ops::RangeInclusive<u32> = 20_000_611..=20_000_666;

#[derive(Clone, Debug, PartialEq)]
struct Escolha {
    time: Time,
    /// O número do elemento, ou 0.
    natureza: usize,
}

struct Apice<'a> {
    busca: Busca<'a>,
    /// A força de cada unidade no PvP, e os times de verdade que dá para montar com elas.
    forca: Vec<f64>,
    de_verdade: Vec<[usize; 3]>,
    precos: Vec<u32>,
    /// As unidades com o bônus de cada natureza; a primeira é sem nenhum.
    reforcadas: Vec<Vec<Unidade<'a>>>,
    candidatos: Vec<usize>,
    invocacoes: Vec<u32>,
}

impl<'a> Apice<'a> {
    fn preco(&self, escolha: &Escolha) -> u32 {
        let dos_ninjas: u32 = escolha.time.ordem.iter().map(|&quem| self.precos[quem]).sum();
        dos_ninjas + if escolha.natureza > 0 { PRECO_DA_NATUREZA } else { 0 }
    }

    fn lado<'b>(&'b self, escolha: &Escolha) -> Lado<'b> {
        let unidades = escolha.time.ordem.map(|quem| &self.reforcadas[escolha.natureza][quem]);
        Lado { unidades, ..self.busca.lado(&escolha.time) }
    }

    /// O que ordena os times.
    fn valor(&self, escolha: &Escolha, rivais: &Adversarios) -> f64 {
        let dos_ninjas: u32 = escolha.time.ordem.iter().map(|&quem| self.precos[quem]).sum();
        let forca: f64 = escolha.time.ordem.iter().map(|&quem| self.forca[quem]).sum();
        let conjunto = match self.juntos(&escolha.time.ordem) {
            3 => JUNTOS,
            2 => JUNTOS / 2.0,
            _ => 0.0,
        };
        let conjunto = conjunto + if self.busca.da_classe(&escolha.time) { COM_O_PRINCIPAL } else { 0.0 };
        self.vence(escolha, rivais) + DA_FICHA * f64::from(dos_ninjas) + DO_PVP * forca / (TAMANHO_DO_TIME - 1) as f64 + conjunto + DO_REGISTRO * self.busca.aprendido(&escolha.time)
    }

    /// Quantos deles, no máximo, estão num mesmo time de verdade.
    fn juntos(&self, ordem: &[usize]) -> usize {
        self.de_verdade.iter().map(|time| time.iter().filter(|quem| ordem.contains(quem)).count()).max().unwrap_or(0)
    }

    /// Que parte das lutas o time vence.
    fn vence(&self, escolha: &Escolha, rivais: &Adversarios) -> f64 {
        rivais.enfrentar(&self.lado(escolha)).esperadas() / rivais.quantos() as f64
    }

    /// Um time com estes ninjas, na ordem dada, com o principal na `vez`.
    fn time(&self, tres: &[usize], vez: usize) -> Option<Escolha> {
        let mut ordem = tres.to_vec();
        ordem.insert(vez.min(ordem.len()), self.busca.principal);
        let talentos = self.busca.talentos.linhas.iter().map(|_| 0).collect();
        let time = Time { ordem: ordem.try_into().ok()?, talentos, ajuda: None, esotericas: [true; TAMANHO_DO_TIME], invocacao: self.invocacoes.get(vez * 7 % self.invocacoes.len().max(1)).copied() };
        Some(Escolha { time, natureza: 0 }).filter(|escolha| self.busca.permitido(&escolha.time))
    }

    /// Junta ao primeiro os melhores candidatos que ainda cabem.
    fn completar(&self, primeiro: usize, pulo: usize, limite: u32) -> Option<Escolha> {
        let barato = self.candidatos.iter().map(|&i| self.precos[i]).min()?;
        let mut tres = vec![primeiro];
        let quantos = self.candidatos.len();
        for i in (0..quantos).map(|i| (i * pulo + pulo) % quantos).chain(0..quantos) {
            let quem = self.candidatos[i];
            let faltam = (TAMANHO_DO_TIME - 1).saturating_sub(tres.len()) as u32;
            let gasto: u32 = tres.iter().map(|&i| self.precos[i]).sum();
            let cabe = faltam > 0 && gasto + self.precos[quem] + barato * (faltam - 1) <= limite;
            let unidades = &self.busca.unidades;
            if cabe && tres.iter().all(|&outro| outro != quem && !unidades[outro].mesma_pessoa(&unidades[quem])) {
                tres.push(quem);
            }
        }
        self.time(&tres, pulo % TAMANHO_DO_TIME).filter(|escolha| self.preco(escolha) <= limite)
    }

    fn vizinhos(&self, escolha: &Escolha, limite: u32) -> Vec<Escolha> {
        let natureza = escolha.natureza;
        let mut todos: Vec<Escolha> =
            self.busca.vizinhos(&escolha.time).into_iter().map(|time| Escolha { time, natureza }).collect();
        for posicao in (0..TAMANHO_DO_TIME).filter(|&posicao| escolha.time.ordem[posicao] != self.busca.principal) {
            for &quem in &self.candidatos {
                let mut novo = escolha.clone();
                novo.time.ordem[posicao] = quem;
                if self.busca.permitido(&novo.time) {
                    // Sem a natureza sobra para um mais caro.
                    if natureza > 0 {
                        todos.push(Escolha { natureza: 0, ..novo.clone() });
                    }
                    todos.push(novo);
                }
            }
        }
        todos.extend(self.invocacoes.iter().map(|&invocacao| {
            let mut novo = escolha.clone();
            novo.time.invocacao = Some(invocacao);
            novo
        }));
        todos.extend((0..NATUREZAS.len()).map(|natureza| Escolha { natureza, ..escolha.clone() }));
        todos.retain(|novo| novo != escolha && self.preco(novo) <= limite);
        todos
    }

    fn melhorar(&self, mut escolha: Escolha, limite: u32, rivais: &Adversarios, serve: &(dyn Fn(&Escolha) -> bool + Sync), desistiu: &(dyn Fn() -> bool + Sync)) -> (Escolha, f64) {
        let mut valor = self.valor(&escolha, rivais);
        while !desistiu() {
            let valores = self.vizinhos(&escolha, limite).into_iter().filter(|novo| serve(novo)).map(|novo| {
                let valor = self.valor(&novo, rivais);
                (novo, valor)
            });
            match valores.max_by(|a, b| a.1.total_cmp(&b.1)) {
                Some((novo, melhor)) if melhor > valor + 1e-9 => (escolha, valor) = (novo, melhor),
                _ => break,
            }
        }
        (escolha, valor)
    }

    /// Do melhor ao pior, sem repetir os mesmos ninjas.
    fn melhorar_todos(&self, saidas: Vec<Escolha>, limite: u32, rivais: &Adversarios, desistiu: &(dyn Fn() -> bool + Sync)) -> Vec<(Escolha, f64)> {
        let mut achados = em_partes(&saidas, |escolha| self.melhorar(escolha.clone(), limite, rivais, &|_| true, desistiu));
        achados.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut vistos: Vec<Vec<usize>> = Vec::new();
        achados.retain(|(escolha, _)| {
            let mut ninjas = escolha.time.ordem.to_vec();
            ninjas.sort_unstable();
            let novo = !vistos.contains(&ninjas);
            vistos.push(ninjas);
            novo
        });
        achados
    }

    fn rival(&self, escolha: &Escolha) -> Adversario<'a> {
        let unidades = escolha.time.ordem.iter().map(|&quem| self.reforcadas[escolha.natureza][quem].clone()).collect();
        Adversario::pronto(unidades, self.busca.habilidades(&escolha.time))
    }

    /// O time a sugerir. Enquanto o que ele já usou nesta patente vence o bastante, é o mesmo; senão, o melhor do
    /// limite pelo que as lutas ensinaram.
    fn procurar(&self, limite: u32, aprovados: &[Tres], desistiu: &(dyn Fn() -> bool + Sync)) -> Option<Escolha> {
        let passo = (self.candidatos.len() / SAIDAS).max(1);
        // Nos times de verdade o principal costuma ser o último.
        let de_verdade = self.de_verdade.iter().filter_map(|tres| self.time(tres, TAMANHO_DO_TIME - 1));
        let de_verdade: Vec<Escolha> = de_verdade.filter(|escolha| self.preco(escolha) <= limite).take(DE_VERDADE).collect();
        let fixos: Vec<_> = de_verdade.iter().map(|escolha| self.rival(escolha)).collect();
        let outras = (0..self.candidatos.len())
            .step_by(passo)
            .enumerate()
            .filter_map(|(i, quem)| self.completar(self.candidatos[quem], i * 5 + 1, limite));
        let da_classe = self.busca.times_da_classe().filter_map(|time| self.com_estes(*time, limite));
        let repetido = |escolha: &Escolha| self.busca.da_classe(&escolha.time);
        let de_verdade = de_verdade.into_iter().filter(|escolha| !repetido(escolha));
        let mut saidas: Vec<Escolha> = da_classe.chain(de_verdade).chain(outras).take(SAIDAS).collect();
        let mut rivais: Vec<_> = saidas.iter().take(RIVAIS).map(|escolha| self.rival(escolha)).collect();
        if let Some(contra) = Adversarios::dos_times(fixos.clone()).or_else(|| Adversarios::dos_times(rivais.clone()))
            && let Some(mantido) = aprovados.iter().find_map(|time| self.manter(*time, limite, &contra, desistiu))
        {
            return Some(mantido);
        }
        // Trocar um só do time que perdeu também é uma opção.
        saidas.splice(0..0, self.busca.reprovados.iter().filter_map(|time| self.com_estes(*time, limite)).take(REPROVADOS));
        let mut achados: Vec<(Escolha, f64)> = saidas.into_iter().map(|escolha| (escolha, 0.0)).collect();
        // Cada volta é contra os que venceram as anteriores.
        for volta in 0..VOLTAS {
            let Some(contra) = Adversarios::dos_times(rivais.clone()) else {
                break;
            };
            let saidas = achados.into_iter().take(SAIDAS >> volta).map(|(escolha, _)| escolha).collect();
            achados = self.melhorar_todos(saidas, limite, &contra, desistiu);
            // Os de verdade ficam até o fim; os inventados na saída, não.
            if volta == 0 {
                rivais.clone_from(&fixos);
            }
            rivais.extend(achados.iter().take(RIVAIS >> volta).map(|(escolha, _)| self.rival(escolha)));
        }
        // A escolha já conta os vencedores da última volta.
        let Some(contra) = Adversarios::dos_times(rivais) else {
            return achados.into_iter().next().map(|(escolha, _)| escolha);
        };
        let com_valor = achados.into_iter().map(|(escolha, _)| (self.valor(&escolha, &contra), escolha));
        com_valor.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, escolha)| escolha)
    }

    /// Um time com estes ninjas, se o evento ainda empresta todos e eles cabem no limite.
    fn com_estes(&self, time: Tres, limite: u32) -> Option<Escolha> {
        let achar = |id: u32| self.busca.unidades.iter().position(|unidade| unidade.id == id);
        let tres = [achar(time[0])?, achar(time[1])?, achar(time[2])?];
        self.time(&tres, TAMANHO_DO_TIME - 1).filter(|escolha| self.preco(escolha) <= limite)
    }

    /// Os mesmos ninjas, com a melhor ordem, talentos e invocação para eles.
    fn manter(&self, time: Tres, limite: u32, rivais: &Adversarios, desistiu: &(dyn Fn() -> bool + Sync)) -> Option<Escolha> {
        let mut ordem = self.com_estes(time, limite)?.time.ordem;
        let saidas = (0..TAMANHO_DO_TIME).map(|_| {
            ordem.rotate_right(1);
            let tres: Vec<usize> = ordem.iter().copied().filter(|&quem| quem != self.busca.principal).collect();
            let vez = ordem.iter().position(|&quem| quem == self.busca.principal)?;
            self.time(&tres, vez)
        });
        let saidas: Vec<Escolha> = saidas.flatten().collect();
        let achados = em_partes(&saidas, |escolha| self.melhorar(escolha.clone(), limite, rivais, &|novo| self.busca.tres(&novo.time) == time, desistiu));
        achados.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(escolha, _)| escolha)
    }

    fn descrever(&self, escolha: &Escolha, patente: &str, limite: u32, das_lutas: &str) -> Sugestao {
        let nome = |quem: usize| if quem == self.busca.principal { "seu personagem" } else { self.busca.unidades[quem].nome };
        let contas: Vec<_> = escolha.time.ordem.iter().map(|&quem| format!("{} {}", nome(quem), self.precos[quem])).collect();
        let mut texto = format!("{patente}: {} de {limite} fichas ({}", self.preco(escolha), contas.join(", "));
        if escolha.natureza > 0 {
            texto += &format!(", natureza {} {PRECO_DA_NATUREZA}", NATUREZAS[escolha.natureza]);
        }
        texto += ").";
        texto += &if escolha.natureza > 0 {
            format!(" Compre o bônus de {}.", NATUREZAS[escolha.natureza])
        } else {
            " Não compre bônus de natureza: ele rende menos que os ninjas.".into()
        };
        let tres: Vec<usize> = escolha.time.ordem.into_iter().filter(|&quem| quem != self.busca.principal).collect();
        texto += das_lutas;
        texto += &meta::tiers(tres.iter().map(|&quem| (nome(quem), self.forca[quem])));
        if self.juntos(&tres) == tres.len() {
            texto += " Os três jogam juntos em times do topo.";
        }
        texto += if self.busca.da_classe(&escolha.time) { meta::DA_CLASSE } else { "" };
        texto += " Todos lutam no nível 100 com a mesma vida; o time foi testado contra os do topo do PvP que cabem neste limite.";
        Sugestao {
            observacao: texto,
            // No evento não há tática nem ajuda ninja para explicar.
            sobre_a_tatica: String::new(),
            sobre_a_ajuda: String::new(),
            ..self.busca.descrever(&escolha.time, 1.0)
        }
    }
}

fn preparar_apice<'a>(
    fichas: &'a Fichas,
    conta: Conta,
    desistiu: &(dyn Fn() -> bool + Sync),
) -> Result<Apice<'a>, String> {
    let tente = if conta.em_luta { DEPOIS_DA_LUTA } else { "Feche esta tela e tente de novo com o teste aberto (nível 50 ou mais)." };
    let lista = conta.apice.filter(|lista| !lista.is_empty());
    let lista = lista.ok_or_else(|| format!("O jogo não mandou os ninjas do Teste do Ápice. {tente}"))?;
    let precos: HashMap<u32, u32> = lista.iter().map(|(ninja, preco)| (ninja.id, *preco)).collect();
    let ninjas: Vec<Ninja> = lista.into_iter().map(|(ninja, _)| Ninja { vida: Some(VIDA), ..ninja }).collect();
    let (registro, patente) = (conta.registro.clone(), conta.patente);
    let conta = Conta { ninjas, talentos: conta.talentos, ..Conta::default() };
    let (mut busca, _) = preparar(fichas, conta, &[], Aba::Pvp, desistiu)?;
    busca.aprender(&registro, patente);
    let media = |de: fn(&Unidade) -> f64| busca.unidades.iter().map(de).sum::<f64>() / busca.unidades.len() as f64;
    let (defesa, resistencia) = (media(|u| u.defesa), media(|u| u.resistencia));
    // A defesa é descontada depois: para o dano subir 10%, o ataque sobe um pouco menos.
    let reforcar = |valor: f64, defesa: f64| valor.max(valor + DA_NATUREZA * (valor - defesa));
    let reforcadas = (0..NATUREZAS.len()).map(|natureza| {
        let reforcada = |unidade: &Unidade<'a>| {
            let mut nova = unidade.clone();
            if natureza > 0 && nova.tem(&[-(natureza as i32)]) {
                nova.ataque = reforcar(nova.ataque, defesa);
                nova.ninjutsu = reforcar(nova.ninjutsu, resistencia);
            }
            nova
        };
        busca.unidades.iter().map(reforcada).collect()
    });
    let reforcadas = reforcadas.collect();
    let precos = busca.unidades.iter().map(|unidade| precos.get(&unidade.id).copied().unwrap_or(u32::MAX / 8)).collect();
    let persegue = |id: &u32| fichas.habilidades.get(id).is_some_and(|h| h.tipo == 1);
    let invocacoes = INVOCACOES.filter(persegue).collect();
    let forca = busca.unidades.iter().map(|unidade| META.forca_de(unidade.id)).collect();
    let achar = |id: &u32| busca.unidades.iter().position(|unidade| unidade.id == *id);
    let de_verdade = META.times.iter().filter_map(|[a, b, c]| Some([achar(a)?, achar(b)?, achar(c)?])).collect();
    let mut apice = Apice { forca, de_verdade, busca, precos, reforcadas, candidatos: Vec::new(), invocacoes };
    apice.candidatos = apice.peneirar();
    // Os vizinhos da busca comum trocam por todos os ninjas; aqui só pelos candidatos.
    apice.busca.disponiveis = 0;
    Ok(apice)
}

impl Apice<'_> {
    /// Os ninjas que mais ajudam um time, do melhor ao pior: testar todos em tudo demoraria demais.
    fn peneirar(&self) -> Vec<usize> {
        let unidades = &self.busca.unidades;
        let mut outros: Vec<usize> = (0..unidades.len()).filter(|&i| i != self.busca.principal).collect();
        outros.sort_by(|&a, &b| {
            let forca = |i: usize| unidades[i].ataque + unidades[i].ninjutsu;
            forca(b).total_cmp(&forca(a))
        });
        // Colegas de preços e forças diferentes.
        let colegas: Vec<[usize; 2]> = (0..6).map(|i| [outros[i * outros.len() / 7], outros[(i * outros.len() / 7 + outros.len() / 3) % outros.len()]]).collect();
        let rivais = colegas.iter().enumerate().filter_map(|(i, par)| Some(self.rival(&self.time(&[par[0], par[1], outros[i * 11 % outros.len()]], i % 4)?)));
        let rivais: Vec<_> = rivais.collect();
        let Some(rivais) = Adversarios::dos_times(rivais) else {
            return outros;
        };
        let notas = em_partes(&outros, |&quem| {
            let times = colegas.iter().flat_map(|par| [self.time(&[quem, par[0], par[1]], 3), self.time(&[par[0], par[1], quem], 0)]);
            let mut valores: Vec<f64> = times.flatten().map(|escolha| self.valor(&escolha, &rivais)).collect();
            valores.sort_by(|a, b| b.total_cmp(a));
            // Um ninja bom só com os colegas certos também conta.
            valores.iter().take(4).sum::<f64>() / valores.len().clamp(1, 4) as f64
        });
        let mut notas: Vec<(usize, f64)> = outros.into_iter().zip(notas).collect();
        notas.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut baratos = 0;
        let mut escolhidos = Vec::new();
        for (posicao, (quem, _)) in notas.into_iter().enumerate() {
            let barato = self.precos[quem] <= BARATO && baratos < BARATOS;
            baratos += usize::from(barato);
            if posicao < CANDIDATOS || barato {
                escolhidos.push(quem);
            }
        }
        // Sem os mais baratos de todos, os limites pequenos ficam sem saída.
        let menor = self.precos.iter().enumerate().filter(|(i, _)| *i != self.busca.principal).map(|(_, preco)| *preco).min();
        let minimos = (0..unidades.len()).filter(|&i| i != self.busca.principal && Some(self.precos[i]) == menor);
        escolhidos.extend(minimos.filter(|i| !escolhidos.contains(i)).collect::<Vec<_>>());
        escolhidos
    }
}

pub fn montar(fichas: &Fichas, conta: Conta, desistiu: &(dyn Fn() -> bool + Sync)) -> Result<Montagem, String> {
    let sem_talentos = conta.talentos.is_none();
    let (titulo, patente, limite) = *PATENTES.get(conta.patente).unwrap_or(&PATENTES[0]);
    let (qual, registro) = (conta.patente, conta.registro.clone());
    let apice = preparar_apice(fichas, conta, desistiu)?;
    let escolha = apice.procurar(limite, &registro.aprovados(qual), desistiu).ok_or(NENHUM_TIME)?;
    let das_lutas = apice.busca.contar_as_lutas(&escolha.time, &registro, qual);
    let (minhas_lutas, historico) = (apice.busca.minhas_lutas(&escolha.time, &registro, qual), Some(apice.busca.historico(&registro, qual)));
    let sugestoes = vec![Sugestao { minhas_lutas, historico, ..apice.descrever(&escolha, patente, limite, &das_lutas) }];
    let aviso = sem_talentos.then(|| format!("O jogo ainda não mandou seus talentos: foram estimados. {DE_NOVO}"));
    Ok(Montagem { titulo, aviso, sugestoes, evolucao: None, padrao: None })
}
