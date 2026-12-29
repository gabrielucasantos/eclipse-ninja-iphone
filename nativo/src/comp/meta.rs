//! Quem é forte no PvP de verdade, fora do servidor do jogador. A simulação sozinha escolhe quem fecha a corrente, e o
//! ranking de um servidor só mostra o que poucos conseguiram ter.
//!
//! `meta.txt` é de dezembro de 2026. A força junta três listas de jogadores de PvP (dezembro de 2025, maio e dezembro
//! de 2026) com o uso entre os primeiros de 2.658 servidores (narutoonlinenexus.com e unlockgg.com). Os times são os
//! mais usados nos dois sites, do mais comum ao menos.
//!
//! Os times de cada principal são os mais usados com ele no Brasil (unlockgg.com, 9.186 usos em 29/12/2026). Uso não é
//! vitória: eles só desempatam, e não mudam a força de ninguém.

use crate::registro::{Tres, tres};
use std::collections::HashMap;
use std::sync::LazyLock;

pub static META: LazyLock<Meta> = LazyLock::new(|| Meta::ler(include_str!("meta.txt")));

#[derive(Default)]
pub struct Meta {
    /// De 0 a 1, de cada ninja.
    forca: HashMap<u32, f64>,
    pub times: Vec<[u32; 3]>,
    /// O principal e os três que mais jogam com ele.
    da_classe: Vec<(u32, Tres)>,
}

impl Meta {
    /// `n;ninja;força`, `t;quanto pesa;os três ninjas` e `p;principal;os três ninjas`.
    fn ler(texto: &str) -> Self {
        let mut meta = Self::default();
        for linha in texto.lines() {
            let mut partes = linha.split(';');
            let tipo = partes.next();
            let numeros: Vec<u32> = partes.filter_map(|parte| parte.parse().ok()).collect();
            match (tipo, &numeros[..]) {
                (Some("n"), [ninja, forca]) => _ = meta.forca.insert(*ninja, f64::from(*forca) / 100.0),
                (Some("t"), [_, a, b, c]) => meta.times.push([*a, *b, *c]),
                (Some("p"), [principal, a, b, c]) => meta.da_classe.push((*principal, tres([*a, *b, *c]))),
                _ => {}
            }
        }
        meta
    }

    /// 0 para quem ninguém do topo usa.
    pub fn forca_de(&self, id: u32) -> f64 {
        self.forca.get(&id).copied().unwrap_or(0.0)
    }

    /// Os times mais usados com este principal, do mais comum ao menos.
    pub fn da_classe(&self, principal: u32) -> impl Iterator<Item = &Tres> {
        self.da_classe.iter().filter(move |(quem, _)| *quem == principal).map(|(_, time)| time)
    }
}

/// A partir daqui o ninja é dos melhores de todos os servidores: tiers A e S.
pub const FORTE: f64 = 0.55;

/// O que a folha diz de um time de `Meta::da_classe`.
pub const DA_CLASSE: &str = " É um dos times mais usados com o seu principal no Brasil (dezembro de 2026).";

/// A letra que os jogadores usam.
fn tier(forca: f64) -> &'static str {
    match forca {
        0.75.. => "S",
        FORTE.. => "A",
        0.4.. => "B",
        0.25.. => "C",
        _ => "D",
    }
}

/// O tier de cada um, para a folha. Nada se ninguém do topo usa nenhum deles.
pub fn tiers<'a>(ninjas: impl Iterator<Item = (&'a str, f64)>) -> String {
    let ninjas: Vec<_> = ninjas.collect();
    if ninjas.iter().all(|(_, forca)| *forca == 0.0) {
        return String::new();
    }
    let cada: Vec<_> = ninjas.iter().map(|(nome, forca)| format!("{nome} {}", tier(*forca))).collect();
    format!(" Tier no PvP mundial: {}.", cada.join(", "))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_a_forca_no_pvp() {
        // A comp que venceu as oito lutas do dia vale mais do que quem só fecha corrente.
        for forte in [11_016_211, 11_002_261, 11_014_821] {
            assert!(META.forca_de(forte) > META.forca_de(11_011_511) + 0.2);
            assert!(META.forca_de(forte) > META.forca_de(11_001_841) + 0.5);
        }
        assert!(META.forca.values().all(|forca| (0.0..=1.0).contains(forca)));
        assert!(META.times.len() > 100);
        // Todos os principais têm um time, só com ninjas que o resto da tabela conhece.
        for principal in [10_000_101, 10_000_201, 10_000_301, 10_000_401, 10_000_501] {
            assert!(META.da_classe(principal).count() > 0);
            assert!(META.da_classe(principal).flatten().all(|id| META.forca_de(*id) > 0.0));
        }
        let lido = Meta::ler("# nota\nn;20;50\nt;9;20;30;40\nt;9;20;30\n");
        assert_eq!((lido.forca_de(20), lido.forca_de(30), &lido.times[..]), (0.5, 0.0, &[[20, 30, 40]][..]));
        assert_eq!([0.92, 0.6, 0.4, 0.3, 0.0].map(tier), ["S", "A", "B", "C", "D"]);
    }
}
