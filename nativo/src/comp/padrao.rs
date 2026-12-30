//! A folha "Padrão do ranking": quem os times do topo usam, em que casa e em que ordem agem, e o que disso o
//! jogador tem. Só conta o que está no ranking: não simula nada.

use super::*;

/// Quantos ninjas e quantos trios mostrar.
const NINJAS: usize = 12;
const TRIOS: usize = 5;
/// Até que posição um time conta como dos melhores.
const MELHORES: u32 = 10;
/// Com menos times que isto, não há meta.
const AMOSTRA: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Padrao {
    pub times: usize,
    /// Dos que mais contam aos que menos contam; o time de cima do ranking conta mais.
    pub ninjas: Vec<Usado>,
    /// Quem age em cada uma das quatro vezes, e em que coluna fica.
    pub vezes: Vec<Vez>,
    pub trios: Vec<Trio>,
    /// As classes dos personagens principais, da mais usada à menos.
    pub principais: String,
    /// O time do ranking a copiar, com os ninjas que o jogador tem. Vazio se ele não tem nenhum dos trios.
    pub modelo: Vec<Membro>,
    pub sobre_o_modelo: String,
    pub sobre: String,
    /// As metas de atributos que saem dos times do ranking, e onde o jogador está. Vazio com poucos times.
    pub stack: Vec<Vez>,
    /// Só na aba Stack: o que focar.
    pub alocar: Option<alocar::Plano>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Usado {
    pub nome: String,
    pub retrato: String,
    pub tem: bool,
    pub times: usize,
    /// Quantos deles estão entre os dez primeiros.
    pub no_topo: usize,
    pub onde: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Vez {
    pub quem: String,
    pub onde: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Trio {
    pub ninjas: Vec<String>,
    pub times: usize,
    pub no_topo: usize,
    /// Os que o jogador não tem.
    pub faltam: Vec<String>,
}

impl Padrao {
    pub fn imagens(&self) -> impl Iterator<Item = &str> {
        let do_plano = self.alocar.iter().flat_map(alocar::Plano::imagens);
        self.ninjas.iter().map(|ninja| &*ninja.retrato).chain(self.modelo.iter().map(|membro| &*membro.retrato)).chain(do_plano)
    }
}

/// Quantas vezes cada coisa apareceu, na ordem em que apareceu primeiro.
struct Contagem<T>(Vec<(T, usize)>);

impl<T: PartialEq> Contagem<T> {
    fn nova(todas: impl IntoIterator<Item = (T, usize)>) -> Self {
        let mut conta = Vec::<(T, usize)>::new();
        for (coisa, peso) in todas {
            match conta.iter_mut().find(|(outra, _)| *outra == coisa) {
                Some((_, vezes)) => *vezes += peso,
                None => conta.push((coisa, peso)),
            }
        }
        conta.sort_by_key(|(_, vezes)| std::cmp::Reverse(*vezes));
        Self(conta)
    }
}

fn nome_da_casa(casa: usize) -> String {
    format!("{} {}", ["atrás", "no meio", "na frente"][casa % 3], ["em cima", "no centro", "embaixo"][casa / 3])
}

/// Um time com as quatro casas, na ordem de ação. O principal vai pela classe.
pub(super) struct Visto<'a> {
    pub time: &'a TimeDoRanking,
    pub ordem: Vec<(u32, usize)>,
}

impl<'a> Visto<'a> {
    pub fn novo(time: &'a TimeDoRanking) -> Option<Self> {
        let membros = time.ninjas.iter().copied().chain(time.principal);
        let mut ordem = membros.map(|(id, casa)| Some((id, casa.filter(|casa| *casa < ORDEM_DAS_CASAS.len())?))).collect::<Option<Vec<_>>>()?;
        ordem.sort_by_key(|(_, casa)| vez_da_casa(*casa));
        (ordem.len() == TAMANHO_DO_TIME && time.principal.is_some()).then_some(Self { time, ordem })
    }

    fn no_topo(&self) -> bool {
        no_topo(self.time)
    }
}

fn no_topo(time: &TimeDoRanking) -> bool {
    (1..=MELHORES).contains(&time.posicao)
}

fn trio(time: &TimeDoRanking) -> Vec<u32> {
    let mut ids: Vec<u32> = time.ninjas.iter().map(|(id, _)| *id).collect();
    ids.sort_unstable();
    ids
}

/// Os trios do ranking, do que mais conta ao que menos conta.
fn trios_do(ranking: &[TimeDoRanking]) -> Contagem<Vec<u32>> {
    Contagem::nova(ranking.iter().filter(|time| time.ninjas.len() == TAMANHO_DO_TIME - 1).map(|time| (trio(time), time.peso())))
}

/// Os que o jogador já pode montar, de onde a aba PvP parte: primeiro os dos times com o principal dele, do mais bem
/// colocado ao último; depois os de qualquer principal, do que mais conta ao que menos conta.
pub(super) fn trios_dele(ranking: &[TimeDoRanking], ninjas: &[Ninja]) -> [Vec<Tres>; 2] {
    let tem = |id: &u32| ninjas.iter().any(|ninja| ninja.id == *id);
    let pode = |ids: Vec<u32>| Tres::try_from(ids).ok().filter(|ids| ids.iter().all(tem));
    let classe = ninjas.iter().find_map(|ninja| principal(ninja.id));
    let mut iguais: Vec<&TimeDoRanking> = ranking.iter().filter(|time| time.principal.is_some_and(|(outra, _)| Some(outra) == classe)).collect();
    // Quem veio só do ranking geral está sem posição, e fica por último.
    iguais.sort_by_key(|time| (time.posicao == 0, time.posicao));
    let mut do_principal: Vec<Tres> = Vec::new();
    for ids in iguais.into_iter().filter_map(|time| pode(trio(time))) {
        if !do_principal.contains(&ids) {
            do_principal.push(ids);
        }
    }
    [do_principal, trios_do(ranking).0.into_iter().filter_map(|(ids, _)| pode(ids)).collect()]
}

/// De quem a comp do PvP saiu; vazio se não é a de nenhum time do ranking.
pub(super) fn de_quem(ranking: &[TimeDoRanking], [do_principal, todos]: &[Vec<Tres>; 2], time: Tres, classe: Option<u32>) -> String {
    let igual = do_principal.contains(&time);
    if !igual && !todos.contains(&time) {
        return String::new();
    }
    let dele = |outro: &&TimeDoRanking| trio(outro) == time && (!igual || outro.principal.map(|(outra, _)| outra) == classe);
    let posicao = ranking.iter().filter(dele).map(|outro| outro.posicao).filter(|posicao| *posicao > 0).min();
    let quem = posicao.map_or_else(|| "um time do ranking".to_owned(), |posicao| format!("o {posicao}º do ranking"));
    if igual {
        format!("Mesmos ninjas que {quem}, que usa o seu principal.")
    } else if do_principal.is_empty() {
        format!("Você não tem os três ninjas de nenhum time do ranking com o seu principal. Estes são os que {quem} usa, com outro.")
    } else {
        format!("Os times com o seu principal perderam demais nas suas lutas. Estes são os ninjas que {quem} usa, com outro.")
    }
}

/// Interpola entre os vizinhos; `valores` em ordem e não vazio.
pub(super) fn percentil(valores: &[f64], parte: f64) -> f64 {
    let posto = parte * (valores.len() - 1) as f64;
    let (baixo, alto) = (valores[posto.floor() as usize], valores[posto.ceil() as usize]);
    baixo + (alto - baixo) * posto.fract()
}

/// Os percentis 50, 75 e 90.
fn metas(mut valores: Vec<f64>) -> Option<[f64; 3]> {
    if valores.len() < AMOSTRA {
        return None;
    }
    valores.sort_by(f64::total_cmp);
    Some([0.5, 0.75, 0.9].map(|parte| percentil(&valores, parte)))
}

fn tres_metas([media, bom, agressivo]: [f64; 3]) -> String {
    format!("{media:.0} / {bom:.0} / {agressivo:.0}")
}

const ATRIBUTOS: [(&str, fn(&Ninja) -> Option<f64>); 5] = [
    ("1º ataque", |n| n.iniciativa),
    ("ataque", |n| n.ataque),
    ("ninjutsu", |n| n.ninjutsu),
    ("defesa", |n| n.defesa),
    ("resistência", |n| n.resistencia),
];
/// Com quantos times do ranking usando o mesmo ninja a comparação é só com ele.
const COM_O_MESMO: usize = 3;

fn ficha_de<'a>(visto: &Visto<'a>, id: u32) -> Option<&'a Ninja> {
    visto.time.fichas.iter().find(|ninja| ninja.id == id || principal(ninja.id) == Some(id))
}

