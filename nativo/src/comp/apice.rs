//! O Teste do Ápice: o jogo empresta todos os ninjas no nível 100 com a mesma vida, e cada patente tem um limite de
//! fichas. Para cada patente, procura o time que mais vence os outros times bons que cabem no mesmo limite.

use super::duelo::{Adversario, Adversarios, Lado};
use super::*;

/// O nome curto cabe no botão.
const PATENTES: [(&str, &str, u32); 6] = [
    ("Genin", "Genin", 14),
    ("Chunin", "Chunin", 17),
    ("Jonin", "Jonin", 20),
    ("Kage", "Kage", 23),
    ("S. Kage", "Super Kage", 26),
    ("Sábio", "Sábio", 30),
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
const DO_RANKING: usize = 6;
const VOLTAS: usize = 3;
/// O multiplicador de dano de cada golpe fica no servidor, e a simulação não o vê. Quem o topo usa e quem o jogo cobra
/// mais caro costuma ser mais forte do que ela diz: quanto vale estar em todos os times do ranking, e cada ficha.
const DO_USO: f64 = 0.12;
const DA_FICHA: f64 = 0.01;

#[derive(Clone, Debug, PartialEq)]
struct Escolha {
    time: Time,
    /// O número do elemento, ou 0.
    natureza: usize,
}

struct Apice<'a> {
    busca: Busca<'a>,
    precos: Vec<u32>,
    /// Em que parte dos times do ranking cada um está.
    usos: Vec<f64>,
    /// As unidades com o bônus de cada natureza; a primeira é sem nenhum.
    reforcadas: Vec<Vec<Unidade<'a>>>,
    candidatos: Vec<usize>,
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
        let da_fama = |&quem: &usize| DO_USO * self.usos[quem] + if quem == self.busca.principal { 0.0 } else { DA_FICHA * f64::from(self.precos[quem]) };
        self.vence(escolha, rivais) + escolha.time.ordem.iter().map(da_fama).sum::<f64>()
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
        let time = Time { ordem: ordem.try_into().ok()?, talentos, ajuda: None, esotericas: [true; TAMANHO_DO_TIME] };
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
        todos.extend((0..NATUREZAS.len()).map(|natureza| Escolha { natureza, ..escolha.clone() }));
        todos.retain(|novo| novo != escolha && self.preco(novo) <= limite);
        todos
    }

    fn melhorar(&self, mut escolha: Escolha, limite: u32, rivais: &Adversarios, desistiu: &(dyn Fn() -> bool + Sync)) -> (Escolha, f64) {
        let mut valor = self.valor(&escolha, rivais);
        while !desistiu() {
            let valores = self.vizinhos(&escolha, limite).into_iter().map(|novo| {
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
        let mut achados = em_partes(&saidas, |escolha| self.melhorar(escolha.clone(), limite, rivais, desistiu));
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

    /// Os melhores times do limite, e quanto cada um vence dos outros bons do mesmo limite.
    fn procurar(&self, limite: u32, ranking: &[(u32, TimeDoRanking)], desistiu: &(dyn Fn() -> bool + Sync)) -> Vec<(Escolha, f64)> {
        let passo = (self.candidatos.len() / SAIDAS).max(1);
        let saidas: Vec<Escolha> = (0..self.candidatos.len())
            .step_by(passo)
            .enumerate()
            .filter_map(|(i, quem)| self.completar(self.candidatos[quem], i * 5 + 1, limite))
            .collect();
        // Os do ranking servem de régua mesmo que não caibam no limite: vencer só times fracos não prova nada.
        let do_ranking: Vec<_> = ranking.iter().step_by((ranking.len() / DO_RANKING).max(1)).filter_map(|(_, time)| Adversario::do_evento(self.busca.fichas, time)).collect();
        let mut rivais = do_ranking.clone();
        rivais.extend(saidas.iter().take(RIVAIS).map(|escolha| self.rival(escolha)));
        let mut achados: Vec<(Escolha, f64)> = saidas.into_iter().map(|escolha| (escolha, 0.0)).collect();
        // Cada volta é contra os que venceram as anteriores.
        for volta in 0..VOLTAS {
            let Some(contra) = Adversarios::dos_times(rivais.clone()) else {
                break;
            };
            let saidas = achados.into_iter().take(SAIDAS >> volta).map(|(escolha, _)| escolha).collect();
            achados = self.melhorar_todos(saidas, limite, &contra, desistiu);
            if volta == 0 {
                rivais = do_ranking.clone();
            }
            rivais.extend(achados.iter().take(RIVAIS >> volta).map(|(escolha, _)| self.rival(escolha)));
        }
        // A nota final já conta os vencedores da última volta.
        if let Some(contra) = Adversarios::dos_times(rivais) {
            achados.sort_by_cached_key(|(escolha, _)| std::cmp::Reverse((self.valor(escolha, &contra) * 1e6) as i64));
            achados.iter_mut().for_each(|(escolha, valor)| *valor = self.vence(escolha, &contra));
        }
        achados
    }

    fn descrever(&self, escolha: &Escolha, times: usize, (curto, patente, limite): (&'static str, &str, u32)) -> Sugestao {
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
        texto += " Todos lutam no nível 100 com a mesma vida; o time foi testado contra os do ranking e os melhores deste limite.";
        let usados = escolha.time.ordem.iter().filter(|&&quem| self.usos[quem] > 0.0).map(|&quem| Usado {
            nome: self.busca.unidades[quem].nome.to_owned(),
            times: (self.usos[quem] * times as f64).round() as usize,
        });
        let usados = usados.collect();
        Sugestao { rotulo: Some(curto), observacao: texto, usados, times_do_ranking: times, ..self.busca.descrever(&escolha.time, 1.0) }
    }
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

fn preparar_apice<'a>(
    fichas: &'a Fichas,
    conta: Conta,
    desistiu: &(dyn Fn() -> bool + Sync),
) -> Result<(Apice<'a>, Vec<(u32, TimeDoRanking)>), String> {
    let tente = if conta.em_luta { DEPOIS_DA_LUTA } else { "Feche esta tela e tente de novo com o teste aberto (nível 50 ou mais)." };
    let lista = conta.apice.filter(|lista| !lista.is_empty());
    let lista = lista.ok_or_else(|| format!("O jogo não mandou os ninjas do Teste do Ápice. {tente}"))?;
    let precos: HashMap<u32, u32> = lista.iter().map(|(ninja, preco)| (ninja.id, *preco)).collect();
    let ninjas: Vec<Ninja> = lista.into_iter().map(|(ninja, _)| Ninja { vida: Some(VIDA), ..ninja }).collect();
    let meu = ninjas.iter().find(|ninja| principal(ninja.id).is_some()).cloned();
    // Os do ranking com os atributos do evento, do mais barato ao mais caro.
    let ranking = conta.ranking.unwrap_or_default().into_iter().filter_map(|time| {
        let preco = time.ninjas.iter().map(|(id, _)| precos.get(id)).sum::<Option<u32>>()?;
        let mut fichas: Vec<Ninja> = time.ninjas.iter().filter_map(|(id, _)| ninjas.iter().find(|n| n.id == *id).cloned()).collect();
        fichas.push(Ninja { id: time.principal?.0, ..meu.clone()? });
        Some((preco, TimeDoRanking { fichas, ..time }))
    });
    let mut ranking: Vec<_> = ranking.collect();
    ranking.sort_by_key(|(preco, _)| *preco);
    let conta = Conta { ninjas, talentos: conta.talentos, taticas: conta.taticas, ajudas: conta.ajudas, ..Conta::default() };
    let (busca, _) = preparar(fichas, conta, &[], Aba::Pvp, desistiu)?;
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
    let times = ranking.len().max(1) as f64;
    let usos = busca.unidades.iter().map(|unidade| ranking.iter().filter(|(_, time)| time.ninjas.iter().any(|(id, _)| *id == unidade.id)).count() as f64 / times).collect();
    let mut apice = Apice { busca, precos, usos, reforcadas, candidatos: Vec::new() };
    apice.candidatos = apice.peneirar(&ranking);
    // Os vizinhos da busca comum trocam por todos os ninjas; aqui só pelos candidatos.
    apice.busca.disponiveis = 0;
    Ok((apice, ranking))
}

impl Apice<'_> {
    /// Os ninjas que mais ajudam um time, do melhor ao pior: testar todos em tudo demoraria demais.
    fn peneirar(&self, ranking: &[(u32, TimeDoRanking)]) -> Vec<usize> {
        let unidades = &self.busca.unidades;
        let mut outros: Vec<usize> = (0..unidades.len()).filter(|&i| i != self.busca.principal).collect();
        outros.sort_by(|&a, &b| {
            let forca = |i: usize| unidades[i].ataque + unidades[i].ninjutsu;
            forca(b).total_cmp(&forca(a))
        });
        // Colegas de preços e forças diferentes.
        let colegas: Vec<[usize; 2]> = (0..6).map(|i| [outros[i * outros.len() / 7], outros[(i * outros.len() / 7 + outros.len() / 3) % outros.len()]]).collect();
        let mut rivais: Vec<_> = ranking.iter().take(3).filter_map(|(_, time)| Adversario::do_evento(self.busca.fichas, time)).collect();
        rivais.extend(colegas.iter().enumerate().filter_map(|(i, par)| Some(self.rival(&self.time(&[par[0], par[1], outros[i * 11 % outros.len()]], i % 4)?))));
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
        let do_ranking = |quem: usize| ranking.iter().any(|(_, time)| time.tem(unidades[quem].id));
        let mut baratos = 0;
        let mut escolhidos = Vec::new();
        for (posicao, (quem, _)) in notas.into_iter().enumerate() {
            let barato = self.precos[quem] <= BARATO && baratos < BARATOS;
            baratos += usize::from(barato);
            if posicao < CANDIDATOS || barato || do_ranking(quem) {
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
    let (apice, ranking) = preparar_apice(fichas, conta, desistiu)?;
    let sugestoes = PATENTES.iter().filter_map(|&patente| {
        let (escolha, _) = apice.procurar(patente.2, &ranking, desistiu).into_iter().next()?;
        Some(apice.descrever(&escolha, ranking.len(), patente))
    });
    let sugestoes: Vec<_> = sugestoes.collect();
    if sugestoes.is_empty() {
        return Err(NENHUM_TIME.into());
    }
    let aviso = sem_talentos.then(|| format!("O jogo ainda não mandou seus talentos: foram estimados. {DE_NOVO}"));
    Ok(Montagem { titulo: "Teste do Ápice", aviso, sugestoes, evolucao: None })
}
