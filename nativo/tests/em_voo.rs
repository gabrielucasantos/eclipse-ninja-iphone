//! O desenho não pode se adiantar tanto à placa de vídeo que as imagens temporárias de vários quadros
//! fiquem na memória ao mesmo tempo: elas só são devolvidas quando a placa termina de usá-las.
//! Precisa de uma placa de vídeo.

use ruffle_render::backend::{BitmapCacheEntry, RenderBackend};
use ruffle_render::bitmap::BitmapHandle;
use ruffle_render::commands::{CommandHandler, CommandList};
use ruffle_render::filters::Filter;
use ruffle_render::matrix::Matrix;
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::target::TextureTarget;
use ruffle_render_wgpu::{created_texture_bytes, take_pooled_texture_peak, wgpu};
use std::num::NonZeroU32;
use std::sync::Mutex;
use swf::{BlurFilter, BlurFilterFlags, Color, Fixed16};

/// As contas das imagens são do processo inteiro: um teste por vez.
static UM_POR_VEZ: Mutex<()> = Mutex::new(());

const LADO: u32 = 1024;
const OBJETOS: usize = 12;
const MB: u64 = 1 << 20;

/// `None` onde a placa não faz esse relatório, como no Metal.
fn na_placa(desenho: &WgpuRenderBackend<TextureTarget>) -> Option<u64> {
    Some(desenho.device().generate_allocator_report()?.total_allocated_bytes / MB)
}

fn quadro(desenho: &mut WgpuRenderBackend<TextureTarget>, objetos: &[BitmapHandle]) {
    let filtrados = objetos
        .iter()
        .map(|objeto| {
            let mut commands = CommandList::new();
            commands.draw_rect(Color::WHITE, Matrix::scale(500.0, 500.0));
            let blur = BlurFilter {
                blur_x: Fixed16::from_f32(60.0),
                blur_y: Fixed16::from_f32(60.0),
                flags: BlurFilterFlags::from_passes(15),
            };
            BitmapCacheEntry { handle: objeto.clone(), commands, clear: Color::BLACK, filters: vec![Filter::BlurFilter(blur)] }
        })
        .collect();
    desenho.submit_frame(Color::BLACK, CommandList::new(), filtrados);
}

#[test]
fn as_temporarias_de_varios_quadros_nao_se_acumulam() {
    let _vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut desenho =
        WgpuRenderBackend::for_offscreen((1300, 600), wgpu::Backends::PRIMARY, wgpu::PowerPreference::HighPerformance).unwrap();
    // Tamanhos diferentes: assim um objeto não aproveita a imagem temporária do outro, como no jogo.
    let objetos: Vec<_> = (0..OBJETOS as u32)
        .map(|i| {
            let lado = NonZeroU32::new(LADO + i).unwrap();
            desenho.create_empty_texture(lado, lado).unwrap()
        })
        .collect();
    let Some(antes) = na_placa(&desenho) else {
        assert!(cfg!(target_vendor = "apple"), "sem relatório da placa");
        println!("sem relatório da placa: não medido");
        return;
    };
    take_pooled_texture_peak();
    let mut maior = 0;
    for _ in 0..40 {
        quadro(&mut desenho, &objetos);
        maior = maior.max(na_placa(&desenho).unwrap().saturating_sub(antes));
    }
    let contadas = take_pooled_texture_peak() as u64 / MB;
    println!("contadas: {contadas} MB; de verdade na placa: {maior} MB");
    assert!(maior <= contadas + 200, "contadas: {contadas} MB; na placa: {maior} MB");
}

/// O iOS demora a receber de volta a memória de uma imagem jogada fora. Refazer as mesmas a cada quadro
/// deixava centenas de MB presos.
#[test]
fn um_quadro_igual_ao_anterior_nao_cria_imagens() {
    let _vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut desenho =
        WgpuRenderBackend::for_offscreen((1300, 600), wgpu::Backends::PRIMARY, wgpu::PowerPreference::HighPerformance).unwrap();
    let lado = |i: u32| NonZeroU32::new(300 + i).unwrap();
    let objetos: Vec<_> = (0..4).map(|i| desenho.create_empty_texture(lado(i), lado(i)).unwrap()).collect();
    for _ in 0..3 {
        quadro(&mut desenho, &objetos);
    }
    let antes = created_texture_bytes();
    for _ in 0..10 {
        quadro(&mut desenho, &objetos);
    }
    let criadas = (created_texture_bytes() - antes) as u64 / 1024;
    println!("criadas em 10 quadros iguais: {criadas} KB");
    assert_eq!(criadas, 0);

    // O que o quadro seguinte não usa vai embora.
    take_pooled_texture_peak();
    for _ in 0..3 {
        quadro(&mut desenho, &objetos[..1]);
        take_pooled_texture_peak();
    }
    let um = take_pooled_texture_peak();
    quadro(&mut desenho, &objetos);
    let todos = take_pooled_texture_peak();
    println!("com um objeto: {} KB; com quatro: {} KB", um / 1024, todos / 1024);
    // A imagem da tela conta nos dois.
    assert!(todos - um >= 3 * 300 * 300 * 4, "{um} {todos}");
}
