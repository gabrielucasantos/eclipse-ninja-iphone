//! Prova no computador: abre o jogo sem conta e sem janela, e grava a tela em PNG.
//! Uso: prova <pasta dos arquivos> <pasta das imagens> <segundos>

use nativo::jogo::{Jogo, Toque};
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::target::TextureTarget;
use ruffle_render_wgpu::wgpu;
use std::any::Any;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, arquivos, imagens, segundos] = &args[..] else {
        return Err("uso: prova <arquivos> <imagens> <segundos>".into());
    };
    let imagens = Path::new(imagens);
    nativo::registrar_em(&imagens.join("registro.txt"));
    let app = nativo::App::novo(arquivos.into())?;
    let antes = Instant::now();
    let pronto = app.rede.block_on(app.preparar(app.sessao_de_teste()))?;
    println!("preparado em {:?}", antes.elapsed());
    let tamanho = (1298, 600);
    let desenho =
        WgpuRenderBackend::for_offscreen(tamanho, wgpu::Backends::PRIMARY, wgpu::PowerPreference::HighPerformance)
            .map_err(|e| e.to_string())?;
    let (mut jogo, som) = Jogo::abrir(
        app.rede.handle().clone(),
        pronto.publicacao,
        pronto.sessao,
        pronto.fontes,
        Box::new(desenho),
        tamanho,
    )?;
    let fim: u64 = segundos.parse().map_err(|_| "segundos inválidos")?;
    let (inicio, mut foto, mut pior) = (Instant::now(), 0, Duration::ZERO);
    let mut audio = vec![0f32; 1470];
    while inicio.elapsed().as_secs() < fim {
        let quadro = Instant::now();
        jogo.quadro();
        som.mix::<f32>(&mut audio);
        pior = pior.max(quadro.elapsed());
        if inicio.elapsed().as_secs() >= foto {
            let player = jogo.player.lock().unwrap();
            let desenho = <dyn Any>::downcast_ref::<WgpuRenderBackend<TextureTarget>>(player.renderer());
            if let Some(imagem) = desenho.and_then(WgpuRenderBackend::capture_frame) {
                imagem.save(imagens.join(format!("tela-{foto:03}.png"))).map_err(|e| e.to_string())?;
            }
            drop(player);
            println!(
                "{foto:3}s quadros {} pior {pior:?} baixados {} do disco {} motor {} MB imagens {} MB caiu {} ({}) teclado {}",
                jogo.quadros,
                app.armazem.baixados.load(Relaxed),
                app.armazem.do_aparelho.load(Relaxed),
                ruffle_core::heap::live_bytes() >> 20,
                ruffle_core::heap::texture_bytes() >> 20,
                jogo.conexao.caiu.load(Relaxed),
                jogo.conexao.codigo.load(Relaxed),
                jogo.quer_teclado(),
            );
            pior = Duration::ZERO;
            foto += 5;
            jogo.toque(Toque::Comecou, 649.0, 300.0);
            jogo.toque(Toque::Terminou, 649.0, 300.0);
        }
        std::thread::sleep(Duration::from_millis(16).saturating_sub(quadro.elapsed()));
    }
    Ok(())
}
