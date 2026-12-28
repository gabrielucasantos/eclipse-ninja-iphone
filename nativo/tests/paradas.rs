//! As imagens que vêm dentro dos SWF saem da placa de vídeo quando ficam paradas, e voltam iguais.
//! Precisa de uma placa de vídeo.

use flate2::{Compression, write::ZlibEncoder};
use ruffle_core::{Player, PlayerBuilder, tag_utils::SwfMovieData};
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::target::TextureTarget;
use ruffle_render_wgpu::wgpu;
use std::any::Any;
use std::io::Write;
use std::time::Duration;
use swf::*;

const LADO: u16 = 1024;
const MB: u64 = 1 << 20;

/// Uma imagem de 4 MB que preenche um desenho do mesmo tamanho.
fn filme() -> SwfMovieData {
    let mut pontos = ZlibEncoder::new(Vec::new(), Compression::fast());
    for i in 0..u32::from(LADO) * u32::from(LADO) {
        pontos.write_all(&[255, (i % 251) as u8, (i / 1024 % 241) as u8, (i % 13 * 19) as u8]).unwrap();
    }
    let pontos = pontos.finish().unwrap();
    let imagem = DefineBitsLossless {
        version: 2,
        id: 1,
        format: BitmapFormat::Rgb32,
        width: LADO,
        height: LADO,
        data: pontos.as_slice(),
    };
    let lado = Twips::from_pixels(f64::from(LADO));
    let reta = |dx, dy| ShapeRecord::StraightEdge { delta: PointDelta::new(dx, dy) };
    let inicio = StyleChangeData {
        move_to: Some(Point::ZERO),
        fill_style_0: None,
        fill_style_1: Some(1),
        line_style: None,
        new_styles: None,
    };
    let limites = Rectangle { x_min: Twips::ZERO, x_max: lado, y_min: Twips::ZERO, y_max: lado };
    let preenchimento = FillStyle::Bitmap {
        id: 1,
        matrix: Matrix::scale(Fixed16::from_f32(20.0), Fixed16::from_f32(20.0)),
        is_smoothed: false,
        is_repeating: false,
    };
    let desenho = Shape {
        version: 3,
        id: 2,
        shape_bounds: limites.clone(),
        edge_bounds: limites,
        flags: ShapeFlag::empty(),
        styles: ShapeStyles { fill_styles: vec![preenchimento], line_styles: vec![] },
        shape: vec![
            ShapeRecord::StyleChange(Box::new(inicio)),
            reta(lado, Twips::ZERO),
            reta(Twips::ZERO, lado),
            reta(-lado, Twips::ZERO),
            reta(Twips::ZERO, -lado),
        ],
    };
    let lugar = PlaceObject {
        version: 2,
        action: PlaceObjectAction::Place(2),
        depth: 1,
        matrix: Some(Matrix::IDENTITY),
        color_transform: None,
        ratio: None,
        name: None,
        clip_depth: None,
        class_name: None,
        filters: None,
        background_color: None,
        blend_mode: None,
        clip_actions: None,
        has_image: false,
        is_bitmap_cached: None,
        is_visible: None,
        amf_data: None,
    };
    let partes = [
        Tag::DefineBitsLossless(imagem),
        Tag::DefineShape(Box::new(desenho)),
        Tag::PlaceObject(Box::new(lugar)),
        Tag::ShowFrame,
    ];
    let mut cabecalho = Header::default_with_swf_version(20);
    cabecalho.stage_size = Rectangle { x_min: Twips::ZERO, x_max: lado, y_min: Twips::ZERO, y_max: lado };
    let mut swf = Vec::new();
    write_swf(&cabecalho, &partes, &mut swf).unwrap();
    SwfMovieData::from_data(&swf, "file:///paradas.swf".into(), None, None).unwrap()
}

fn placa(player: &Player) -> &WgpuRenderBackend<TextureTarget> {
    <dyn Any>::downcast_ref(player.renderer()).unwrap()
}

fn foto(player: &mut Player) -> Vec<u8> {
    player.render();
    placa(player).capture_frame().unwrap().into_raw()
}

#[test]
fn imagem_embutida_sai_da_placa_e_volta_igual() {
    let lado = u32::from(LADO);
    let desenho =
        WgpuRenderBackend::for_offscreen((lado, lado), wgpu::Backends::PRIMARY, wgpu::PowerPreference::HighPerformance).unwrap();
    let player =
        PlayerBuilder::new().with_renderer(desenho).with_movie(filme()).with_viewport_dimensions(lado, lado, 1.0).build();
    let mut player = player.lock().unwrap();
    player.run_frame();
    let antes = foto(&mut player);
    assert!(antes.chunks(4).any(|ponto| ponto != &antes[..4]), "a imagem não apareceu");
    let imagens = ruffle_core::heap::texture_bytes();
    assert_eq!(imagens, 4 * MB as usize);

    // Uma imagem que apareceu há pouco fica.
    assert_eq!(player.release_idle_textures(Duration::ZERO, Duration::from_secs(60)), 0);

    // Os pontos vão embora de verdade, e não só da conta.
    let ocupado = |player: &Player| {
        let aparelho = placa(player).device();
        aparelho.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        Some(aparelho.generate_allocator_report()?.total_allocated_bytes / MB)
    };
    let cheia = ocupado(&player);
    assert_eq!(player.release_idle_textures(Duration::ZERO, Duration::ZERO), imagens);
    assert_eq!(ruffle_core::heap::texture_bytes(), 0);
    let vazia = ocupado(&player);
    println!("na placa: {cheia:?} MB, depois {vazia:?} MB");
    if let (Some(cheia), Some(vazia)) = (cheia, vazia) {
        assert!(cheia - vazia >= 4, "{cheia} {vazia}");
    }

    assert!(foto(&mut player) == antes, "a imagem voltou diferente");
    assert_eq!(ruffle_core::heap::texture_bytes(), imagens);
}
