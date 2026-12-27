//! A aba Evoluir: que ninjas do topo do ranking buscar, e se outro personagem principal aproveitaria melhor os
//! ninjas do jogador. Todos são comparados com o mesmo cuidado (mesmo nível, sem runas nem equipamentos), para um
//! ninja novo não perder só por ainda não ter sido evoluído. Só aconselha: não troca nem compra nada.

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
    /// Do que mais ajuda ao que menos ajuda.
    pub alvos: Vec<Alvo>,
    pub sobre_os_alvos: String,
    /// Do que mais vence ao que menos vence.
    pub principais: Vec<Principal>,
    pub sobre_o_principal: String,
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
    pub vence: f64,
    pub time: Vec<String>,
}

impl Evolucao {
    pub fn imagens(&self) -> impl Iterator<Item = &str> {
        self.alvos.iter().map(|alvo| &*alvo.retrato).chain(self.principais.iter().map(|principal| &*principal.retrato))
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

fn nome_limpo(nome: &str) -> String {
    nome.trim_matches(['[', ']', ' ']).to_owned()
}

impl Busca<'_> {
    fn nomes(&self, time: &Time) -> Vec<String> {
        let nome = |&quem: &usize| if quem == self.principal { "Seu personagem".into() } else { self.unidades[quem].nome.to_owned() };
        time.ordem.iter().map(nome).collect()
    }

    /// O melhor time que tem `quem`, um ninja emprestado, partindo de um time bom sem ele.
    fn com_ele(&self, quem: usize, base: &Time, desistiu: &(dyn Fn() -> bool + Sync)) -> Option<(Time, f64)> {
        let adversarios = self.adversarios.as_ref()?;
        let mut melhor: Option<(Time, f64)> = None;
        for posicao in 0..TAMANHO_DO_TIME {
            let mut time = base.clone();
            if desistiu() || time.ordem[posicao] == self.principal {
                continue;
            }
            time.ordem[posicao] = quem;
            if !self.permitido(&time) {
                continue;
            }
            // Os outros se ajeitam em volta dele: primeiro pela nota, que é rápida, e depois pelas lutas.
            let mut nota = self.nota(&time);
            loop {
                let vizinhos = self.vizinhos(&time).into_iter().filter(|novo| novo.ordem.contains(&quem));
                let vizinhos = vizinhos.map(|novo| {
                    let nota = self.nota(&novo);
                    (novo, nota)
                });
                match vizinhos.max_by(|a, b| a.1.total_cmp(&b.1)) {
                    Some((novo, maior)) if maior > nota => {
                        for candidato in [&time, &novo] {
                            let esperadas = adversarios.enfrentar(&self.lado(candidato)).esperadas();
                            if melhor.as_ref().is_none_or(|(_, maior)| esperadas > *maior) {
                                melhor = Some((candidato.clone(), esperadas));
                            }
                        }
                        (time, nota) = (novo, maior);
                    }
                    _ => break,
                }
            }
            let esperadas = adversarios.enfrentar(&self.lado(&time)).esperadas();
            if melhor.as_ref().is_none_or(|(_, maior)| esperadas > *maior) {
                melhor = Some((time, esperadas));
            }
        }
        melhor
    }
}

/// Trocar de personagem só quando a conta e o ranking concordam: a conta mede mal proteção e reforço do time, e
/// dá o pior lugar a quem vive disso, mesmo quando é o mais usado do topo. Os principais vêm do melhor ao pior.
fn conselho(principais: &[Principal], lutas: usize) -> String {
    let (Some(melhor), Some(atual)) = (principais.first(), principais.iter().find(|principal| principal.atual)) else {
        return String::new();
    };
    let ganho = melhor.vence - atual.vence;
    let mut texto = if ganho < VALE_TROCAR {
        "Fique com o seu: nenhum outro venceria ao menos uma luta a mais com os ninjas que você tem.".to_owned()
    } else if melhor.usam >= atual.usam {
        format!(
            "Vale testar {}: venceria {ganho:.1} lutas a mais com os ninjas que você já tem. O jogo deixa trocar de graça quando acaba o tempo de espera, em Transfer Role. É uma estimativa: o jogo não publica como a defesa corta o dano, e isso muda a ordem entre os principais.",
            melhor.nome
        )
    } else {
        format!(
            "Fique com o seu por enquanto: a conta prefere {}, mas o ranking usa mais o seu ({} times contra {}).",
            melhor.nome, atual.usam, melhor.usam
        )
    };
    let mais_usado = principais.iter().max_by_key(|principal| principal.usam);
    if let Some(outro) = mais_usado.filter(|outro| outro.usam > atual.usam && outro.nome != melhor.nome) {
        texto += &format!(
            " O mais usado é {} ({} de {lutas}), que a conta pode subestimar: o jogo não publica como a defesa corta o dano.",
            outro.nome, outro.usam
        );
    }
    texto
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
    let emprestados: Vec<Ninja> = faltam.iter().map(|(id, _)| Ninja { id: *id, nivel, ..Ninja::default() }).collect();

    // As táticas e a ajuda ninja somam pontos na escala de um ninja evoluído: aqui pesariam demais.
    let igual = |ninjas: Vec<Ninja>| Conta { ninjas, ranking: Some(ranking.clone()), ..Conta::default() };
    let (busca, _) = preparar(fichas, igual(ninjas.clone()), &emprestados, Aba::Evoluir, desistiu)?;
    let lutas = busca.adversarios.as_ref().map(duelo::Adversarios::quantos).ok_or_else(|| format!("{SEM_RANKING} {tente}"))?;
    let hoje = busca.vencedores(1, desistiu);
    let (base, vence_hoje) = hoje.first().cloned().ok_or(NENHUM_TIME)?;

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
    let mut alvos: Vec<Alvo> = com_eles
        .into_iter()
        .filter(|(_, _, vence)| vence - vence_hoje >= VALE_BUSCAR)
        .map(|(quem, time, vence)| {
            let id = busca.unidades[quem].id;
            Alvo {
                nome: busca.unidades[quem].nome.to_owned(),
                retrato: retrato(id),
                usam: faltam.iter().find(|(outro, _)| *outro == id).map_or(0, |(_, usam)| *usam),
                ganho: vence - vence_hoje,
                time: busca.nomes(&time),
                origem: fichas.origens.get(&id).copied().unwrap_or_default().texto(),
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
        sobre_os_alvos += &format!(" O mais usado que falta a você é {nome} ({usam} de {lutas}), mas a conta não viu ganho nele no seu time.");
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
            Some((busca.nomes(&base), vence_hoje))
        } else {
            let outra = preparar(fichas, igual(ninjas), &[], Aba::Evoluir, desistiu);
            outra.ok().and_then(|(busca, _)| {
                let (time, vence) = busca.vencedores(1, desistiu).first().cloned()?;
                Some((busca.nomes(&time), vence))
            })
        };
        let Some((time, vence)) = achado else {
            continue;
        };
        let nome = fichas.ninjas.get(&classe).map_or_else(String::new, |ficha| nome_limpo(&ficha.nome));
        let usam = ranking.iter().filter(|time| time.principal.is_some_and(|(outra, _)| outra == classe)).count();
        principais.push(Principal { nome, retrato: retrato(classe), atual, usam, vence, time });
    }
    principais.sort_by(|a, b| b.vence.total_cmp(&a.vence));
    let sobre_o_principal = conselho(&principais, lutas);
    let evolucao = Evolucao { hoje: vence_hoje, lutas, time_de_hoje: busca.nomes(&base), alvos, sobre_os_alvos, principais, sobre_o_principal };
    let aviso = "Compara todos no mesmo nível e sem equipamentos, em lutas simuladas contra os times do ranking. É uma estimativa: a fórmula de dano fica no servidor.";
    Ok(Montagem { titulo: "Evoluir (que ninjas buscar e qual personagem usar)", aviso: Some(aviso.into()), sugestoes: Vec::new(), evolucao: Some(evolucao) })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn principal(nome: &str, atual: bool, usam: usize, vence: f64) -> Principal {
        Principal { nome: nome.into(), retrato: String::new(), atual, usam, vence, time: Vec::new() }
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
        assert!(montar(9).starts_with("Vale testar Rubro: venceria 6.4"));
        let igual = conselho(&[principal("Rubro", false, 9, 16.5), principal("Azul", true, 7, 16.3)], 25);
        assert!(igual.starts_with("Fique com o seu: nenhum outro"), "{igual}");
    }
}
