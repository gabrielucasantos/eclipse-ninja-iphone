//! A aba Evoluir: que ninjas do topo do ranking buscar, e se outro personagem principal aproveitaria melhor os
//! ninjas do jogador. Todos são comparados com o mesmo cuidado (mesmo nível, sem runas nem equipamentos), para um
//! ninja novo não perder só por ainda não ter sido evoluído. Só aconselha: não troca nem compra nada.

use super::pacotes::{Escolha, Guardados};
use super::*;

/// Quantos ninjas mostrar.
const ALVOS: usize = 6;
/// Quantas lutas a mais um ninja ou um principal precisa render para valer a pena.
const VALE_BUSCAR: f64 = 0.3;
const VALE_TROCAR: f64 = 1.0;
/// Em quantos times um ninja que falta aparece para valer o aviso, mesmo sem ganho na conta.
const MUITO_USADO: usize = 3;
/// Daqui para cima quase não sobra luta para um ninja novo ganhar.
const QUASE_TODAS: f64 = 0.9;
/// Quantos ninjas dos pacotes testar, dos mais fortes no PvP, e quantas linhas mostrar.
const DOS_PACOTES: usize = 24;
const LINHAS_DE_PACOTES: usize = 8;
/// Os cinco personagens principais.
const PRINCIPAIS: [u32; 5] = [10_000_101, 10_000_201, 10_000_301, 10_000_401, 10_000_501];

