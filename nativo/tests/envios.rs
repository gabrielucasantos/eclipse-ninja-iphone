//! Cada envio à placa de vídeo e, no Metal, cada command buffer ocupam memória do sistema que nenhuma conta de
//! imagens mostra. Uma rajada deles somava mais de 2 GB em um segundo, e o iOS fechava o app.
//! Precisa de uma placa de vídeo.

use ruffle_render::backend::RenderBackend;
use ruffle_render::bitmap::{Bitmap, BitmapFormat, BitmapHandle, PixelRegion, PixelSnapping};
use ruffle_render::commands::{CommandHandler, CommandList};
use ruffle_render::transform::Transform;
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::target::TextureTarget;
use ruffle_render_wgpu::{submissions, wgpu};
use std::sync::Mutex;
use ruffle_render::quality::StageQuality;
use swf::Color;

/// A conta dos envios é do processo inteiro: um teste por vez.
static UM_POR_VEZ: Mutex<()> = Mutex::new(());

const LADO: u32 = 64;

fn placa() -> WgpuRenderBackend<TextureTarget> {
    WgpuRenderBackend::for_offscreen((1300, 600), wgpu::Backends::PRIMARY, wgpu::PowerPreference::HighPerformance).unwrap()
}

fn imagem(cor: u8) -> Bitmap<'static> {
    Bitmap::new(LADO, LADO, BitmapFormat::Rgba, [cor, cor, cor, 255].repeat((LADO * LADO) as usize))
}

fn toda() -> PixelRegion {
    PixelRegion::for_whole_size(LADO, LADO)
}

/// Desenha uma imagem na outra, como o `BitmapData.draw` do jogo.
fn desenhar(placa: &mut WgpuRenderBackend<TextureTarget>, de: &BitmapHandle, em: &BitmapHandle) -> Box<dyn ruffle_render::bitmap::SyncHandle> {
    let mut comandos = CommandList::new();
    comandos.render_bitmap(de.clone(), Transform::default(), false, PixelSnapping::Never, toda());
    placa.render_offscreen(em.clone(), comandos, StageQuality::Low, toda()).unwrap()
}

#[test]
fn atualizar_imagens_nao_faz_um_envio_para_cada() {
    let _vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut placa = placa();
    let imagens: Vec<_> = (0..300).map(|_| placa.register_bitmap(imagem(0)).unwrap()).collect();
    placa.submit_frame(Color::BLACK, CommandList::new(), vec![]);
    let antes = submissions();
    for uma in &imagens {
        placa.update_texture(uma, imagem(9), toda()).unwrap();
    }
    let envios = submissions() - antes;
    println!("envios em 300 imagens: {envios}");
    assert!(envios <= 2, "{envios}");
}

#[test]
fn o_que_ja_foi_desenhado_nao_ve_a_imagem_nova() {
    let _vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut placa = placa();
    let origem = placa.register_bitmap(imagem(10)).unwrap();
    let [antes, depois] = [0, 0].map(|cor| placa.register_bitmap(imagem(cor)).unwrap());
    let primeiro = desenhar(&mut placa, &origem, &antes);
    placa.update_texture(&origem, imagem(200), toda()).unwrap();
    placa.update_texture(&origem, imagem(100), toda()).unwrap();
    let segundo = desenhar(&mut placa, &origem, &depois);
    for (leitura, certo) in [(primeiro, 10), (segundo, 100)] {
        let mut lido = 0;
        placa.resolve_sync_handle(leitura, Box::new(|pontos, _| lido = pontos[0])).unwrap();
        assert_eq!(lido, certo);
    }
}

/// O que o sistema cobra do processo, em MB: a mesma conta que o iOS usa para fechar um app.
#[cfg(target_vendor = "apple")]
fn cobrado() -> u64 {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, versao: i32, saida: *mut u64) -> i32;
    }
    // rusage_info_v0: 16 bytes de identificação e nove números; o oitavo é o phys_footprint.
    let mut uso = [0u64; 32];
    // SAFETY: a versão 0 cabe com sobra em `uso`.
    assert_eq!(unsafe { proc_pid_rusage(std::process::id() as i32, 0, uso.as_mut_ptr()) }, 0);
    uso[9] >> 20
}

/// Com um command buffer para cada passo, 800 passos ocupavam 1841 MB (gfx-rs/wgpu, issue 10494).
#[cfg(target_vendor = "apple")]
#[test]
fn muitos_passos_em_um_envio_cabem_na_memoria() {
    let _vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let placa = placa();
    let imagem = placa.device().create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: LADO, height: LADO, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let vista = imagem.create_view(&Default::default());
    let antes = cobrado();
    let mut comandos = placa.device().create_command_encoder(&Default::default());
    for _ in 0..800 {
        comandos.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &vista,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                depth_slice: None,
            })],
            ..Default::default()
        });
    }
    let pronto = comandos.finish();
    let ocupado = cobrado().saturating_sub(antes);
    println!("800 passos: {ocupado} MB");
    drop(pronto);
    assert!(ocupado < 300, "{ocupado} MB");
}
