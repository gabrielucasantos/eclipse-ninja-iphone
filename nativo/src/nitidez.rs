//! Escolhe sozinho com quantos pontos desenhar: todos os da tela do iPhone enquanto há memória, menos quando
//! ela aperta ou quando o desenho atrasa. Cada efeito de luz ou transparência ocupa uma imagem do tamanho da
//! tela, então desenhar com menos pontos é o que mais depressa devolve memória.

use std::time::{Duration, Instant};

/// Com menos memória livre que isto, desce um degrau. Eram 1500 MB quando os efeitos de um quadro chegavam a
/// 560 MB na nitidez máxima; em lotes (`draw_in_chunks`), eles gastam uns 400 MB a menos.
const APERTADA: usize = 1200 << 20;
/// Com menos que isto não dá para ir aos poucos: desce tudo de uma vez.
const ACABANDO: usize = 800 << 20;
/// Só volta a subir com esta sobra. Depois dos primeiros minutos, o jogo deixa livres de 1900 a 2900 MB.
const FOLGADA: usize = 2200 << 20;
/// Tempo para a memória do degrau anterior ser devolvida, antes de descer outro.
const ENTRE_DEGRAUS: Duration = Duration::from_secs(3);
/// Quanto esperar para subir depois de descer. Dobra a cada nova descida, para a imagem não ficar mudando.
const PRIMEIRA_ESPERA: Duration = Duration::from_secs(120);
const MAIOR_ESPERA: Duration = Duration::from_secs(1800);

pub struct Nitidez {
    /// Altura do palco do jogo: desenhar com menos que isto não vale a pena.
    palco: u32,
    /// O máximo que esta tela pede, ou o que o aparelho mostrou acompanhar.
    teto: u32,
    pontos: u32,
    desceu: Option<Instant>,
    espera: Duration,
}

impl Nitidez {
    pub fn nova(pontos: u32, palco: u32) -> Self {
        Self { palco, teto: pontos, pontos, desceu: None, espera: PRIMEIRA_ESPERA }
    }

    /// Altura a desenhar, em pontos reais; 0 desenha no tamanho do palco.
    pub fn pontos(&self) -> u32 {
        self.pontos
    }

    fn degrau_abaixo(&self, pontos: u32) -> u32 {
        let menos = pontos * 3 / 4;
        if menos > self.palco { menos } else { 0 }
    }

    /// Confere a memória livre; diz se a nitidez mudou.
    pub fn conferir_memoria(&mut self, livre: usize, agora: Instant) -> bool {
        if livre >= APERTADA || self.pontos <= self.palco {
            return false;
        }
        let acabando = livre < ACABANDO;
        if !acabando && self.desceu.is_some_and(|antes| agora - antes < ENTRE_DEGRAUS) {
            return false;
        }
        // Outro degrau da mesma descida não conta como nova tentativa.
        if self.desceu.is_some_and(|antes| agora - antes >= self.espera) {
            self.espera = (self.espera * 2).min(MAIOR_ESPERA);
        }
        self.pontos = if acabando { 0 } else { self.degrau_abaixo(self.pontos) };
        self.desceu = Some(agora);
        true
    }

    /// O desenho não acompanha o jogo: desce, e não volta a passar daí. Diz se a nitidez mudou.
    pub fn atrasou(&mut self) -> bool {
        if self.pontos <= self.palco {
            return false;
        }
        self.pontos = self.degrau_abaixo(self.pontos);
        self.teto = self.pontos;
        true
    }

    /// Numa troca de tela a mudança não se nota: sobe um degrau, se sobra memória. Diz se a nitidez mudou.
    pub fn trocou_de_tela(&mut self, livre: usize, agora: Instant) -> bool {
        let esperou = self.desceu.is_none_or(|antes| agora - antes >= self.espera);
        if self.pontos >= self.teto || livre < FOLGADA || !esperou {
            return false;
        }
        let mut acima = self.teto;
        while self.degrau_abaixo(acima) > self.pontos {
            acima = self.degrau_abaixo(acima);
        }
        self.pontos = acima;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: usize = 1 << 20;

    fn segundos(quantos: u64) -> Duration {
        Duration::from_secs(quantos)
    }

    #[test]
    fn com_memoria_fica_nitida() {
        let mut nitidez = Nitidez::nova(1290, 750);
        assert!(!nitidez.conferir_memoria(1300 * MB, Instant::now()));
        assert_eq!(nitidez.pontos(), 1290);
    }

    #[test]
    fn desce_aos_poucos_quando_aperta() {
        let (mut nitidez, inicio) = (Nitidez::nova(1290, 750), Instant::now());
        assert!(nitidez.conferir_memoria(1100 * MB, inicio));
        assert_eq!(nitidez.pontos(), 967);
        // A memória do primeiro degrau ainda está sendo devolvida.
        assert!(!nitidez.conferir_memoria(1100 * MB, inicio + segundos(1)));
        assert!(nitidez.conferir_memoria(1100 * MB, inicio + segundos(4)));
        assert_eq!(nitidez.pontos(), 0);
        assert!(!nitidez.conferir_memoria(100 * MB, inicio + segundos(9)));
    }

    #[test]
    fn desce_tudo_quando_esta_acabando() {
        let (mut nitidez, inicio) = (Nitidez::nova(1290, 750), Instant::now());
        nitidez.conferir_memoria(1100 * MB, inicio);
        assert!(nitidez.conferir_memoria(700 * MB, inicio + segundos(1)));
        assert_eq!(nitidez.pontos(), 0);
    }

    #[test]
    fn sobe_um_degrau_por_troca_de_tela_e_so_com_folga() {
        let (mut nitidez, inicio) = (Nitidez::nova(1290, 750), Instant::now());
        nitidez.conferir_memoria(700 * MB, inicio);
        assert!(!nitidez.trocou_de_tela(3500 * MB, inicio + segundos(60)));
        assert!(!nitidez.trocou_de_tela(2100 * MB, inicio + segundos(130)));
        assert!(nitidez.trocou_de_tela(3500 * MB, inicio + segundos(130)));
        assert_eq!(nitidez.pontos(), 967);
        assert!(nitidez.trocou_de_tela(3500 * MB, inicio + segundos(140)));
        assert_eq!(nitidez.pontos(), 1290);
        assert!(!nitidez.trocou_de_tela(3500 * MB, inicio + segundos(150)));
    }

    #[test]
    fn quem_desce_de_novo_espera_mais_para_subir() {
        let (mut nitidez, inicio) = (Nitidez::nova(1290, 750), Instant::now());
        nitidez.conferir_memoria(700 * MB, inicio);
        nitidez.trocou_de_tela(3500 * MB, inicio + segundos(130));
        nitidez.conferir_memoria(1100 * MB, inicio + segundos(200));
        assert!(!nitidez.trocou_de_tela(3500 * MB, inicio + segundos(400)));
        assert!(nitidez.trocou_de_tela(3500 * MB, inicio + segundos(441)));
    }

    #[test]
    fn aparelho_lento_nao_volta_a_subir() {
        let mut nitidez = Nitidez::nova(1290, 750);
        assert!(nitidez.atrasou());
        assert_eq!(nitidez.pontos(), 967);
        assert!(!nitidez.trocou_de_tela(4000 * MB, Instant::now()));
    }

    #[test]
    fn tela_do_tamanho_do_palco_nao_muda() {
        for pontos in [0, 700, 750] {
            let mut nitidez = Nitidez::nova(pontos, 750);
            assert!(!nitidez.conferir_memoria(0, Instant::now()) && !nitidez.atrasou());
            assert_eq!(nitidez.pontos(), pontos);
        }
    }
}