/// Onde o jogo diz como conseguir alguns ninjas: o álbum, e a loja de ninjas.
pub const ALBUM: &str = "config/ninja/ninjacollectninjacfg.xml";
pub const LOJA: &str = "config/ninjastore/ninjahirestorecfg.xml";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Evolucao {
    /// Quantas lutas o melhor time com os ninjas de hoje venceria, e de quantas.
    pub hoje: f64,
    pub lutas: usize,
    pub time_de_hoje: Vec<String>,
    /// Os ninjas que o jogador tem montados no jogo. Nada se o jogo não disse quais são os três.
    pub formacao: Option<Formacao>,
    /// Do que mais ajuda ao que menos ajuda.
    pub alvos: Vec<Alvo>,
    pub sobre_os_alvos: String,
    /// O que pegar nos pacotes de escolha da bolsa, na ordem.
    pub resgates: Vec<Resgate>,
    pub sobre_os_resgates: String,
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
pub struct Resgate {
    /// O ninja a escolher.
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
    /// Em quantos times do ranking está.
    pub usam: usize,
    /// Quantas lutas o time com ele venceria a mais.
    pub ganho: f64,
    pub time: Vec<String>,
    pub origem: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Principal {
    pub nome: String,
    pub retrato: String,
    pub atual: bool,
    pub usam: usize,
    /// Com os ninjas da formação de hoje, trocando só o personagem.
    pub na_formacao: Option<f64>,
    /// Se o melhor time dele tem os mesmos ninjas da formação de hoje.
    pub mesma_formacao: bool,
    /// Com o melhor time que os ninjas do jogador montam para ele.
    pub vence: f64,
    pub time: Vec<String>,
}

impl Evolucao {
    pub fn imagens(&self) -> impl Iterator<Item = &str> {
        let resgates = self.resgates.iter().map(|resgate| &*resgate.retrato);
        resgates.chain(self.alvos.iter().map(|alvo| &*alvo.retrato)).chain(self.principais.iter().map(|principal| &*principal.retrato))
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
            let esperadas = adversarios.enfrentar(&self.lado(&time)).esperadas();
            if melhor.as_ref().is_none_or(|(_, maior)| esperadas > *maior) {
                *melhor = Some((time.clone(), esperadas));
            }
            let vizinhos = self.vizinhos(&time).into_iter().filter(&serve).map(|novo| (self.nota(&novo), novo));
            match vizinhos.max_by(|a, b| a.0.total_cmp(&b.0)) {
                Some((maior, novo)) if maior > nota => (time, nota) = (novo, maior),
                _ => return,
            }
        }
    }

    /// Os três ninjas da formação com este principal, na melhor ordem e com os melhores talentos para ele.
    fn na_formacao(&self, ninjas: &[u32], desistiu: &(dyn Fn() -> bool + Sync)) -> Option<(Time, f64)> {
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

    /// O melhor time com os ninjas do jogador e quanto a formação de hoje venceria, que também concorre.
    fn com_a_formacao(&self, formacao: &[u32], desistiu: &(dyn Fn() -> bool + Sync)) -> Option<((Time, f64), Option<(Time, f64)>)> {
        let dele = self.na_formacao(formacao, desistiu);
        let achados = self.vencedores(1, desistiu).into_iter().next().into_iter().chain(dele.clone());
        let melhor = achados.max_by(|a, b| a.1.total_cmp(&b.1))?;
        // Com os mesmos ninjas é a mesma formação: a folha não pode dar dois números a ela.
        let mesma = |dele: &(Time, f64)| dele.0.ordem.iter().all(|quem| melhor.0.ordem.contains(quem));
        let dele = dele.map(|dele| if mesma(&dele) { melhor.clone() } else { dele });
        Some((melhor, dele))
    }

    /// O melhor time que tem `quem`, um ninja emprestado, partindo de um time bom sem ele.
    fn com_ele(&self, quem: usize, base: &Time, desistiu: &(dyn Fn() -> bool + Sync)) -> Option<(Time, f64)> {
        let mut melhor = None;
        for posicao in 0..TAMANHO_DO_TIME {
            let mut time = base.clone();
            if desistiu() || time.ordem[posicao] == self.principal {
                continue;
            }
            time.ordem[posicao] = quem;
            if !self.permitido(&time) {
                continue;
            }
            // Os outros se ajeitam em volta dele.
            self.subir(time, |novo| novo.ordem.contains(&quem), &mut melhor);
        }
        melhor
    }
}

/// Trocar de personagem só quando a conta e o ranking concordam: a conta mede mal proteção e reforço do time, e
/// dá o pior lugar a quem vive disso, mesmo quando é o mais usado do topo. Os principais vêm do melhor ao pior.
fn conselho(principais: &[Principal], times: usize) -> String {
    let (Some(melhor), Some(atual)) = (principais.first(), principais.iter().find(|principal| principal.atual)) else {
        return String::new();
    };
    let ganho = melhor.vence - atual.vence;
    // O que se ganha sem trocar de personagem, só com outros ninjas dos que ele já tem.
    let remontando = atual.na_formacao.map(|hoje| atual.vence - hoje).filter(|ganho| *ganho >= VALE_TROCAR);
    let remontando = remontando.map(|ganho| format!(" Com o seu mesmo, trocar os ninjas da formação já renderia {} lutas a mais.", decimal(ganho)));
    let mut texto = if ganho < VALE_TROCAR {
        "Fique com o seu: nenhum outro venceria ao menos uma luta a mais com os ninjas que você tem.".to_owned()
    } else if melhor.usam >= atual.usam {
        let quanto = match (atual.na_formacao, melhor.na_formacao) {
            (Some(hoje), Some(trocando)) => {
                let trocando = trocando - hoje;
                let so_ele = if melhor.mesma_formacao {
                    "só trocando o personagem".into()
                } else if trocando >= VALE_TROCAR {
                    format!("só de trocar o personagem, {} a mais", decimal(trocando))
                } else {
                    "mas trocando também os ninjas: na sua formação de hoje não compensa".into()
                };
                format!("venceria {} lutas a mais que a sua formação de hoje ({so_ele})", decimal(melhor.vence - hoje))
            }
            _ => format!("venceria {} lutas a mais com os ninjas que você já tem", decimal(ganho)),
        };
        format!(
            "Vale testar {}: {quanto}. O jogo deixa trocar de graça quando acaba o tempo de espera, em Transfer Role. É uma estimativa: o jogo não publica como a defesa corta o dano, e isso muda a ordem entre os principais.",
            melhor.nome
        )
    } else {
        format!(
            "Fique com o seu por enquanto: a conta prefere {}, mas o ranking usa mais o seu ({} times contra {}).",
            melhor.nome, atual.usam, melhor.usam
        )
    };
    texto += &remontando.unwrap_or_default();
    let mais_usado = principais.iter().max_by_key(|principal| principal.usam);
    if let Some(outro) = mais_usado.filter(|outro| outro.usam > atual.usam && outro.nome != melhor.nome) {
        texto += &format!(
            " O mais usado é {} ({} de {times}), que a conta pode subestimar: o jogo não publica como a defesa corta o dano.",
            outro.nome, outro.usam
        );
    }
    texto
}

/// O que pegar nos pacotes da bolsa. `ganhos` tem os ninjas testados que o jogador não tem.
/// Primeiro o plano, que gasta cada pacote uma vez; depois as outras opções dos mesmos pacotes, da melhor à pior.
fn resgatar(fichas: &Fichas, guardados: &Guardados, ganhos: &HashMap<u32, f64>) -> (Vec<Resgate>, String) {
    if guardados.pacotes() == 0 {
        return (Vec::new(), "Você não tem pacotes de escolher ninja na bolsa.".into());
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
        let onde = match escolha.quantos {
            1 => escolha.pacote.clone(),
            quantos => format!("{} ({quantos} unidades)", escolha.pacote),
        };
        let como = match (no_plano, plano.is_empty()) {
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
    let linhas = plano.iter().map(|escolha| linha(escolha, true)).chain(outras.iter().map(|escolha| linha(escolha, false)));
    let resgates: Vec<Resgate> = linhas.take(LINHAS_DE_PACOTES).collect();

    let mut sobre = if resgates.is_empty() {
        format!("Pacotes de escolher ninja na bolsa: {}. Você já tem ou já pode recrutar os ninjas deles que testei: use nos fragmentos de quem joga na sua formação.", guardados.pacotes())
    } else if plano.is_empty() {
        "Nenhum ninja novo dos seus pacotes melhoraria o seu time: vale mais usar nos fragmentos de quem já joga nele. Estas são as opções, da melhor para a pior.".to_owned()
    } else if resgates.iter().any(|resgate| resgate.recruta) {
        "Comece pelo primeiro: com os pacotes da sua bolsa já dá para recrutar.".to_owned()
    } else {
        "Nenhum pacote fecha um ninja novo ainda: guarde os que não vencem. Se for abrir, comece pelo primeiro.".to_owned()
    };
    if sobram > 0 && !plano.is_empty() {
        sobre += &format!(" Outros pacotes ({sobram}) não têm ninja novo que ajude: use nos fragmentos de quem já joga na sua formação.");
    }
    (resgates, sobre + " Pacotes de sorteio ficam de fora.")
}

pub(super) fn montar(fichas: &Fichas, conta: Conta, desistiu: &(dyn Fn() -> bool + Sync)) -> Result<Montagem, String> {
    const SEM_RANKING: &str = "Não deu para ver os times do ranking, e sem eles não há com o que comparar.";
    let tente = if conta.em_luta { DEPOIS_DA_LUTA } else { DE_NOVO };
    let ranking = conta.ranking.clone().filter(|times| !times.is_empty()).ok_or_else(|| format!("{SEM_RANKING} {tente}"))?;
    let meu = conta.ninjas.iter().find(|ninja| principal(ninja.id).is_some());
    let meu = meu.ok_or_else(|| format!("O jogo ainda não mandou seu personagem. {tente}"))?;
    let (nivel, minha_classe) = (meu.nivel, principal(meu.id));
    let ninjas: Vec<Ninja> = conta.ninjas.iter().map(|ninja| sem_cuidados(ninja, nivel)).collect();

    // Os do topo que o jogador não tem, dos mais usados aos menos.
    let mut faltam: Vec<(u32, usize)> = Vec::new();
    for id in ranking.iter().flat_map(|time| time.ninjas.iter().map(|(id, _)| *id)) {
        if ninjas.iter().all(|ninja| ninja.id != id) && faltam.iter().all(|(outro, _)| *outro != id) {
            faltam.push((id, ranking.iter().filter(|time| time.tem(id)).count()));
        }
    }
    faltam.sort_by_key(|(_, usam)| std::cmp::Reverse(*usam));
    let guardados = fichas.pacotes.as_ref().zip(conta.bolsa.as_ref()).map(|(catalogo, bolsa)| Guardados::novos(catalogo, bolsa));
    // Os dos pacotes que o ranking não usa também são testados.
    let mut dos_pacotes = guardados.as_ref().map_or_else(Vec::new, Guardados::ninjas);
    dos_pacotes.retain(|id| ninjas.iter().all(|ninja| ninja.id != *id) && faltam.iter().all(|(outro, _)| outro != id));
    let forca = |id: &u32| meta::META.forca_de(*id);
    dos_pacotes.sort_by(|a, b| forca(b).total_cmp(&forca(a)));
    let testados = faltam.iter().map(|(id, _)| *id).chain(dos_pacotes.into_iter().take(DOS_PACOTES));
    let emprestados: Vec<Ninja> = testados.map(|id| Ninja { id, nivel, ..Ninja::default() }).collect();

    // As táticas e a ajuda ninja somam pontos na escala de um ninja evoluído: aqui pesariam demais.
    let igual = |ninjas: Vec<Ninja>| Conta { ninjas, ranking: Some(ranking.clone()), ..Conta::default() };
    let (busca, _) = preparar(fichas, igual(ninjas.clone()), &emprestados, Aba::Evoluir, desistiu)?;
    let lutas = busca.adversarios.as_ref().map(duelo::Adversarios::quantos).ok_or_else(|| format!("{SEM_RANKING} {tente}"))?;
    let ((base, vence_hoje), na_formacao) = busca.com_a_formacao(&conta.formacao, desistiu).ok_or(NENHUM_TIME)?;

    let quantos = busca.unidades.len();
    let testes: Vec<usize> = (busca.disponiveis..quantos).collect();
    let parte = testes.len().div_ceil(LINHAS_DE_EXECUCAO).max(1);
    let com_eles: Vec<(usize, Time, f64)> = std::thread::scope(|escopo| {
        let (busca, base) = (&busca, &base);
        let testar = move |quais: &[usize]| {
            let achados = quais.iter().filter_map(|&quem| busca.com_ele(quem, base, desistiu).map(|(time, vence)| (quem, time, vence)));
            achados.collect::<Vec<_>>()
        };
        let partes: Vec<_> = testes.chunks(parte).map(|quais| escopo.spawn(move || testar(quais))).collect();
        partes.into_iter().flat_map(|parte| parte.join().unwrap()).collect()
    });
    let ganhos: HashMap<u32, f64> = com_eles.iter().map(|(quem, _, vence)| (busca.unidades[*quem].id, vence - vence_hoje)).collect();
    let (resgates, sobre_os_resgates) = match &guardados {
        Some(guardados) => resgatar(fichas, guardados, &ganhos),
        None => (Vec::new(), format!("O jogo não mandou a sua bolsa. {tente}")),
    };
    let do_topo = |quem: usize| faltam.iter().any(|(id, _)| *id == busca.unidades[quem].id);
    let mut alvos: Vec<Alvo> = com_eles
        .into_iter()
        .filter(|(quem, _, vence)| do_topo(*quem) && vence - vence_hoje >= VALE_BUSCAR)
        .map(|(quem, time, vence)| {
            let id = busca.unidades[quem].id;
            Alvo {
                nome: busca.unidades[quem].nome.to_owned(),
                retrato: retrato(id),
                usam: faltam.iter().find(|(outro, _)| *outro == id).map_or(0, |(_, usam)| *usam),
                ganho: vence - vence_hoje,
                time: busca.nomes(&time),
                origem: {
                    let origem = fichas.origens.get(&id).copied().unwrap_or_default().texto();
                    let tem = guardados.as_ref().and_then(|guardados| guardados.alcance(id)).filter(|(tem, ..)| *tem > 0);
                    origem + &tem.map_or_else(String::new, |(tem, _, precisa)| format!(" Você tem {tem} de {precisa} fragmentos."))
                },
            }
        })
        .collect();
    alvos.sort_by(|a, b| b.ganho.total_cmp(&a.ganho).then(b.usam.cmp(&a.usam)));
    alvos.truncate(ALVOS);
    let mut sobre_os_alvos = match (faltam.len(), alvos.len()) {
        (0, _) => "Você já tem todos os ninjas que os times do ranking usam.".into(),
        (_, 0) if vence_hoje >= QUASE_TODAS * lutas as f64 => {
            "O seu melhor time já venceria quase todos os do ranking em força igual: falta força, não ninja. Evolua os que já tem.".into()
        }
        (quantos, 0) => format!("Nenhum dos {quantos} ninjas do topo que faltam a você melhoraria o seu time. Evolua os que já tem."),
        (quantos, _) => format!("Testei no seu time os {quantos} ninjas do topo que você não tem. Comece pelo primeiro."),
    };
    // Quem o topo mais usa e a conta não escolheu: o jogador decide sabendo dos dois.
    if let Some((id, usam)) = faltam.first().filter(|(_, usam)| *usam >= MUITO_USADO)
        && let Some(nome) = fichas.ninjas.get(id).map(|ficha| ficha.nome.clone())
        && alvos.iter().all(|alvo| alvo.nome != nome)
    {
        sobre_os_alvos += &format!(" O mais usado que falta a você é {nome} ({usam} de {} times), mas a conta não viu ganho nele no seu time.", ranking.len());
    }

    let mut principais = Vec::new();
    for classe in PRINCIPAIS {
        if desistiu() {
            break;
        }
        let atual = Some(classe) == minha_classe;
        let mut ninjas = ninjas.clone();
        // O visual do jogador não muda a classe.
        ninjas.iter_mut().filter(|ninja| principal(ninja.id).is_some()).for_each(|ninja| ninja.id = classe);
        let achado = if atual {
            Some((busca.nomes(&base), (base.clone(), vence_hoje), na_formacao.clone()))
        } else {
            let outra = preparar(fichas, igual(ninjas), &[], Aba::Evoluir, desistiu);
            outra.ok().and_then(|(busca, _)| {
                let (melhor, na_formacao) = busca.com_a_formacao(&conta.formacao, desistiu)?;
                Some((busca.nomes(&melhor.0), melhor, na_formacao))
            })
        };
        let Some((time, melhor, na_formacao)) = achado else {
            continue;
        };
        let mesma_formacao = na_formacao.as_ref() == Some(&melhor);
        let (vence, na_formacao) = (melhor.1, na_formacao.map(|(_, vence)| vence));
        let nome = fichas.ninjas.get(&classe).map_or_else(String::new, |ficha| nome_limpo(&ficha.nome));
        let usam = ranking.iter().filter(|time| time.principal.is_some_and(|(outra, _)| outra == classe)).count();
        principais.push(Principal { nome, retrato: retrato(classe), atual, usam, na_formacao, mesma_formacao, vence, time });
    }
    principais.sort_by(|a, b| b.vence.total_cmp(&a.vence));
    let sobre_o_principal = conselho(&principais, ranking.len());
    let formacao = na_formacao.map(|(time, vence)| Formacao { time: busca.nomes(&time), vence });
    let evolucao = Evolucao { hoje: vence_hoje, lutas, time_de_hoje: busca.nomes(&base), formacao, alvos, sobre_os_alvos, resgates, sobre_os_resgates, principais, sobre_o_principal };
    let aviso = "Compara todos no mesmo nível e sem equipamentos, em lutas simuladas contra os times do ranking. É uma estimativa: a fórmula de dano fica no servidor.";
    Ok(Montagem { titulo: "Evoluir (que ninjas buscar e qual personagem usar)", aviso: Some(aviso.into()), sugestoes: Vec::new(), evolucao: Some(evolucao), padrao: None })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn principal(nome: &str, atual: bool, usam: usize, vence: f64) -> Principal {
        Principal { nome: nome.into(), retrato: String::new(), atual, usam, na_formacao: None, mesma_formacao: false, vence, time: Vec::new() }
    }

    #[test]
    fn so_manda_trocar_quando_o_ranking_concorda() {
        let [rubro, azul, terra] = [("Rubro", 6, 22.7), ("Azul", 7, 16.3), ("Terra", 12, 5.2)];
        let montar = |usam_o_rubro| {
            conselho(&[principal(rubro.0, false, usam_o_rubro, rubro.2), principal(azul.0, true, azul.1, azul.2), principal(terra.0, false, terra.1, terra.2)], 25)
        };
        let discorda = montar(rubro.1);
        assert!(discorda.starts_with("Fique com o seu por enquanto: a conta prefere Rubro"), "{discorda}");
        assert!(discorda.contains("O mais usado é Terra (12 de 25)"), "{discorda}");
        assert!(montar(9).starts_with("Vale testar Rubro: venceria 6,4"));
        let igual = conselho(&[principal("Rubro", false, 9, 16.5), principal("Azul", true, 7, 16.3)], 25);
        assert!(igual.starts_with("Fique com o seu: nenhum outro"), "{igual}");
    }

    #[test]
    fn compara_com_a_formacao_de_hoje() {
        let com = |principal: Principal, na_formacao| Principal { na_formacao: Some(na_formacao), ..principal };
        let rubro = |na_formacao| com(principal("Rubro", false, 9, 18.0), na_formacao);
        let azul = com(principal("Azul", true, 7, 15.0), 11.0);
        let trocar = conselho(&[rubro(14.0), azul.clone()], 25);
        assert!(trocar.starts_with("Vale testar Rubro: venceria 7,0 lutas a mais que a sua formação de hoje (só de trocar o personagem, 3,0 a mais)"), "{trocar}");
        assert!(trocar.contains("trocar os ninjas da formação já renderia 4,0 lutas a mais"), "{trocar}");
        let so_ele = Principal { mesma_formacao: true, ..rubro(18.0) };
        assert!(conselho(&[so_ele, azul.clone()], 25).contains("que a sua formação de hoje (só trocando o personagem)."));
        assert!(conselho(&[rubro(11.2), azul], 25).contains("na sua formação de hoje não compensa"));
    }
}
