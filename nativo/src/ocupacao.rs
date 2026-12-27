//! Diz, no registro, do que é feita a memória do motor: imagens, arquivos, sons, código e objetos do jogo.
//! Os tamanhos são aproximados. Só observa, não solta nada.

use ruffle_core::{MemorySurvey, Player, Usage, heap};
use std::time::Duration;

/// A medição para o jogo enquanto dura: vale para ela o mesmo que para a busca em `carregadores`.
const OBJETOS: usize = 2_000_000;
const TEMPO: Duration = Duration::from_millis(900);
/// Quantas classes de objetos anotar.
const CLASSES: usize = 15;

pub struct Ocupacao {
    achado: MemorySurvey,
    motor: usize,
    imagens: usize,
}

pub fn medir(player: &mut Player) -> Ocupacao {
    // Antes, para não contar a memória da própria medição.
    let (motor, imagens) = (heap::live_bytes(), heap::pixel_bytes());
    Ocupacao { achado: player.memory_survey(OBJETOS, TEMPO), motor, imagens }
}

/// Uma linha com cada parte, da maior para a menor, e uma com as classes que mais ocupam.
pub fn linhas(ocupacao: &Ocupacao, levou: Duration) -> Vec<String> {
    let Ocupacao { achado, motor, imagens } = ocupacao;
    let parte = |nome, uso: Usage| (nome, uso.bytes, format!(" ({})", uso.count));
    let mut partes = vec![
        ("imagens", *imagens, String::new()),
        parte("arquivos", achado.movies),
        parte("sons", achado.sounds),
        parte("código", achado.code),
        parte("métodos", achado.methods),
        parte("classes", achado.classes),
        parte("tabelas das classes", achado.class_tables),
        parte("desenhos", achado.shapes),
        parte("peças de tela", achado.display_objects),
        parte("textos", achado.strings),
        parte("bytes soltos", achado.byte_arrays),
        parte("objetos", achado.objects),
    ];
    partes.sort_by_key(|(_, bytes, _)| std::cmp::Reverse(*bytes));
    let partes: Vec<_> = partes.iter().map(|(nome, bytes, quantos)| format!("{nome} {} MB{quantos}", bytes >> 20)).collect();
    // O que ainda espera limpeza, e o que a medição não sabe contar.
    let resto = motor.saturating_sub(imagens + achado.total());
    let classes: Vec<_> = achado.by_class.iter().take(CLASSES).map(|classe| {
        format!("{} {} KB ({})", classe.name, classe.usage.bytes >> 10, classe.usage.count)
    }).collect();
    vec![
        format!(
            "Ocupação: motor {} MB: {}; sem dono conhecido {} MB; levou {} ms{}",
            motor >> 20,
            partes.join(", "),
            resto >> 20,
            levou.as_millis(),
            if achado.complete { "" } else { ", medição incompleta" }
        ),
        format!("Ocupação dos objetos: {}", classes.join(", ")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruffle_core::ClassUsage;

    #[test]
    fn mede_cada_parte() {
        let player = crate::pedidos::tests::jogo_com(include_bytes!("../tests/ocupacao/ocupacao.abc"));
        let mut player = player.lock().unwrap();
        // Outros testes, ao mesmo tempo, também podem ter imagens.
        assert!(heap::pixel_bytes() >= 3000 * 2000 * 4);
        let achado = player.memory_survey(usize::MAX, Duration::MAX);
        assert!(achado.complete, "{achado:?}");
        let pecas = achado.by_class.iter().find(|classe| classe.name == "Peca").expect("Tem peças");
        assert_eq!(pecas.usage.count, 1000);
        // Três variáveis de 16 bytes, e o próprio objeto.
        let cada = pecas.usage.bytes / 1000;
        assert!((48 + 40..48 + 250).contains(&cada), "{cada}");
        assert_eq!(achado.byte_arrays, Usage { count: 1, bytes: 5_000_000 });
        assert!((200_000..1_000_000).contains(&achado.strings.bytes), "{:?}", achado.strings);
        assert!(achado.display_objects.count >= 50, "{:?}", achado.display_objects);
        for parte in [achado.movies, achado.code, achado.methods, achado.classes, achado.class_tables] {
            assert!(parte.count > 0 && parte.bytes > 0, "{achado:?}");
        }
        // Não mexe em nada, e a segunda vez vê o mesmo.
        assert_eq!(player.memory_survey(usize::MAX, Duration::MAX), achado);
        assert!(!player.memory_survey(3, Duration::MAX).complete);
        assert!(!player.memory_survey(usize::MAX, Duration::ZERO).complete);
    }

    #[test]
    fn escreve_da_maior_parte_para_a_menor() {
        let uso = |count, mb: usize| Usage { count, bytes: mb << 20 };
        let achado = MemorySurvey {
            movies: uso(3, 40),
            objects: uso(9, 2),
            complete: true,
            by_class: vec![ClassUsage { name: "Peca".into(), usage: Usage { count: 9, bytes: 2048 } }],
            ..Default::default()
        };
        let mut ocupacao = Ocupacao { achado, motor: 100 << 20, imagens: 30 << 20 };
        let escritas = linhas(&ocupacao, Duration::from_millis(12));
        assert!(escritas[0].starts_with("Ocupação: motor 100 MB: arquivos 40 MB (3), imagens 30 MB, objetos 2 MB (9), "), "{escritas:?}");
        assert!(escritas[0].ends_with("; sem dono conhecido 28 MB; levou 12 ms"), "{escritas:?}");
        assert_eq!(escritas[1], "Ocupação dos objetos: Peca 2 KB (9)");
        ocupacao.achado.complete = false;
        assert!(linhas(&ocupacao, Duration::ZERO)[0].ends_with("medição incompleta"));
    }
}
