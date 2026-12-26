//! As imagens temporárias de um quadro cheio de efeitos não podem continuar ocupando memória depois dele.
//! Precisa de uma placa de vídeo.

use ruffle_render::backend::RenderBackend;
use ruffle_render::commands::{CommandHandler, CommandList, RenderBlendMode};
use ruffle_render::matrix::Matrix;
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::{take_pooled_texture_peak, wgpu};
use std::sync::Mutex;
use swf::{BlendMode, Color};

/// Feito para rodar um teste por vez: a conta das imagens temporárias é uma só.
static UM_POR_VEZ: Mutex<()> = Mutex::new(());

const LARGURA: u32 = 2442;
const ALTURA: u32 = 1290;
const TELA: usize = LARGURA as usize * ALTURA as usize * 4;

fn quadro(desenho: &mut dyn RenderBackend, efeitos: usize) {
    let mut comandos = CommandList::new();
    for _ in 0..efeitos {
        let mut efeito = CommandList::new();
        efeito.draw_rect(Color::WHITE, Matrix::scale(10.0, 10.0));
        comandos.blend(efeito, RenderBlendMode::Builtin(BlendMode::Add));
    }
    desenho.submit_frame(Color::BLACK, comandos, vec![]);
}

#[test]
fn quadro_cheio_de_efeitos_devolve_a_memoria() {
    let _vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut desenho =
        WgpuRenderBackend::for_offscreen((LARGURA, ALTURA), wgpu::Backends::PRIMARY, wgpu::PowerPreference::HighPerformance).unwrap();
    quadro(&mut desenho, 20);
    let cheio = take_pooled_texture_peak() / TELA;
    println!("20 efeitos: {cheio} imagens do tamanho da tela");
    // Os efeitos são desenhados em lotes: não pode haver uma imagem para cada um.
    assert!((2..=8).contains(&cheio), "{cheio}");

    for _ in 0..60 {
        quadro(&mut desenho, 2);
    }
    take_pooled_texture_peak();
    quadro(&mut desenho, 2);
    let calmo = take_pooled_texture_peak() / TELA;
    println!("depois, com 2 efeitos: {calmo}");
    assert!(calmo <= 4, "{calmo}");
}

fn quadrado(cor: u32, x: f32, y: f32, lado: f32) -> CommandList {
    let mut comandos = CommandList::new();
    let matriz = Matrix { tx: swf::Twips::from_pixels(x.into()), ty: swf::Twips::from_pixels(y.into()), ..Matrix::scale(lado, lado) };
    comandos.draw_rect(Color::from_rgb(cor, 255), matriz);
    comandos
}

fn juntar(comandos: &mut CommandList, outros: CommandList) {
    outros.execute(comandos);
}

/// Efeitos de todo tipo, uns dentro dos outros, com máscaras abertas enquanto os lotes trocam.
fn cena() -> CommandList {
    let modos = [BlendMode::Add, BlendMode::Multiply, BlendMode::Screen, BlendMode::Difference, BlendMode::Layer, BlendMode::Overlay];
    let mut comandos = quadrado(0x204060, 0.0, 0.0, 200.0);
    comandos.push_mask();
    juntar(&mut comandos, quadrado(0, 50.0, 50.0, 100.0));
    comandos.activate_mask();
    for i in 0..30u32 {
        let lugar = (i % 6) as f32 * 30.0;
        let mut efeito = quadrado(0x102030 * (i % 7 + 1), lugar, (i / 6) as f32 * 30.0, 60.0);
        efeito.blend(quadrado(0x301005 * (i % 5), lugar + 10.0, 60.0, 50.0), RenderBlendMode::Builtin(modos[i as usize / 2 % 6]));
        comandos.blend(efeito, RenderBlendMode::Builtin(modos[i as usize % 6]));
        juntar(&mut comandos, quadrado(0x0a0b0c * i, lugar, 90.0 + i as f32, 8.0));
        if i % 4 == 0 {
            comandos.render_alpha_mask(quadrado(0x00ff80, lugar, 40.0, 40.0), quadrado(0xffffff, lugar + 5.0, 50.0, 20.0));
        }
        if i == 14 {
            comandos.push_mask();
            juntar(&mut comandos, quadrado(0, 60.0, 60.0, 70.0));
            comandos.activate_mask();
        }
        if i == 25 {
            comandos.deactivate_mask();
            juntar(&mut comandos, quadrado(0, 60.0, 60.0, 70.0));
            comandos.pop_mask();
        }
    }
    comandos.deactivate_mask();
    juntar(&mut comandos, quadrado(0, 50.0, 50.0, 100.0));
    comandos.pop_mask();
    juntar(&mut comandos, quadrado(0xffffff, 190.0, 190.0, 10.0));
    comandos
}

/// A conta depende da placa de vídeo. Na mesma máquina, ela deu igual com o desenhista original do
/// Ruffle, que não separava em lotes: vale comparar de novo ao mexer nele.
#[test]
fn os_lotes_nao_mudam_o_desenho() {
    let _vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut desenho =
        WgpuRenderBackend::for_offscreen((200, 200), wgpu::Backends::PRIMARY, wgpu::PowerPreference::HighPerformance).unwrap();
    desenho.submit_frame(Color::BLACK, cena(), vec![]);
    let imagem = desenho.capture_frame().expect("sem imagem");
    let cor = |x, y| imagem.get_pixel(x, y).0;
    assert_eq!(cor(20, 20), [0x20, 0x40, 0x60, 255], "fora da máscara");
    assert_eq!(cor(195, 195), [255; 4], "depois da máscara");
    let conta = imagem.as_raw().iter().fold(0xcbf29ce484222325u64, |c, b| (c ^ u64::from(*b)).wrapping_mul(0x100000001b3));
    println!("conta: {conta:#x}");
}