/// O que falta a cada ninja do jogador para chegar onde 75% do ranking está, do que mais falta ao que menos falta.
fn upar(vistos: &[Visto], meu: &[(String, &Ninja)]) -> Vec<Vez> {
    let mut linhas: Vec<(f64, Vez)> = meu.iter().filter_map(|(quem, ninja)| {
        let id = principal(ninja.id).unwrap_or(ninja.id);
        let mesmos: Vec<&Ninja> = vistos.iter().filter(|visto| visto.ordem.iter().any(|(outro, _)| *outro == id)).filter_map(|visto| ficha_de(visto, id)).collect();
        let so_ele = mesmos.len() >= COM_O_MESMO;
        let base = if so_ele { mesmos } else { vistos.iter().flat_map(|visto| visto.ordem.iter().filter_map(|(id, _)| ficha_de(visto, *id))).collect() };
        let mut comparou = false;
        let mut faltas: Vec<(f64, String)> = ATRIBUTOS.iter().filter_map(|(nome, qual)| {
            let meu = qual(ninja)?;
            let mut valores: Vec<f64> = base.iter().filter_map(|outro| qual(outro)).collect();
            if valores.len() < COM_O_MESMO {
                return None;
            }
            comparou = true;
            valores.sort_by(f64::total_cmp);
            let alvo = percentil(&valores, 0.75);
            let parte = (alvo - meu) / alvo;
            (alvo > meu).then(|| (parte, format!("{nome} +{:.0} ({:.0}%)", alvo - meu, 100.0 * parte)))
        }).collect();
        if !comparou {
            return None;
        }
        faltas.sort_by(|a, b| b.0.total_cmp(&a.0));
        let maior = faltas.first().map_or(0.0, |(parte, _)| *parte);
        let contra = if so_ele { "contra o mesmo ninja no ranking" } else { "contra todos os ninjas do ranking, poucos usam este" };
        let falta = faltas.iter().map(|(_, texto)| texto.as_str()).collect::<Vec<_>>().join(", ");
        let onde = if falta.is_empty() { format!("Já está na meta, {contra}.") } else { format!("Falta {falta}, {contra}.") };
        Some((maior, Vez { quem: format!("Upar: {quem}"), onde }))
    }).collect();
    linhas.sort_by(|a, b| b.0.total_cmp(&a.0));
    linhas.into_iter().map(|(_, linha)| linha).collect()
}

