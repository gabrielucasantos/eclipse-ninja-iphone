//! Escolhe sozinho com quantos pontos desenhar: todos os da tela do iPhone enquanto há memória, menos quando
//! ela aperta ou quando o desenho atrasa. Cada efeito de luz ou transparência ocupa uma imagem do tamanho da
//! tela, então desenhar com menos pontos é o que mais depressa devolve memória.

use std::time::{Duration, Instant};

/// Com menos memória livre que isto, desce um degrau. Eram 1500 MB quando os efeitos de um quadro chegavam a
/// 560 MB na nitidez máxima; em lotes (`draw_in_chunks`), eles gastam uns 400 MB a menos.
const APERTADA: usize = 1200 << 20;
/// Só com menos que isto desce até o tamanho do palco, em que as letras pequenas do jogo ficam ilegíveis. Na
/// build 17, esse último degrau devolveu só uns 50 MB.
const ACABANDO: usize = 800 << 20;
/// A memória oscila até 900 MB de um segundo para o outro: só conta o que dura este tempo.
const DURA: Duration = Duration::from_secs(2);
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
    /// Quantas descidas em sequência, sem nenhuma subida entre elas; zera quando sobe um degrau.
    descidas_seguidas: u32,
    /// Desde quando a memória está abaixo de cada limite, e acima do de subir.
    apertada: Option<Instant>,
    acabando: Option<Instant>,
    folgada: Option<Instant>,
}

/// Anota desde quando algo acontece; diz se já dura o bastante.
fn dura(desde: &mut Option<Instant>, acontece: bool, agora: Instant) -> bool {
    if !acontece {
        *desde = None;
        return false;
    }
    agora - *desde.get_or_insert(agora) >= DURA
}

impl Nitidez {
    pub fn nova(pontos: u32, palco: u32) -> Self {
        Self {
            palco,
            teto: pontos,
            pontos,
            desceu: None,
            espera: PRIMEIRA_ESPERA,
            descidas_seguidas: 0,
            apertada: None,
            acabando: None,
            folgada: None,
        }
    }

    /// Altura a desenhar, em pontos reais; 0 desenha no tamanho do palco.
    pub fn pontos(&self) -> u32 {
        self.pontos
    }

    /// Quantas vezes desceu em sequência, sem nenhuma subida entre elas.
    pub fn descidas_seguidas(&self) -> u32 {
        self.descidas_seguidas
    }

    fn degrau_abaixo(&self, pontos: u32) -> u32 {
        let menos = pontos * 3 / 4;
        if menos > self.palco { menos } else { 0 }
    }

    /// Confere a memória livre; diz se a nitidez mudou.
    pub fn conferir_memoria(&mut self, livre: usize, agora: Instant) -> bool {
        let apertada = dura(&mut self.apertada, livre < APERTADA, agora);
        let acabando = dura(&mut self.acabando, livre < ACABANDO, agora);
        dura(&mut self.folgada, livre >= FOLGADA, agora);
        if !apertada || self.pontos <= self.palco {
            return false;
        }
        let abaixo = self.degrau_abaixo(self.pontos);
        if abaixo == 0 && !acabando || self.desceu.is_some_and(|antes| agora - antes < ENTRE_DEGRAUS) {
            return false;
        }
        // Outro degrau da mesma descida não conta como nova tentativa.
        if self.desceu.is_some_and(|antes| agora - antes >= self.espera) {
            self.espera = (self.espera * 2).min(MAIOR_ESPERA);
        }
        self.pontos = abaixo;
        self.desceu = Some(agora);
        self.descidas_seguidas += 1;
        true
    }

    /// O desenho não acompanha o jogo: desce, e não volta a passar daí. Diz se a nitidez mudou.
    pub fn atrasou(&mut self) -> bool {
        if self.pontos <= self.palco {
            return false;
        }
        self.pontos = self.degrau_abaixo(self.pontos);
        self.teto = self.pontos;
        self.descidas_seguidas += 1;
        true
    }

