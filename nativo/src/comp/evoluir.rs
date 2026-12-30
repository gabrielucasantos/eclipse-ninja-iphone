//! A aba Evoluir: que ninjas buscar para o PvP, para a Ilusão e para os chefes, e se outro personagem principal
//! aproveitaria melhor os ninjas do jogador. Parte da comp que a aba PvP mostra. Todos são comparados com o mesmo cuidado
//! (mesmo nível, sem runas nem equipamentos), para um ninja novo não perder só por ainda não ter sido evoluído. Só
//! aconselha: não troca nem compra nada.

use super::pacotes::{Bolsa, Catalogo, Escolha, Guardados};
use super::*;

/// Quantos ninjas mostrar em cada lista.
const ALVOS: usize = 5;
/// Quantos pontos a mais, de 100 lutas, um ninja ou um principal precisa render para valer a pena.
const VALE_BUSCAR: f64 = 1.0;
const VALE_TROCAR: f64 = 4.0;
/// Quanto dano a mais, em %, um ninja precisa render na Ilusão ou nos chefes.
const VALE_NO_DANO: f64 = 3.0;
/// Quantos ninjas testar nas lutas, e quantos dos que mais prometem ajustar em cada modo de dano.
const NAS_LUTAS: usize = 60;
const NO_DANO: usize = 16;
/// Em quantos times um ninja que falta aparece para valer o aviso, mesmo sem ganho na conta.
const MUITO_USADO: usize = 3;
/// Quantos ninjas dos pacotes testar, dos mais fortes no PvP, e quantas linhas mostrar.
const DOS_PACOTES: usize = 24;
const LINHAS_DE_PACOTES: usize = 8;
/// Quantas invocações mostrar além das que dá para pegar.
const OUTRAS_INVOCACOES: usize = 2;
/// Da invocação à habilidade dela, que muda de cem em cem com a classe do personagem mas faz o mesmo.
const DA_HABILIDADE: u32 = 610;
const HABILIDADES_DE_INVOCACAO: std::ops::Range<u32> = 20_000_611..20_001_111;
/// Os cinco personagens principais.
const PRINCIPAIS: [u32; 5] = [10_000_101, 10_000_201, 10_000_301, 10_000_401, 10_000_501];

/// Onde o jogo diz como conseguir alguns ninjas: o álbum, e a loja de ninjas.
pub const ALBUM: &str = "config/ninja/ninjacollectninjacfg.xml";
pub const LOJA: &str = "config/ninjastore/ninjahirestorecfg.xml";