/// A soma do 1º ataque do time, o que upar e os atributos de quem age em cada vez. `meu` são os quatro do jogador.
// shortcut: se o jogador está no ranking, o time dele entra na conta; tirar quando der para saber qual é.
fn stack(vistos: &[Visto], meu: &[(String, &Ninja)]) -> Vec<Vez> {
    let ficha = |visto: &Visto, vez: usize| ficha_de(visto, visto.ordem[vez].0).cloned();
    let mut somas: Vec<f64> = vistos.iter().filter_map(|visto| (0..TAMANHO_DO_TIME).map(|vez| ficha(visto, vez)?.iniciativa).sum()).collect();
    somas.sort_by(f64::total_cmp);
    let amostra = somas.len();
    let mut linhas = Vec::new();
    if let Some(time) = metas(somas.clone()) {
        let mut onde = format!("Ranking: {} ({amostra} times).", tres_metas(time));
        let cada: Option<Vec<(&str, f64)>> = meu.iter().map(|(nome, ninja)| Some((nome.as_str(), ninja.iniciativa?))).collect();
        if let Some(cada) = cada.filter(|cada| cada.len() == TAMANHO_DO_TIME) {
            let soma: f64 = cada.iter().map(|(_, iniciativa)| iniciativa).sum();
            let atras = somas.iter().filter(|outra| **outra < soma).count();
            let cada = cada.iter().map(|(nome, iniciativa)| format!("{nome} {iniciativa:.0}")).collect::<Vec<_>>().join(", ");
            onde += &format!(" Você: {soma:.0} ({cada}), na frente de {:.0}% deles.", 100.0 * atras as f64 / amostra as f64);
            // O próximo degrau: passar mais cinco times, ou os que restam.
            let acima: Vec<f64> = somas.iter().copied().filter(|outra| *outra >= soma).collect();
            if let Some(alvo) = acima.iter().take(5).last() {
                onde += &format!(" Com +{:.0} de 1º ataque você passa mais {}.", alvo.floor() - soma.floor() + 1.0, acima.iter().filter(|outra| *outra <= alvo).count());
            }
        }
        linhas.push(Vez { quem: "1º ataque do time (soma)".into(), onde });
        linhas.extend(upar(vistos, meu));
    }
    for vez in 0..TAMANHO_DO_TIME {
        let partes: Vec<String> = ATRIBUTOS.iter().filter_map(|(nome, qual)| {
            let valores = vistos.iter().filter_map(|visto| qual(&ficha(visto, vez)?)).collect();
            Some(format!("{nome} {}", tres_metas(metas(valores)?)))
        }).collect();
        if !partes.is_empty() {
            linhas.push(Vez { quem: format!("Quem age em {}º", vez + 1), onde: partes.join("; ") });
        }
    }
    linhas
}