    /// Numa troca de tela a mudança não se nota: sobe um degrau, se sobra memória. Diz se a nitidez mudou.
    pub fn trocou_de_tela(&mut self, livre: usize, agora: Instant) -> bool {
        let esperou = self.desceu.is_none_or(|antes| agora - antes >= self.espera);
        let folgada = dura(&mut self.folgada, livre >= FOLGADA, agora);
        if self.pontos >= self.teto || !folgada || !esperou {
            return false;
        }
        let mut acima = self.teto;
        while self.degrau_abaixo(acima) > self.pontos {
            acima = self.degrau_abaixo(acima);
        }
        self.pontos = acima;
        self.descidas_seguidas = 0;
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

    /// Confere a memória 5 vezes por segundo, de `de` até `ate` segundos; diz quantas vezes mudou.
    fn passar(nitidez: &mut Nitidez, livre: usize, inicio: Instant, de: u64, ate: u64) -> usize {
        (de * 5..=ate * 5)
            .filter(|i| nitidez.conferir_memoria(livre * MB, inicio + Duration::from_millis(i * 200)))
            .count()
    }

    #[test]
    fn um_pico_curto_nao_tira_a_nitidez() {
        let (mut nitidez, inicio) = (Nitidez::nova(1290, 750), Instant::now());
        for segundo in (0..60).step_by(3) {
            assert_eq!(passar(&mut nitidez, 700, inicio, segundo, segundo + 1), 0);
            assert_eq!(passar(&mut nitidez, 1700, inicio, segundo + 2, segundo + 2), 0);
        }
        assert_eq!(nitidez.pontos(), 1290);
    }

    #[test]
    fn com_pouca_memoria_as_letras_continuam_legiveis() {
        let (mut nitidez, inicio) = (Nitidez::nova(1290, 750), Instant::now());
        assert_eq!(passar(&mut nitidez, 1100, inicio, 0, 1), 0);
        assert_eq!(passar(&mut nitidez, 1100, inicio, 2, 600), 1);
        assert_eq!(nitidez.pontos(), 967);
    }

    #[test]
    fn desce_tudo_so_quando_esta_acabando() {
        let (mut nitidez, inicio) = (Nitidez::nova(1290, 750), Instant::now());
        assert_eq!(passar(&mut nitidez, 700, inicio, 0, 4), 1);
        assert_eq!(nitidez.pontos(), 967);
        // A memória do primeiro degrau ainda estava sendo devolvida.
        assert_eq!(passar(&mut nitidez, 700, inicio, 5, 6), 1);
        assert_eq!(nitidez.pontos(), 0);
    }

    #[test]
    fn sobe_um_degrau_por_troca_de_tela_e_so_com_folga() {
        let (mut nitidez, inicio) = (Nitidez::nova(1290, 750), Instant::now());
        passar(&mut nitidez, 700, inicio, 0, 6);
        passar(&mut nitidez, 3500, inicio, 50, 60);
        assert!(!nitidez.trocou_de_tela(3500 * MB, inicio + segundos(60)));
        passar(&mut nitidez, 2100, inicio, 120, 129);
        // A folga acabou de aparecer: pode ser só uma oscilação.
        assert!(!nitidez.trocou_de_tela(3500 * MB, inicio + segundos(130)));
        assert!(nitidez.trocou_de_tela(3500 * MB, inicio + segundos(132)));
        assert_eq!(nitidez.pontos(), 967);
        assert!(nitidez.trocou_de_tela(3500 * MB, inicio + segundos(140)));
        assert_eq!(nitidez.pontos(), 1290);
        assert!(!nitidez.trocou_de_tela(3500 * MB, inicio + segundos(150)));
    }

    #[test]
    fn quem_desce_de_novo_espera_mais_para_subir() {
        let (mut nitidez, inicio) = (Nitidez::nova(1290, 750), Instant::now());
        passar(&mut nitidez, 1100, inicio, 0, 2);
        passar(&mut nitidez, 3500, inicio, 125, 130);
        assert!(nitidez.trocou_de_tela(3500 * MB, inicio + segundos(130)));
        passar(&mut nitidez, 1100, inicio, 198, 200);
        assert_eq!(nitidez.pontos(), 967);
        passar(&mut nitidez, 3500, inicio, 390, 400);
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
    fn conta_descidas_seguidas_e_zera_ao_subir() {
        let (mut nitidez, inicio) = (Nitidez::nova(1290, 750), Instant::now());
        passar(&mut nitidez, 700, inicio, 0, 6);
        assert_eq!(nitidez.descidas_seguidas(), 2); // 1290 -> 967 -> 0
        passar(&mut nitidez, 3500, inicio, 50, 60);
        assert!(nitidez.trocou_de_tela(3500 * MB, inicio + segundos(132)));
        assert_eq!(nitidez.descidas_seguidas(), 0);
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
