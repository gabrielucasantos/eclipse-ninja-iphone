//! O que é igual nos links e nos tesouros: peças em lugares, tiradas e postas uma por uma.

/// O número do ninja na conta, o lugar nele e a peça.
pub type Encaixe = (u32, u32, u64);

/// O que falta fazer primeiro; `true` é pôr. Esvazia o lugar e solta a peça de onde ela está antes de pôr, e termina um
/// lugar antes de ir ao outro: se parar no meio, falta pouco.
pub fn proximo(agora: &[Encaixe], alvo: &[Encaixe]) -> Option<(bool, Encaixe)> {
    if let Some(falta) = alvo.iter().find(|encaixe| !agora.contains(encaixe)) {
        let atrapalha = agora.iter().find(|outro| (outro.0, outro.1) == (falta.0, falta.1) || outro.2 == falta.2);
        return Some(atrapalha.map_or((true, *falta), |outro| (false, *outro)));
    }
    agora.iter().find(|encaixe| !alvo.contains(encaixe)).map(|encaixe| (false, *encaixe))
}

pub fn feito(agora: &mut Vec<Encaixe>, (por, encaixe): (bool, Encaixe)) {
    if por { agora.push(encaixe) } else { agora.retain(|outro| *outro != encaixe) }
}

/// Se os dois são iguais, em qualquer ordem.
pub fn iguais(um: &[Encaixe], outro: &[Encaixe]) -> bool {
    um.len() == outro.len() && um.iter().all(|encaixe| outro.contains(encaixe))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chega_ao_alvo_sem_usar_uma_peca_duas_vezes() {
        let mut agora = vec![(0, 0, 1), (0, 1, 2), (5, 0, 3), (7, 0, 9)];
        let alvo = [(0, 0, 3), (0, 1, 2), (5, 0, 1), (5, 1, 4)];
        let mut passos = 0;
        while let Some((por, encaixe)) = proximo(&agora, &alvo) {
            if por {
                assert!(agora.iter().all(|outro| outro.2 != encaixe.2 && (outro.0, outro.1) != (encaixe.0, encaixe.1)));
            }
            feito(&mut agora, (por, encaixe));
            passos += 1;
            assert!(passos < 10);
        }
        assert!(iguais(&agora, &alvo));
        assert_eq!(passos, 6);
    }
}