pub(super) fn montar(fichas: &Fichas, conta: &Conta) -> Result<Montagem, String> {
    let tente = if conta.em_luta { DEPOIS_DA_LUTA } else { DE_NOVO };
    let ranking = conta.ranking.as_deref().filter(|times| !times.is_empty());
    let ranking = ranking.ok_or_else(|| format!("Não deu para ver os times do ranking. {tente}"))?;
    let tem = |id: u32| conta.ninjas.iter().any(|ninja| ninja.id == id);
    let nome = |id: u32| fichas.ninjas.get(&id).map_or_else(|| "Ninja sem nome".to_owned(), |ficha| {
        // O nome das classes vem entre colchetes.
        if principal(id).is_some() { ficha.nome.trim_matches(['[', ']', ' ']).to_owned() } else { ficha.nome.trim().to_owned() }
    });
    let vistos: Vec<Visto> = ranking.iter().filter_map(Visto::novo).collect();

    let pesados = Contagem::nova(ranking.iter().flat_map(|time| time.ninjas.iter().map(|(id, _)| (*id, time.peso()))));
    let ninjas = pesados.0.iter().take(NINJAS).map(|&(id, _)| {
        let times = ranking.iter().filter(|time| time.tem(id));
        let postos = || vistos.iter().flat_map(|visto| visto.ordem.iter().enumerate()).filter(|(_, (outro, _))| *outro == id);
        let vezes = Contagem::nova(postos().map(|(vez, _)| (vez + 1, 1)));
        let casas = Contagem::nova(postos().map(|(_, (_, casa))| (*casa, 1)));
        let vezes: Vec<String> = vezes.0.iter().map(|(vez, quantas)| format!("{vez}º ({quantas})")).collect();
        let onde = casas.0.first().map(|(casa, quantas)| format!("Age em {}. Casa mais usada: {} ({quantas}).", vezes.join(", "), nome_da_casa(*casa)));
        Usado {
            nome: nome(id),
            retrato: retrato(id),
            tem: tem(id),
            times: times.clone().count(),
            no_topo: times.filter(|time| no_topo(time)).count(),
            onde: onde.unwrap_or_default(),
        }
    });

    let vezes = (0..TAMANHO_DO_TIME).filter(|_| !vistos.is_empty()).map(|vez| {
        let quem = Contagem::nova(vistos.iter().map(|visto| (principal(visto.ordem[vez].0).map_or(visto.ordem[vez].0, |_| 0), 1)));
        let quem = quem.0.iter().take(3).map(|(id, quantas)| {
            let nome = if *id == 0 { "Personagem principal".to_owned() } else { nome(*id) };
            format!("{} {quantas}", nome.split(" [").next().unwrap_or_default())
        });
        let colunas = Contagem::nova(vistos.iter().map(|visto| (visto.ordem[vez].1 % 3, 1)));
        let colunas = colunas.0.iter().map(|(coluna, quantas)| format!("{} {quantas}", ["atrás", "no meio", "na frente"][*coluna]));
        Vez { quem: quem.collect::<Vec<_>>().join(", "), onde: format!("Fica {}.", colunas.collect::<Vec<_>>().join(", ")) }
    });

    let trios = trios_do(ranking);
    let com_o_trio = |ids: &Vec<u32>| ranking.iter().filter(|time| trio(time) == *ids).collect::<Vec<_>>();
    let linhas = trios.0.iter().take(TRIOS).map(|(ids, _)| Trio {
        ninjas: ids.iter().map(|id| nome(*id)).collect(),
        times: com_o_trio(ids).len(),
        no_topo: com_o_trio(ids).into_iter().filter(|time| no_topo(time)).count(),
        faltam: ids.iter().filter(|id| !tem(**id)).map(|id| nome(*id)).collect(),
    });

    let classes = Contagem::nova(ranking.iter().filter_map(|time| Some((time.principal?.0, 1))));
    let classes: Vec<String> = classes.0.iter().map(|(classe, quantas)| format!("{} {quantas}", nome(*classe))).collect();

    // O trio que mais conta entre os que o jogador já pode montar.
    let meu = trios.0.iter().map(|(ids, _)| ids).find(|ids| ids.iter().all(|id| tem(*id)));
    let minha_classe = conta.ninjas.iter().find_map(|ninja| principal(ninja.id));
    let copiado = meu.and_then(|ids| copiar(vistos.iter().filter(|visto| trio(visto.time) == *ids).collect(), minha_classe));
    let modelo = copiado.iter().flat_map(|visto| &visto.ordem).map(|(id, casa)| {
        let meu = principal(*id).is_some();
        let retrato_do_meu = || conta.ninjas.iter().find(|ninja| principal(ninja.id).is_some()).map_or(*id, |ninja| ninja.id);
        Membro {
            id: if meu { retrato_do_meu() } else { *id },
            nome: if meu { "Seu personagem".into() } else { nome(*id) },
            casa: *casa,
            retrato: retrato(if meu { retrato_do_meu() } else { *id }),
        }
    });
    let sobre_o_modelo = match copiado {
        None => "Você ainda não tem os três ninjas de nenhum trio do ranking.".to_owned(),
        Some(visto) => {
            let de_quem = if visto.time.posicao > 0 { format!("do {}º do ranking", visto.time.posicao) } else { "de um time do ranking".into() };
            let classe = if visto.time.principal.map(|(classe, _)| classe) == minha_classe { ", que usa a sua classe" } else { "" };
            format!("O trio mais forte do ranking que você já tem. As casas são cópia {de_quem}{classe}.")
        }
    };

    // Quem abre costuma ser quem tem mais iniciativa: só conta os times que vieram com a de todos.
    let abre = vistos.iter().filter_map(|visto| {
        let iniciativa = |id: u32| visto.time.fichas.iter().find(|ninja| ninja.id == id || principal(ninja.id) == Some(id))?.iniciativa;
        let todas = visto.ordem.iter().map(|(id, _)| iniciativa(*id)).collect::<Option<Vec<f64>>>()?;
        Some(todas.iter().all(|outra| *outra <= todas[0]))
    });
    let abre: Vec<bool> = abre.collect();
    let mut sobre = "A coluna da frente age primeiro, depois a do meio e a de trás; na mesma coluna, de cima para baixo.".to_owned();
    if !abre.is_empty() {
        sobre += &format!(" Em {} de {} times, quem age primeiro é o ninja com mais iniciativa.", abre.iter().filter(|sim| **sim).count(), abre.len());
    }
    // Os três da formação e o principal.
    let meu_principal = conta.ninjas.iter().find(|ninja| principal(ninja.id).is_some()).map(|ninja| ninja.id);
    let meu: Vec<(String, &Ninja)> = conta.formacao.iter().copied().chain(meu_principal).filter_map(|id| {
        let ninja = conta.ninjas.iter().find(|ninja| ninja.id == id)?;
        let quem = if principal(id).is_some() { "Seu personagem".to_owned() } else { nome(id) };
        Some((quem, ninja))
    }).collect();
    let topo = vistos.iter().filter(|visto| visto.no_topo()).count();
    let padrao = Padrao {
        times: ranking.len(),
        ninjas: ninjas.collect(),
        vezes: vezes.collect(),
        trios: linhas.collect(),
        principais: classes.join(", "),
        modelo: modelo.collect(),
        sobre_o_modelo,
        sobre,
        stack: stack(&vistos, &meu),
        alocar: None,
    };
    let pesos = if topo > 0 { " Os 10 primeiros contam 3 vezes, até o 25º contam 2, e o resto 1." } else { "" };
    let aviso = format!("{} times do ranking.{pesos} Ser muito usado não prova que é o melhor: também conta ser fácil de conseguir.", ranking.len());
    Ok(Montagem { titulo: "Padrão do ranking", aviso: Some(aviso), sugestoes: Vec::new(), evolucao: None, padrao: Some(padrao) })
}

/// O mesmo critério da aba PvP: o da classe do jogador e, entre eles, o de casas mais comuns.
fn copiar<'a, 'b>(vistos: Vec<&'b Visto<'a>>, minha_classe: Option<u32>) -> Option<&'b Visto<'a>> {
    let quem = |id: u32| principal(id).map_or(id, |_| 0);
    let comum = |visto: &Visto| -> usize {
        let iguais = |(id, casa): &(u32, usize)| vistos.iter().filter(|outro| outro.ordem.iter().any(|(o, c)| quem(*o) == quem(*id) && c == casa)).map(|outro| outro.time.peso()).sum::<usize>();
        visto.ordem.iter().map(iguais).sum()
    };
    vistos.iter().copied().min_by_key(|visto| (visto.time.principal.map(|(classe, _)| classe) != minha_classe, std::cmp::Reverse(comum(visto))))
}