/// Os números são vitórias a cada 100 lutas em força igual, com os times do ranking reforçados até a comp do PvP
/// ganhar metade: ela é a régua, e o que passa de 50 é melhor.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Evolucao {
    /// A comp da aba PvP e contra quantos times do ranking lutou.
    pub time_de_hoje: Vec<String>,
    pub times: usize,
    /// Os ninjas que o jogador tem montados no jogo, se são outros.
    pub formacao: Option<Formacao>,
    /// PvP, Ilusão e chefes.
    pub listas: Vec<Lista>,
    /// O que pegar nos pacotes de escolha da bolsa, na ordem.
    pub resgates: Vec<Resgate>,
    pub sobre_os_resgates: String,
    /// O que pegar nos baús de invocação da bolsa.
    pub invocacoes: Vec<Resgate>,
    pub sobre_as_invocacoes: String,
    /// Do que mais vence ao que menos vence.
    pub principais: Vec<Principal>,
    pub sobre_o_principal: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Formacao {
    pub time: Vec<String>,
    pub vence: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lista {
    pub titulo: &'static str,
    pub sobre: String,
    /// Do que mais ajuda ao que menos ajuda.
    pub alvos: Vec<Alvo>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Resgate {
    /// O ninja ou a invocação a escolher.
    pub nome: String,
    pub retrato: String,
    /// De que pacote, e com quantos fragmentos fica.
    pub como: String,
    /// Se com isto já dá para recrutar.
    pub recruta: bool,
    pub ganho: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Alvo {
    pub nome: String,
    pub retrato: String,
    /// Já escrito como a folha mostra: "+4,2%" ou "+12%".
    pub ganho: String,
    /// Por que este.
    pub motivo: String,
    pub time: Vec<String>,
    pub origem: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Principal {
    pub nome: String,
    pub retrato: String,
    pub atual: bool,
    pub usam: usize,
    /// Com os ninjas da comp do PvP, trocando só o personagem.
    pub vence: f64,
}

impl Evolucao {
    pub fn imagens(&self) -> impl Iterator<Item = &str> {
        let resgates = self.resgates.iter().chain(&self.invocacoes).map(|resgate| &*resgate.retrato);
        resgates.chain(self.listas.iter().flat_map(|lista| &lista.alvos).map(|alvo| &*alvo.retrato)).chain(self.principais.iter().map(|principal| &*principal.retrato))
    }
}

/// De onde vem um ninja, pelos arquivos do jogo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Origem {
    /// O nível que abre a loja de ninjas para ele, e o preço lá.
    loja: Option<(u32, u32)>,
    elite: bool,
    album: bool,
}

impl Origem {
    fn texto(self) -> String {
        match self {
            Self { loja: Some((nivel, preco)), .. } => format!("Loja de ninjas do jogo, a partir do nível {nivel} (preço {preco})."),
            Self { elite: true, .. } => "Fragmentos nas instâncias de elite.".into(),
            Self { album: true, .. } => "Recrutamento ou evento: o álbum de ninjas do jogo diz onde.".into(),
            _ => "Os arquivos do jogo não dizem: costuma ser evento.".into(),
        }
    }
}

impl Fichas {
    /// Lê de onde vêm os ninjas. Sem isto a aba funciona, mas não diz onde conseguir.
    pub fn ler_origens(&mut self, album: &[u8], loja: &[u8]) -> Result<(), String> {
        linhas(album, |linha| {
            let origem = self.origens.entry(numero(linha, "id")).or_default();
            origem.album = true;
            origem.elite = !numeros(linha, "eliteDungeon").is_empty();
        })?;
        linhas(loja, |linha| {
            // O jogo deixa na lista os que não vende mais.
            if um(linha, "unable") != "1" {
                self.origens.entry(numero(linha, "id")).or_default().loja = Some((numero(linha, "openlvl"), numero(linha, "cost")));
            }
        })
    }
}

/// O mesmo ninja como veio ao mundo: só o nível conta. As habilidades despertas ficam, que mudam a comp.
fn sem_cuidados(ninja: &Ninja, nivel: u32) -> Ninja {
    ninja.sem_atributos(nivel)
}

/// Com uma casa e vírgula, como a folha mostra.
fn decimal(valor: f64) -> String {
    format!("{valor:.1}").replace('.', ",")
}

/// Como a folha mostra. Somar zero tira o sinal do "-0,0".
fn uma_casa(valor: f64) -> f64 {
    (valor * 10.0).round() / 10.0 + 0.0
}

fn nome_limpo(nome: &str) -> String {
    nome.trim_matches(['[', ']', ' ']).to_owned()
}

impl Busca<'_> {
    /// O principal vai pelo nome dele: a folha compara vários, e "seu personagem" não diria qual.
    fn nomes(&self, time: &Time) -> Vec<String> {
        let classe = principal(self.unidades[self.principal].id).and_then(|classe| self.fichas.ninjas.get(&classe));
        let classe = classe.map(|ficha| nome_limpo(&ficha.nome)).filter(|nome| !nome.is_empty());
        let classe = classe.unwrap_or_else(|| "Seu personagem".into());
        let nome = |&quem: &usize| if quem == self.principal { classe.clone() } else { self.unidades[quem].nome.to_owned() };
        time.ordem.iter().map(nome).collect()
    }

    /// Sobe pela nota, que é rápida, só pelos times que servem, e fica com o do caminho que mais vence nas lutas.
    fn subir(&self, mut time: Time, serve: impl Fn(&Time) -> bool, melhor: &mut Option<(Time, f64)>) {
        let Some(adversarios) = &self.adversarios else {
            return;
        };
        let mut nota = self.nota(&time);
        loop {
            let vence = adversarios.vence(&self.lado(&time));
            if melhor.as_ref().is_none_or(|(_, maior)| vence > *maior) {
                *melhor = Some((time.clone(), vence));
            }
            let vizinhos = self.vizinhos(&time).into_iter().filter(&serve).map(|novo| (self.nota(&novo), novo));
            match vizinhos.max_by(|a, b| a.0.total_cmp(&b.0)) {
                Some((maior, novo)) if maior > nota => (time, nota) = (novo, maior),
                _ => return,
            }
        }
    }

    /// Estes três ninjas com este principal, na melhor ordem e com os melhores talentos para ele.
    fn com_estes(&self, ninjas: &[u32], desistiu: &(dyn Fn() -> bool + Sync)) -> Option<(Time, f64)> {
        let achar = |id: &u32| self.unidades[..self.disponiveis].iter().position(|unidade| unidade.id == *id);
        let tres: [usize; TAMANHO_DO_TIME - 1] = ninjas.iter().map(achar).collect::<Option<Vec<_>>>()?.try_into().ok()?;
        let mut melhor = None;
        // Cada volta parte de outra posição do principal e de outros talentos.
        for vez in 0..TAMANHO_DO_TIME * TALENTOS_POR_LINHA {
            if desistiu() {
                break;
            }
            let mut ordem = tres.to_vec();
            ordem.insert(vez % TAMANHO_DO_TIME, self.principal);
            let talentos = self.talentos.linhas.iter().map(|linha| vez / TAMANHO_DO_TIME % linha.len().max(1)).collect();
            let time = Time { ordem: ordem.try_into().ok()?, talentos, ajuda: None, esotericas: [true; TAMANHO_DO_TIME], invocacao: None };
            if !self.permitido(&time) {
                return None;
            }
            self.subir(time, |novo| tres.iter().all(|quem| novo.ordem.contains(quem)), &mut melhor);
        }
        melhor
    }

    /// Os times que trocam um do `base` por `quem`, um ninja emprestado.
    fn trocas(&self, quem: usize, base: &Time) -> Vec<Time> {
        let trocar = |posicao: usize| {
            let mut time = base.clone();
            time.ordem[posicao] = quem;
            (base.ordem[posicao] != self.principal && self.permitido(&time)).then_some(time)
        };
        (0..TAMANHO_DO_TIME).filter_map(trocar).collect()
    }

    /// O melhor time com `quem` no lugar de um da comp. Só ele entra: assim o ganho é dele, e não de outra troca.
    fn com_ele(&self, quem: usize, base: &Time, desistiu: &(dyn Fn() -> bool + Sync)) -> Option<(Time, f64)> {
        let mut melhor = None;
        for time in self.trocas(quem, base).into_iter().take_while(|_| !desistiu()) {
            let mesmos = time.ordem;
            self.subir(time, |novo| novo.ordem.iter().all(|um| mesmos.contains(um)), &mut melhor);
        }
        melhor
    }

    /// Quanto dano a mais, em %, o melhor time ganha com cada ninja emprestado. Só os que mais prometem são ajustados.
    fn mais_dano(&self, desistiu: &(dyn Fn() -> bool + Sync)) -> Vec<(u32, f64, Vec<String>)> {
        let Some((base, de_hoje)) = self.melhores(desistiu).into_iter().next() else {
            return Vec::new();
        };
        let quais: Vec<usize> = (self.disponiveis..self.unidades.len()).collect();
        let promessas = em_partes(&quais, |&quem| {
            let melhor = self.trocas(quem, &base).into_iter().map(|time| (self.nota(&time), time)).max_by(|a, b| a.0.total_cmp(&b.0));
            melhor.map(|(nota, time)| (nota, quem, time))
        });
        let mut promessas: Vec<_> = promessas.into_iter().flatten().collect();
        promessas.sort_by(|a, b| b.0.total_cmp(&a.0));
        promessas.truncate(NO_DANO);
        em_partes(&promessas, |(nota, quem, time)| {
            let (mut nota, mut time) = (*nota, time.clone());
            // Os outros se ajeitam em volta dele: o time de hoje já é o melhor que se faz sem ele.
            while !desistiu() {
                let vizinhos = self.vizinhos(&time).into_iter().filter(|novo| novo.ordem.contains(quem)).map(|novo| (self.nota(&novo), novo));
                match vizinhos.max_by(|a, b| a.0.total_cmp(&b.0)) {
                    Some((maior, novo)) if maior > nota => (nota, time) = (maior, novo),
                    _ => break,
                }
            }
            (self.unidades[*quem].id, 100.0 * (nota / de_hoje - 1.0), self.nomes(&time))
        })
    }
}

/// Trocar de personagem só quando a conta e o ranking concordam: a conta mede mal proteção e reforço do time, e
/// dá o pior lugar a quem vive disso, mesmo quando é o mais usado do topo. Os principais vêm do melhor ao pior.
fn conselho(principais: &[Principal], times: usize) -> String {
    let (Some(melhor), Some(atual)) = (principais.first(), principais.iter().find(|principal| principal.atual)) else {
        return String::new();
    };
    let ganho = melhor.vence - atual.vence;
    let mut texto = if ganho < VALE_TROCAR {
        "Fique com o seu: com a comp do PvP, nenhum outro venceria bem mais.".to_owned()
    } else if melhor.usam >= atual.usam {
        format!(
            "Vale testar {}: com os mesmos ninjas, venceria {} lutas a mais em cada 100. A troca é em Transfer Role, de graça quando acaba a espera.",
            melhor.nome,
            decimal(ganho)
        )
    } else {
        format!(
            "Fique com o seu por enquanto: a conta prefere {}, mas o ranking usa mais o seu ({} times contra {}).",
            melhor.nome, atual.usam, melhor.usam
        )
    };
    let mais_usado = principais.iter().max_by_key(|principal| principal.usam);
    if let Some(outro) = mais_usado.filter(|outro| outro.usam > atual.usam && outro.nome != melhor.nome) {
        texto += &format!(" O mais usado é {} ({} de {times}), que a conta pode subestimar.", outro.nome, outro.usam);
    }
    texto
}

/// O que pegar nos pacotes da bolsa. `ganhos` tem os ninjas testados que o jogador não tem.
/// Primeiro o plano, que gasta cada pacote uma vez; depois as outras opções dos mesmos pacotes, da melhor à pior.
fn resgatar(fichas: &Fichas, guardados: &Guardados, ganhos: &HashMap<u32, f64>, tem: impl Fn(u32) -> bool) -> (Vec<Resgate>, String) {
    if guardados.pacotes() == 0 {
        return (Vec::new(), "Você não tem baús nem pacotes de escolher ninja na bolsa.".into());
    }
    let mut opcoes: Vec<(u32, bool, f64)> = guardados
        .ninjas()
        .into_iter()
        .filter_map(|ninja| {
            let ganho = *ganhos.get(&ninja)?;
            let (_, com_todos, precisa) = guardados.alcance(ninja)?;
            // Vale pelo ganho e por quanto já dá para juntar: um fragmento de 80 não é um ninja.
            let parte = (f64::from(com_todos) / f64::from(precisa)).min(1.0);
            Some((ninja, com_todos >= precisa, uma_casa(if ganho > 0.0 { ganho * parte } else { ganho })))
        })
        .collect();
    // Quem ajuda antes de quem não ajuda; entre eles, quem já dá para recrutar, que um ninja pela metade não joga.
    // No empate do ganho que a folha mostra vale a força no PvP.
    let ajuda = |ninja: u32| ganhos[&ninja] >= VALE_BUSCAR;
    let forca = |ninja: u32| meta::META.forca_de(ninja);
    opcoes.sort_by(|a, b| ajuda(b.0).cmp(&ajuda(a.0)).then(b.1.cmp(&a.1)).then(b.2.total_cmp(&a.2)).then(forca(b.0).total_cmp(&forca(a.0))).then(a.0.cmp(&b.0)));
    let ordem: Vec<u32> = opcoes.iter().map(|(ninja, ..)| *ninja).filter(|ninja| ajuda(*ninja)).collect();
    let (plano, sobram) = guardados.gastar(&ordem);
    // Só fecha se os pacotes que sobraram dos anteriores bastaram.
    let fecha = |ninja: u32| plano.iter().any(|escolha| escolha.ninja == ninja && escolha.fica >= escolha.precisa);
    let linha = |escolha: &Escolha, no_plano: bool| {
        let conta = format!("{} de {} fragmentos", escolha.fica, escolha.precisa);
        let onde = escolha.onde();
        let como = match (no_plano, plano.is_empty()) {
            _ if escolha.inteiro => format!("Abra {onde}: fica com {conta}."),
            (true, _) => format!("Escolha em {onde}: fica com {conta}."),
            (false, true) => format!("Opção de {onde}: ficaria com {conta}."),
            (false, false) => format!("Outra opção de {onde}: ficaria com {conta}."),
        };
        Resgate {
            nome: fichas.ninjas.get(&escolha.ninja).map_or_else(String::new, |ficha| ficha.nome.clone()),
            retrato: retrato(escolha.ninja),
            como,
            recruta: no_plano && fecha(escolha.ninja),
            ganho: uma_casa(ganhos[&escolha.ninja]),
        }
    };
    let fora_do_plano = opcoes.iter().filter(|(ninja, ..)| plano.iter().all(|escolha| escolha.ninja != *ninja));
    let outras: Vec<Escolha> = fora_do_plano.filter_map(|(ninja, ..)| guardados.so_nele(*ninja)).collect();
    let linhas = plano.iter().map(|escolha| (escolha, true)).chain(outras.iter().map(|escolha| (escolha, false)));
    let linhas: Vec<_> = linhas.take(LINHAS_DE_PACOTES).collect();
    let resgates: Vec<Resgate> = linhas.iter().map(|(escolha, no_plano)| linha(escolha, *no_plano)).collect();
    // Quem não coube na lista ou não entrou nas lutas também está ali para escolher, e o jogador precisa saber.
    let mut fora = guardados.ninjas();
    fora.retain(|ninja| !tem(*ninja) && linhas.iter().all(|(escolha, _)| escolha.ninja != *ninja));
    fora.sort_by(|a, b| forca(*b).total_cmp(&forca(*a)).then(a.cmp(b)));
    let fora: Vec<&str> = fora.iter().filter_map(|ninja| Some(fichas.ninjas.get(ninja)?.nome.as_str())).collect();

    let mut sobre = if resgates.is_empty() && !fora.is_empty() {
        "A conta não chegou aos ninjas dos seus pacotes.".to_owned()
    } else if resgates.is_empty() {
        "Você já tem os ninjas dos seus pacotes: use nos fragmentos de quem joga na sua comp.".to_owned()
    } else if plano.is_empty() {
        "Nenhum ninja novo dos seus pacotes melhora a sua comp do PvP: use nos fragmentos de quem já joga nela.".to_owned()
    } else if resgates.iter().any(|resgate| resgate.recruta) {
        "Abra o primeiro: já dá para recrutar.".to_owned()
    } else {
        "Nenhum pacote fecha um ninja novo ainda. Se for abrir, comece pelo primeiro.".to_owned()
    };
    if sobram > 0 && !plano.is_empty() {
        sobre += &format!(" Outros pacotes ({sobram}): use nos fragmentos de quem já joga.");
    }
    if !fora.is_empty() {
        sobre += &format!(" Seus pacotes também dão: {}.", fora.join(", "));
    }
    (resgates, sobre)
}

/// A Ilusão e os chefes: os ninjas que mais aumentam o dano. `modos` tem cada aba e o que dizer dela.
fn lista_de_dano(titulo: &'static str, modos: &[(&str, Vec<(u32, f64, Vec<String>)>)], alvo: impl Fn(u32, String, String, Vec<String>) -> Alvo) -> Lista {
    // Cada ninja aparece uma vez, onde ajuda mais.
    let mut todos: Vec<(u32, f64, &str, &Vec<String>)> = Vec::new();
    for (modo, achados) in modos {
        for (id, ganho, time) in achados.iter().filter(|(_, ganho, _)| *ganho >= VALE_NO_DANO) {
            match todos.iter_mut().find(|(outro, ..)| outro == id) {
                Some(dele) if dele.1 >= *ganho => {}
                Some(dele) => *dele = (*id, *ganho, *modo, time),
                None => todos.push((*id, *ganho, *modo, time)),
            }
        }
    }
    todos.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let alvos: Vec<Alvo> = todos.into_iter().take(ALVOS).map(|(id, ganho, modo, time)| alvo(id, format!("+{ganho:.0}%"), modo.to_owned(), time.clone())).collect();
    let sobre = if alvos.is_empty() { "Nenhum ninja que falta a você aumentaria o dano. Evolua os que já tem." } else { "O número é o dano a mais do seu melhor time." };
    Lista { titulo, sobre: sobre.into(), alvos }
}

/// A invocação desta habilidade, de qualquer classe.
fn da_habilidade(habilidade: u32) -> Option<u32> {
    HABILIDADES_DE_INVOCACAO.contains(&habilidade).then(|| 20_000_001 + (habilidade - HABILIDADES_DE_INVOCACAO.start) % 100)
}

/// O que pegar nos baús e pacotes que dão invocação, inteira ou em fragmentos. Cada uma entra na comp do PvP, que se
/// ajeita em volta dela, e a régua é a melhor das que o jogador já tem: ele só usa uma por vez.
fn invocar(busca: &Busca, base: &(Time, f64), catalogo: &Catalogo, bolsa: &Bolsa, conta: &Conta, ranking: &[TimeDoRanking]) -> (Vec<Resgate>, String) {
    let guardados = Guardados::de_invocar(catalogo, bolsa);
    if guardados.pacotes() == 0 {
        return (Vec::new(), "Você não tem baús nem pacotes de escolher invocação na bolsa.".into());
    }
    let equipada = conta.talentos.as_ref().and_then(|talentos| da_habilidade(talentos.invocacao?));
    let minhas: Vec<u32> = conta.invocacoes.iter().flatten().copied().chain(equipada).collect();
    let vence = |qual: &u32| {
        let habilidade = qual + DA_HABILIDADE;
        busca.fichas.habilidades.get(&habilidade)?;
        let mut melhor = None;
        let time = Time { invocacao: Some(habilidade), ..base.0.clone() };
        busca.subir(time, |novo| novo.ordem.iter().all(|um| base.0.ordem.contains(um)), &mut melhor);
        Some((*qual, melhor?.1))
    };
    let melhores = |quais: &[u32]| {
        let usam = |qual: u32| ranking.iter().filter(|time| time.talentos.iter().any(|id| da_habilidade(*id) == Some(qual))).count();
        let mut todas: Vec<(u32, f64, usize)> = em_partes(quais, vence).into_iter().flatten().map(|(qual, vence)| (qual, vence, usam(qual))).collect();
        todas.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
        todas
    };
    let mut opcoes = guardados.ninjas();
    opcoes.retain(|qual| !minhas.contains(qual));
    if opcoes.is_empty() {
        return (Vec::new(), "Você já tem todas as invocações dos seus baús e pacotes, ou os fragmentos delas.".into());
    }
    let mut opcoes = melhores(&opcoes);
    // Primeiro as que a bolsa completa: fragmento parado não luta.
    let completa = |qual: u32| guardados.alcance(qual).is_some_and(|(_, com_todos, precisa)| com_todos >= precisa);
    opcoes.sort_by_key(|(qual, ..)| !completa(*qual));
    let minha = melhores(&minhas).first().copied();
    let regua = minha.map_or(base.1, |(_, vence, _)| vence);
    let nome = |qual: u32| catalogo.invocacoes.get(&qual).cloned().unwrap_or_default();
    let linha = |verbo: &str, escolha: &Escolha| {
        let (_, vence, usam) = opcoes.iter().find(|(qual, ..)| *qual == escolha.ninja)?;
        let verbo = if escolha.inteiro { "Abra" } else { verbo };
        let mut como = format!("{verbo} {}: fica com {} de {} fragmentos.", escolha.onde(), escolha.fica, escolha.precisa);
        if escolha.misto {
            como += " Este pacote também dá ninja: só dá para escolher um.";
        }
        como += &match usam {
            0 => String::new(),
            1 => " Em 1 time do ranking.".to_owned(),
            quantos => format!(" Em {quantos} times do ranking."),
        };
        let retrato = format!("assets/bag/item/{}.png", escolha.ninja);
        Some(Resgate { nome: nome(escolha.ninja), retrato, como, recruta: false, ganho: uma_casa(vence - regua) })
    };
    let ordem: Vec<u32> = opcoes.iter().map(|(qual, ..)| *qual).collect();
    let (plano, _) = guardados.gastar(&ordem);
    let mut pegar: Vec<Resgate> = plano.iter().filter_map(|escolha| linha("Escolha em", escolha)).take(LINHAS_DE_PACOTES).collect();
    let fora_do_plano = ordem.iter().filter(|qual| plano.iter().all(|escolha| escolha.ninja != **qual));
    let outras = fora_do_plano.filter_map(|qual| linha("Outra opção de", &guardados.so_nele(*qual)?)).take(OUTRAS_INVOCACOES);
    pegar.extend(outras);
    let nenhuma_fecha = !opcoes.iter().any(|(qual, ..)| completa(*qual));
    let melhora = pegar.first().is_some_and(|linha| linha.ganho > 0.0);
    let mut sobre = match (melhora, minha) {
        (true, Some((qual, ..))) => format!("O número é quantas lutas a mais venceria em cada 100 no PvP do que com {}, a melhor que você já tem.", nome(qual)),
        (true, None) => "O número é quantas lutas a mais venceria em cada 100 no PvP do que sem invocação.".to_owned(),
        (false, Some((qual, ..))) => format!("Nenhuma vence mais no PvP que {}, que você já tem. A primeira é a melhor dos seus baús e pacotes.", nome(qual)),
        (false, None) => "Nenhuma segue os ataques da sua comp do PvP. A primeira é a melhor dos seus baús e pacotes.".to_owned(),
    };
    if nenhuma_fecha {
        sobre += " Nenhuma fica completa com o que está na bolsa: junte mais fragmentos.";
    }
    if conta.invocacoes.is_none() {
        sobre += " O jogo não mostrou as que você tem: confira antes de abrir.";
    }
    (pegar, sobre)
}

pub(super) fn montar(fichas: &Fichas, conta: Conta, desistiu: &(dyn Fn() -> bool + Sync)) -> Result<Montagem, String> {
    const SEM_RANKING: &str = "Não deu para ver os times do ranking, e sem eles não há com o que comparar.";
    let tente = if conta.em_luta { DEPOIS_DA_LUTA } else { DE_NOVO };
    let ranking = conta.ranking.clone().filter(|times| !times.is_empty()).ok_or_else(|| format!("{SEM_RANKING} {tente}"))?;
    let meu = conta.ninjas.iter().find(|ninja| principal(ninja.id).is_some());
    let meu = meu.ok_or_else(|| format!("O jogo ainda não mandou seu personagem. {tente}"))?;
    let (nivel, minha_classe) = (meu.nivel, principal(meu.id));
    let ninjas: Vec<Ninja> = conta.ninjas.iter().map(|ninja| sem_cuidados(ninja, nivel)).collect();

    // A mesma comp da aba PvP: duas telas não podem dizer duas coisas.
    let (mut pvp, _) = preparar(fichas, conta.clone(), &[], Aba::Pvp, desistiu)?;
    let comp = pvp.a_do_pvp(&conta.registro, &padrao::trios_dele(&ranking, &conta.ninjas), desistiu).ok_or(NENHUM_TIME)?;
    let tres = pvp.tres(&comp);

    let tem = |id: u32| ninjas.iter().any(|ninja| ninja.id == id);
    let usam = |id: u32| ranking.iter().filter(|time| time.tem(id)).count();
    let forca = |id: u32| meta::META.forca_de(id);
    // Os que faltam: do ranking, dos mais usados aos menos, e depois todos os que se sabe onde conseguir ou são fortes.
    let mut do_topo: Vec<u32> = ranking.iter().flat_map(|time| time.ninjas.iter().map(|(id, _)| *id)).filter(|id| !tem(*id)).collect();
    do_topo.sort_unstable();
    do_topo.dedup();
    do_topo.sort_by_key(|id| std::cmp::Reverse(usam(*id)));
    let guardados = fichas.pacotes.as_ref().zip(conta.bolsa.as_ref()).map(|(catalogo, bolsa)| Guardados::novos(catalogo, bolsa));
    let mut dos_pacotes = guardados.as_ref().map_or_else(Vec::new, Guardados::ninjas);
    dos_pacotes.retain(|id| !tem(*id) && !do_topo.contains(id));
    dos_pacotes.sort_by(|a, b| forca(*b).total_cmp(&forca(*a)));
    let mut outros: Vec<u32> = fichas.ninjas.keys().copied().filter(|id| fichas.origens.contains_key(id) || forca(*id) >= meta::FORTE).collect();
    outros.retain(|id| !tem(*id) && !do_topo.contains(id) && !dos_pacotes.contains(id) && principal(*id).is_none());
    outros.sort_by(|a, b| forca(*b).total_cmp(&forca(*a)).then(a.cmp(b)));
    let emprestar = |ids: &mut dyn Iterator<Item = u32>| -> Vec<Ninja> { ids.map(|id| Ninja { id, nivel, ..Ninja::default() }).collect() };
    let todos = || do_topo.iter().chain(&dos_pacotes).chain(&outros).copied();
    // Nas lutas, que demoram, só os melhores dos pacotes, que já são dele, os do topo e os mais fortes de todos os servidores.
    let nas_lutas = dos_pacotes.iter().take(DOS_PACOTES).chain(&do_topo).chain(outros.iter().filter(|id| forca(**id) >= meta::FORTE));
    let emprestados = emprestar(&mut nas_lutas.copied().take(NAS_LUTAS));

    // As táticas e a ajuda ninja somam pontos na escala de um ninja evoluído: aqui pesariam demais.
    let igual = |ninjas: Vec<Ninja>| Conta { ninjas, ranking: Some(ranking.clone()), ..Conta::default() };
    let (mut busca, _) = preparar(fichas, igual(ninjas.clone()), &emprestados, Aba::Evoluir, desistiu)?;
    // A ordem e os talentos dependem da vantagem, e ela deles: duas voltas bastam.
    let mut base = busca.com_estes(&tres, desistiu).ok_or(NENHUM_TIME)?;
    let mut adversarios = busca.adversarios.take().ok_or_else(|| format!("{SEM_RANKING} {tente}"))?;
    for _ in 0..2 {
        adversarios.equilibrar(&busca.lado(&base.0));
        busca.adversarios = Some(adversarios);
        base = busca.com_estes(&tres, desistiu).ok_or(NENHUM_TIME)?;
        adversarios = busca.adversarios.take().expect("acabou de entrar");
    }
    adversarios.equilibrar(&busca.lado(&base.0));
    base.1 = adversarios.vence(&busca.lado(&base.0));
    let (vantagem, times) = (adversarios.vantagem, adversarios.quantos());
    busca.adversarios = Some(adversarios);
    let (invocacoes, sobre_as_invocacoes) = match fichas.pacotes.as_ref().zip(conta.bolsa.as_ref()) {
        Some((catalogo, bolsa)) => invocar(&busca, &base, catalogo, bolsa, &conta, &ranking),
        None => (Vec::new(), format!("O jogo não mandou a sua bolsa. {tente}")),
    };
    let (base, vence_hoje) = base;

    let testes: Vec<usize> = (busca.disponiveis..busca.unidades.len()).collect();
    let com_eles = em_partes(&testes, |&quem| busca.com_ele(quem, &base, desistiu).map(|(time, vence)| (busca.unidades[quem].id, vence - vence_hoje, time)));
    let mut com_eles: Vec<(u32, f64, Time)> = com_eles.into_iter().flatten().collect();
    let ganhos: HashMap<u32, f64> = com_eles.iter().map(|(id, ganho, _)| (*id, *ganho)).collect();
    let (resgates, sobre_os_resgates) = match &guardados {
        Some(guardados) => resgatar(fichas, guardados, &ganhos, tem),
        None => (Vec::new(), format!("O jogo não mandou a sua bolsa. {tente}")),
    };
    let nome = |id: u32| fichas.ninjas.get(&id).map_or_else(String::new, |ficha| ficha.nome.clone());
    let alvo = |id: u32, ganho: String, motivo: String, time: Vec<String>| {
        let mut origem = fichas.origens.get(&id).copied().unwrap_or_default().texto();
        if let Some((tem, com_todos, precisa)) = guardados.as_ref().and_then(|guardados| guardados.alcance(id)) {
            if com_todos >= precisa {
                origem = "Já dá para recrutar com o que está na sua bolsa.".into();
            } else if tem > 0 {
                origem += &format!(" Você tem {tem} de {precisa} fragmentos.");
            }
        }
        Alvo { nome: nome(id), retrato: retrato(id), ganho, motivo, time, origem }
    };

    com_eles.retain(|(_, ganho, _)| *ganho >= VALE_BUSCAR);
    com_eles.sort_by(|a, b| b.1.total_cmp(&a.1).then(usam(b.0).cmp(&usam(a.0))).then(a.0.cmp(&b.0)));
    let alvos: Vec<Alvo> = com_eles.iter().take(ALVOS).map(|(id, ganho, time)| {
        let motivo = match usam(*id) {
            0 => "Forte em outros servidores, sem uso no seu ranking.".to_owned(),
            1 => "Em 1 time do ranking.".to_owned(),
            quantos => format!("Em {quantos} times do ranking."),
        };
        alvo(*id, format!("+{}%", decimal(*ganho)), motivo, busca.nomes(time))
    }).collect();
    let mut sobre = if alvos.is_empty() {
        "Nenhum ninja que falta a você melhoraria a sua comp. Evolua os que já tem.".to_owned()
    } else {
        "O número é quantas lutas a mais venceria em cada 100, no lugar de um da sua comp.".to_owned()
    };
    // Quem o topo mais usa e a conta não escolheu: o jogador decide sabendo dos dois.
    if let Some(id) = do_topo.first().filter(|id| usam(**id) >= MUITO_USADO && com_eles.iter().take(ALVOS).all(|(outro, ..)| outro != *id)) {
        sobre += &format!(" O mais usado que falta a você é {} ({} de {} times), mas a conta não o pôs entre os primeiros.", nome(*id), usam(*id), ranking.len());
    }
    let mut listas = vec![Lista { titulo: "Para o PvP", sobre, alvos }];
    let emprestados = emprestar(&mut todos());
    let no_dano = |aba: Aba| {
        let pronta = preparar(fichas, igual(ninjas.clone()), &emprestados, aba, desistiu);
        pronta.map_or_else(|_| Vec::new(), |(busca, _)| busca.mais_dano(desistiu))
    };
    let ilusoes = [("Na de Perseguição.", Aba::Forca), ("Na de Esotérica.", Aba::Coracao), ("Na de Ataque Básico.", Aba::Vontade)];
    listas.push(lista_de_dano("Para a Ilusão", &ilusoes.map(|(modo, aba)| (modo, no_dano(aba))), &alvo));
    listas.push(lista_de_dano("Para o PvE (chefes)", &[("Contra um chefe só, como a Raposa.", no_dano(Aba::Raposa))], &alvo));

    let mut principais = Vec::new();
    for classe in PRINCIPAIS {
        if desistiu() {
            break;
        }
        let atual = Some(classe) == minha_classe;
        let vence = if atual {
            Some(vence_hoje)
        } else {
            let mut ninjas = ninjas.clone();
            // O visual do jogador não muda a classe.
            ninjas.iter_mut().filter(|ninja| principal(ninja.id).is_some()).for_each(|ninja| ninja.id = classe);
            preparar(fichas, igual(ninjas), &[], Aba::Evoluir, desistiu).ok().and_then(|(mut busca, _)| {
                busca.adversarios.as_mut()?.vantagem = vantagem;
                Some(busca.com_estes(&tres, desistiu)?.1)
            })
        };
        let Some(vence) = vence else {
            continue;
        };
        let nome = nome_limpo(&nome(classe));
        let usam = ranking.iter().filter(|time| time.principal.is_some_and(|(outra, _)| outra == classe)).count();
        principais.push(Principal { nome, retrato: retrato(classe), atual, usam, vence });
    }
    principais.sort_by(|a, b| b.vence.total_cmp(&a.vence));
    let sobre_o_principal = conselho(&principais, ranking.len());
    let outra = !conta.formacao.is_empty() && !conta.formacao.iter().all(|id| tres.contains(id));
    let formacao = outra.then(|| busca.com_estes(&conta.formacao, desistiu)).flatten();
    let formacao = formacao.map(|(time, vence)| Formacao { time: busca.nomes(&time), vence });
    let evolucao = Evolucao { time_de_hoje: busca.nomes(&base), times, formacao, listas, resgates, sobre_os_resgates, invocacoes, sobre_as_invocacoes, principais, sobre_o_principal };
    let aviso = "Compara todos no mesmo nível e sem equipamentos, em lutas simuladas. É uma estimativa: a fórmula de dano fica no servidor.";
    Ok(Montagem { titulo: "Evoluir (que ninjas buscar e qual personagem usar)", aviso: Some(aviso.into()), sugestoes: Vec::new(), evolucao: Some(evolucao), padrao: None })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn principal(nome: &str, atual: bool, usam: usize, vence: f64) -> Principal {
        Principal { nome: nome.into(), retrato: String::new(), atual, usam, vence }
    }

    #[test]
    fn so_manda_trocar_quando_o_ranking_concorda() {
        let montar = |usam_o_rubro| {
            conselho(&[principal("Rubro", false, usam_o_rubro, 63.4), principal("Azul", true, 7, 50.0), principal("Terra", false, 12, 20.0)], 50)
        };
        let discorda = montar(6);
        assert!(discorda.starts_with("Fique com o seu por enquanto: a conta prefere Rubro"), "{discorda}");
        assert!(discorda.contains("O mais usado é Terra (12 de 50)"), "{discorda}");
        assert!(montar(9).starts_with("Vale testar Rubro: com os mesmos ninjas, venceria 13,4"));
        let igual = conselho(&[principal("Rubro", false, 9, 52.0), principal("Azul", true, 7, 50.0)], 50);
        assert!(igual.starts_with("Fique com o seu: com a comp"), "{igual}");
    }

    #[test]
    fn na_ilusao_cada_ninja_aparece_onde_ajuda_mais() {
        let alvo = |id: u32, ganho: String, motivo: String, time: Vec<String>| Alvo { nome: id.to_string(), retrato: String::new(), ganho, motivo, time, origem: String::new() };
        let modos = [("a", vec![(1, 10.0, vec![]), (2, 1.0, vec![])]), ("b", vec![(1, 25.4, vec![]), (3, 12.0, vec![])])];
        let achados: Vec<_> = lista_de_dano("", &modos, alvo).alvos.into_iter().map(|alvo| (alvo.nome, alvo.ganho, alvo.motivo)).collect();
        assert_eq!(achados, [("1", "+25%", "b"), ("3", "+12%", "b")].map(|(a, b, c)| (a.to_owned(), b.to_owned(), c.to_owned())));
    }
}
