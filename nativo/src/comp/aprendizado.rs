//! O que o autocombate aprende: quanto cada esotérica rende de verdade nas lutas do jogador.
//!
//! Uma luta só diz se venceu, e isso não separa uma esotérica da outra. Cada rodada diz mais: quanto a vida dos dois
//! times mudou, e o que foi usado nela. Isso já conta as perseguições que a esotérica abre, que as fichas não dizem.
//! O que sai daqui multiplica o valor das fichas, e assim uma cura continua sem valer nada com o time inteiro.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Quantas rodadas guardar de cada tipo de luta: o time muda, e as antigas deixam de valer.
const POR_TIPO: usize = 400;
/// Quanto pesa o valor das fichas. Uma rodada varia muito por outros motivos: uma esotérica de dois golpes precisa de
/// umas dez rodadas para pesar tanto quanto ele.
const CAUTELA: f64 = 40.0;
const VOLTAS: usize = 60;
/// Até onde o que aprendeu muda o valor: nenhuma some, para poder se recuperar.
const LIMITES: (f64, f64) = (0.5, 2.0);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rodada {
    /// Quando a luta começou, em segundos desde 1970: junta as rodadas dela.
    pub luta: u64,
    pub contra_jogador: bool,
    /// As esotéricas usadas e quanto cada uma valia pelas fichas naquela hora, em golpes padrão.
    pub usadas: Vec<(u32, f64)>,
    /// Quanto a vida do jogador passou a ganhar da do inimigo, em golpes padrão.
    pub ganho: f64,
}

#[derive(Default)]
pub struct Aprendizado {
    arquivo: Option<PathBuf>,
    rodadas: Vec<Rodada>,
}

impl Aprendizado {
    pub fn novo(arquivo: PathBuf) -> Self {
        let rodadas = std::fs::read(&arquivo).ok().and_then(|dados| serde_json::from_slice(&dados).ok()).unwrap_or_default();
        Self { arquivo: Some(arquivo), rodadas }
    }

    pub fn quantas(&self, contra_jogador: bool) -> usize {
        self.rodadas.iter().filter(|rodada| rodada.contra_jogador == contra_jogador).count()
    }

    #[cfg(test)]
    pub fn ultima(&self) -> Option<&Rodada> {
        self.rodadas.last()
    }

    pub fn anotar(&mut self, rodada: Rodada) {
        let tipo = rodada.contra_jogador;
        self.rodadas.push(rodada);
        if self.quantas(tipo) > POR_TIPO
            && let Some(antiga) = self.rodadas.iter().position(|rodada| rodada.contra_jogador == tipo)
        {
            self.rodadas.remove(antiga);
        }
        if let Some(arquivo) = &self.arquivo
            && let Err(e) = std::fs::write(arquivo, serde_json::json!(self.rodadas).to_string())
        {
            tracing::error!("Autocombate: não guardou o que aprendeu: {e}");
        }
    }

    /// Por quanto multiplicar o valor de cada esotérica. Cada rodada se divide entre as usadas nela e o andamento da
    /// luta: contra um inimigo mais forte todas parecem ruins, e a culpa não é delas.
    pub fn fatores(&self, contra_jogador: bool) -> HashMap<u32, f64> {
        let rodadas: Vec<&Rodada> = self.rodadas.iter().filter(|rodada| rodada.contra_jogador == contra_jogador).collect();
        let mut fatores: HashMap<u32, f64> = rodadas.iter().flat_map(|rodada| &rodada.usadas).map(|(id, _)| (*id, 1.0)).collect();
        let mut ids: Vec<u32> = fatores.keys().copied().collect();
        ids.sort_unstable();
        let mut lutas: HashMap<u64, f64> = HashMap::new();
        for _ in 0..VOLTAS {
            let mut somas: HashMap<u64, (f64, f64)> = HashMap::new();
            for rodada in &rodadas {
                let delas: f64 = rodada.usadas.iter().map(|(id, vale)| fatores[id] * vale).sum();
                let (soma, quantas) = somas.entry(rodada.luta).or_insert((0.0, 1.0));
                *soma += rodada.ganho - delas;
                *quantas += 1.0;
            }
            lutas.extend(somas.into_iter().map(|(luta, (soma, quantas))| (luta, soma / quantas)));
            for &id in &ids {
                let (mut soma, mut peso) = (CAUTELA, CAUTELA);
                for rodada in &rodadas {
                    let Some((_, vale)) = rodada.usadas.iter().find(|(outra, _)| *outra == id) else { continue };
                    let outras: f64 = rodada.usadas.iter().filter(|(outra, _)| *outra != id).map(|(outra, vale)| fatores[outra] * vale).sum();
                    soma += vale * (rodada.ganho - lutas[&rodada.luta] - outras);
                    peso += vale * vale;
                }
                fatores.insert(id, (soma / peso).clamp(LIMITES.0, LIMITES.1));
            }
        }
        fatores
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1 rende o dobro do que as fichas dizem e a 2 não rende nada; cada luta tem um inimigo de outra força.
    fn lutas(quantas: u64, contra_jogador: bool) -> impl Iterator<Item = Rodada> {
        (0..quantas * 6).map(move |i| {
            let (usadas, rende) = match i % 3 {
                0 => (vec![(1, 2.0)], 4.0),
                1 => (vec![(2, 2.0)], 0.0),
                _ => (vec![], 0.0),
            };
            Rodada { luta: i / 6, contra_jogador, usadas, ganho: rende + (i / 6 % 5) as f64 - 2.0 }
        })
    }

    #[test]
    fn descobre_o_que_rende_de_verdade() {
        let mut sabe = Aprendizado::default();
        assert!(sabe.fatores(true).is_empty());
        lutas(1, true).for_each(|rodada| sabe.anotar(rodada));
        let pouco = sabe.fatores(true);
        assert!((0.75..1.35).contains(&pouco[&1]) && (0.75..1.35).contains(&pouco[&2]), "{pouco:?}");
        lutas(20, true).for_each(|rodada| sabe.anotar(rodada));
        let muito = sabe.fatores(true);
        assert!(muito[&1] > 1.4 && muito[&2] < 0.7, "{muito:?}");
        // Bater em monstro é outra conta.
        assert!(sabe.fatores(false).is_empty());
    }

    #[test]
    fn guarda_so_as_ultimas_de_cada_tipo() {
        let arquivo = std::env::temp_dir().join(format!("en-aprendizado-{}.json", std::process::id()));
        let mut sabe = Aprendizado::novo(arquivo.clone());
        lutas(1, false).for_each(|rodada| sabe.anotar(rodada));
        lutas(100, true).for_each(|rodada| sabe.anotar(rodada));
        let lido = Aprendizado::novo(arquivo.clone());
        std::fs::remove_file(arquivo).unwrap();
        assert_eq!((lido.quantas(true), lido.quantas(false)), (POR_TIPO, 6));
        assert_eq!(lido.rodadas, sabe.rodadas);
    }
}
