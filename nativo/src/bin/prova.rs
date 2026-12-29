//! Prova no computador: abre o jogo sem janela e grava a tela em PNG. Com EN_USUARIO, EN_SENHA e EN_SERVIDOR
//! (0 ou 1) no ambiente, entra na conta e só observa; sem eles, abre sem conta.
//! EN_TAMANHO muda a tela: largura, altura e pontos reais da altura (padrão 1420,750,1290).
//! Com EN_COMP, depois desse tanto de segundos pede o que a melhor comp precisa, sem abrir tela nenhuma, e grava
//! as cinco abas em comp.txt.
//! Com EN_FUNDO, passa 8 segundos em segundo plano no meio.
//! Uso: prova <pasta dos arquivos> <pasta das imagens> <segundos>

use nativo::comp;
use nativo::jogo::{Jogo, Tamanho};
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::target::TextureTarget;
use ruffle_render_wgpu::wgpu;
use std::any::Any;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

async fn comps(jogo: &mut Jogo) -> Result<String, String> {
    let conta = jogo.conta(comp::Aba::Pvp);
    let mut texto = format!("{conta:#?}\n");
    let mut arquivos = Vec::new();
    for caminho in comp::ARQUIVOS {
        arquivos.push(jogo.publicacao.atender(caminho, 0).await?.ok_or("O jogo não publica mais as fichas.")?);
    }
    let mut fichas = comp::Fichas::ler(std::array::from_fn(|i| arquivos[i].as_slice()))?;
    let album = jogo.publicacao.atender(comp::evoluir::ALBUM, 0).await?;
    let loja = jogo.publicacao.atender(comp::evoluir::LOJA, 0).await?;
    fichas.ler_origens(&album.unwrap_or_default(), &loja.unwrap_or_default())?;
    for aba in [0, 1, 2, 3, 4, 6] {
        let antes = Instant::now();
        let montagem = comp::montar(&fichas, conta.clone(), comp::Aba::nova(aba), &|| false);
        texto += &format!("== aba {aba} em {:?}\n{montagem:#?}\n", antes.elapsed());
    }
    Ok(texto)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, arquivos, imagens, segundos] = &args[..] else {
        return Err("uso: prova <arquivos> <imagens> <segundos>".into());
    };
    let imagens = Path::new(imagens);
    nativo::registrar_em(&imagens.join("registro.txt"));
    let app = nativo::App::novo(arquivos.into())?;
    let antes = Instant::now();
    let variavel = |nome| std::env::var(nome).ok();
    let sessao = match (variavel("EN_USUARIO"), variavel("EN_SENHA")) {
        (Some(usuario), Some(senha)) => {
            let servidor = variavel("EN_SERVIDOR").and_then(|s| s.parse().ok()).unwrap_or(0);
            app.rede.block_on(app.entrar(servidor, usuario, senha))?
        }
        _ => app.sessao_de_teste(),
    };
    let pronto = app.rede.block_on(app.preparar(sessao, |feito, total| println!("entrada: {feito} de {total}")))?;
    println!("preparado em {:?}", antes.elapsed());
    let medidas = variavel("EN_TAMANHO").unwrap_or("1420,750,1290".into());
    let medidas: Vec<u32> = medidas.split(',').filter_map(|m| m.parse().ok()).collect();
    let [largura, altura, pontos] = medidas[..] else { return Err("EN_TAMANHO inválido".into()) };
    let tamanho = Tamanho { largura, altura, pontos };
    let dimensoes = tamanho.dimensoes(1.0);
    let desenho =
        WgpuRenderBackend::for_offscreen((dimensoes.width, dimensoes.height), wgpu::Backends::PRIMARY, wgpu::PowerPreference::HighPerformance)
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
    let mut estava_de_fundo = false;
    let mut comp = variavel("EN_COMP").and_then(|s| s.parse::<u64>().ok());
    let mut pedindo = false;
    let mut volume = 0f32;
    let mut audio = vec![0f32; 1470];
    while inicio.elapsed().as_secs() < fim {
        let quadro = Instant::now();
        let de_fundo = variavel("EN_FUNDO").is_some() && (8..16).contains(&inicio.elapsed().as_secs());
        if de_fundo != estava_de_fundo {
            estava_de_fundo = de_fundo;
            jogo.segundo_plano(de_fundo);
            foto = foto.max(16);
        }
        jogo.quadro();
        if comp.is_some_and(|quando| inicio.elapsed().as_secs() >= quando) {
            if !std::mem::replace(&mut pedindo, true) {
                jogo.pedir(nativo::comp::Aba::Pvp);
            }
            if let Some(andamento) = jogo.andar_pedidos() {
                println!("{:3}s {andamento}", inicio.elapsed().as_secs());
                std::thread::sleep(Duration::from_millis(100));
            } else {
                comp = None;
                let texto = app.rede.block_on(comps(&mut jogo))?;
                std::fs::write(imagens.join("comp.txt"), texto).map_err(|e| e.to_string())?;
                println!("{:3}s comp pronta", inicio.elapsed().as_secs());
            }
        }
        som.mix::<f32>(&mut audio);
        volume = audio.iter().fold(volume, |maior, a| maior.max(a.abs()));
        pior = pior.max(quadro.elapsed());
        if inicio.elapsed().as_secs() >= foto {
            let player = jogo.player.lock().unwrap();
            let desenho = <dyn Any>::downcast_ref::<WgpuRenderBackend<TextureTarget>>(player.renderer());
            if let Some(imagem) = desenho.and_then(WgpuRenderBackend::capture_frame) {
                imagem.save(imagens.join(format!("tela-{foto:03}.png"))).map_err(|e| e.to_string())?;
            }
            drop(player);
            println!(
                "{foto:3}s quadros {} envios {} pior {pior:?} baixados {} do disco {} motor {} MB imagens {} MB caiu {} ({}) teclado {} som {volume:.3} lógica {:?} desenho {:?} limpeza {} ms",
                jogo.quadros,
                ruffle_render_wgpu::submissions(),
                app.armazem.baixados.load(Relaxed),
                app.armazem.do_aparelho.load(Relaxed),
                ruffle_core::heap::live_bytes() >> 20,
                ruffle_core::heap::texture_bytes() >> 20,
                jogo.conexao.caiu.load(Relaxed),
                jogo.conexao.codigo.load(Relaxed),
                jogo.quer_teclado(),
                jogo.logica,
                jogo.desenho,
                ruffle_core::heap::collection_millis(),
            );
            pior = Duration::ZERO;
            foto += 5;
        }
        std::thread::sleep(Duration::from_millis(if de_fundo { 1000 } else { 16 }).saturating_sub(quadro.elapsed()));
    }
    Ok(())
}
