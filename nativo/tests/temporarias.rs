//! As imagens temporárias de um quadro cheio de efeitos não podem continuar ocupando memória depois dele.
//! Precisa de uma placa de vídeo.

use ruffle_render::backend::RenderBackend;
use ruffle_render::commands::{CommandHandler, CommandList, RenderBlendMode};
use ruffle_render::matrix::Matrix;
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::{take_pooled_texture_peak, wgpu};
use swf::{BlendMode, Color};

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
    let mut desenho =
        WgpuRenderBackend::for_offscreen((LARGURA, ALTURA), wgpu::Backends::PRIMARY, wgpu::PowerPreference::HighPerformance).unwrap();
    quadro(&mut desenho, 20);
    let cheio = take_pooled_texture_peak() / TELA;
    println!("20 efeitos: {cheio} imagens do tamanho da tela");
    assert!(cheio >= 20, "{cheio}");

    for _ in 0..60 {
        quadro(&mut desenho, 2);
    }
    take_pooled_texture_peak();
    quadro(&mut desenho, 2);
    let calmo = take_pooled_texture_peak() / TELA;
    println!("depois, com 2 efeitos: {calmo}");
    assert!(calmo <= 4, "{calmo}");
}
