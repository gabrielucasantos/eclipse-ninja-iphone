//! Vídeos do jogo. Os formatos antigos usam os decodificadores do Ruffle; o H.264, que ele não traz pronto,
//! usa o do próprio iPhone (VideoToolbox).

use ruffle_render::backend::RenderBackend;
use ruffle_render::bitmap::{BitmapHandle, BitmapInfo, PixelRegion};
use ruffle_video::VideoStreamHandle;
use ruffle_video::backend::VideoBackend;
use ruffle_video::error::Error;
use ruffle_video::frame::{EncodedFrame, FrameDependency};
use ruffle_video_software::decoder::{VideoDecoder, h263::H263Decoder, screen::ScreenVideoDecoder, vp6::Vp6Decoder};
use slotmap::SlotMap;
use std::time::{Duration, Instant};
use swf::{VideoCodec, VideoDeblocking};

/// O Ruffle não avisa quando um vídeo acaba. Depois deste tempo parado, a memória dele é solta.
const PARADO: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Videos {
    videos: SlotMap<VideoStreamHandle, Video>,
}

struct Video {
    tamanho: (u16, u16),
    codec: VideoCodec,
    filtro: VideoDeblocking,
    configuracao: Vec<u8>,
    decodificador: Option<Decodificador>,
    imagem: Option<(BitmapHandle, u32, u32)>,
    /// Instante do próximo quadro no vídeo, e quanto depois ele deve aparecer, em milissegundos.
    tempo: (i64, i32),
    usado: Instant,
}

enum Decodificador {
    Ruffle(Box<dyn VideoDecoder>),
    #[cfg(target_vendor = "apple")]
    H264(h264::H264),
}

impl Video {
    fn criar(&self) -> Result<Decodificador, Error> {
        Ok(Decodificador::Ruffle(match self.codec {
            VideoCodec::H263 => Box::new(H263Decoder::new(self.filtro)),
            VideoCodec::Vp6 => Box::new(Vp6Decoder::new(false, self.tamanho)),
            VideoCodec::Vp6WithAlpha => Box::new(Vp6Decoder::new(true, self.tamanho)),
            VideoCodec::ScreenVideo => Box::new(ScreenVideoDecoder::new()),
            #[cfg(target_vendor = "apple")]
            VideoCodec::H264 => return h264::H264::novo(&self.configuracao).map(Decodificador::H264),
            outro => return Err(Error::UnsupportedCodec(outro)),
        }))
    }

    fn decodificador(&mut self) -> Result<&mut Decodificador, Error> {
        if self.decodificador.is_none() {
            self.decodificador = Some(self.criar()?);
        }
        self.decodificador.as_mut().ok_or(Error::DecodingNotSupported)
    }
}

impl Videos {
    fn video(&mut self, video: VideoStreamHandle) -> Result<&mut Video, Error> {
        self.videos.get_mut(video).ok_or(Error::VideoStreamIsNotRegistered)
    }

    /// Solta o decodificador e a última imagem de quem está parado há mais de `PARADO`. Só roda quando algum
    /// vídeo está ativo (registrando ou decodificando outro): um único vídeo que acaba e nunca mais toca em
    /// nada não teria como disparar isto, já que nada mais chama o backend por ele.
    fn limpar_parados(&mut self) {
        for video in self.videos.values_mut().filter(|video| video.usado.elapsed() > PARADO) {
            video.decodificador = None;
            video.imagem = None;
        }
    }
}

impl VideoBackend for Videos {
    fn register_video_stream(
        &mut self,
        _: u32,
        tamanho: (u16, u16),
        codec: VideoCodec,
        filtro: VideoDeblocking,
    ) -> Result<VideoStreamHandle, Error> {
        self.limpar_parados();
        let mut video = Video {
            tamanho,
            codec,
            filtro,
            configuracao: Vec::new(),
            decodificador: None,
            imagem: None,
            tempo: (0, 0),
            usado: Instant::now(),
        };
        // O H.264 só pode começar quando chega a configuração.
        if cfg!(not(target_vendor = "apple")) || codec != VideoCodec::H264 {
            video.decodificador()?;
        }
        Ok(self.videos.insert(video))
    }

    fn configure_video_stream_decoder(&mut self, video: VideoStreamHandle, dados: &[u8]) -> Result<(), Error> {
        let video = self.video(video)?;
        if video.codec == VideoCodec::H264 && video.configuracao != dados {
            video.configuracao = dados.to_vec();
            video.decodificador = None;
            video.decodificador()?;
        }
        Ok(())
    }

    fn set_video_stream_time(&mut self, video: VideoStreamHandle, instante: i64, atraso: i32) {
        if let Ok(video) = self.video(video) {
            video.tempo = (instante, atraso);
        }
    }

    fn preload_video_stream_frame(
        &mut self,
        video: VideoStreamHandle,
        quadro: EncodedFrame<'_>,
    ) -> Result<FrameDependency, Error> {
        match self.video(video)?.decodificador()? {
            Decodificador::Ruffle(decodificador) => decodificador.preload_frame(quadro),
            #[cfg(target_vendor = "apple")]
            Decodificador::H264(_) => Ok(FrameDependency::Past),
        }
    }

    fn decode_video_stream_frame(
        &mut self,
        video: VideoStreamHandle,
        quadro: EncodedFrame<'_>,
        desenho: &mut dyn RenderBackend,
    ) -> Result<BitmapInfo, Error> {
        self.limpar_parados();
        let video = self.video(video)?;
        video.usado = Instant::now();
        let pronta = video.imagem.take();
        #[cfg(target_vendor = "apple")]
        let (instante, atraso) = video.tempo;
        let mostrar = |imagem: ruffle_render::bitmap::Bitmap<'_>| {
            let (width, height) = (imagem.width(), imagem.height());
            let handle = match pronta {
                Some((handle, largura, altura)) if (largura, altura) == (width, height) => {
                    desenho.update_texture(&handle, imagem, PixelRegion::for_whole_size(width, height))?;
                    handle
                }
                _ => desenho.register_bitmap(imagem)?,
            };
            Ok(BitmapInfo { handle, width, height })
        };
        let imagem = match video.decodificador()? {
            Decodificador::Ruffle(decodificador) => decodificador.decode_frame(quadro, mostrar)?,
            #[cfg(target_vendor = "apple")]
            Decodificador::H264(decodificador) => {
                let imagem = decodificador.decodificar(quadro.data, instante, atraso)?;
                mostrar(imagem)?
            }
        };
        video.imagem = Some((imagem.handle.clone(), imagem.width, imagem.height));
        Ok(imagem)
    }
}

/// Põe em ordem os quadros do H.264, que podem chegar fora da ordem em que aparecem.
#[cfg_attr(not(target_vendor = "apple"), allow(dead_code))]
struct Ordem<T> {
    /// Quadros que ainda não apareceram, com o instante de cada um.
    espera: Vec<(i64, T)>,
}

#[cfg_attr(not(target_vendor = "apple"), allow(dead_code))]
impl<T> Ordem<T> {
    /// Recebe um quadro e devolve o que deve aparecer em `agora`, se ele mudou.
    fn trocar(&mut self, agora: i64, mostrar_em: i64, quadro: T) -> Option<T> {
        // Um instante muito distante é de antes de o vídeo voltar ou pular.
        self.espera.retain(|(instante, _)| (instante - agora).abs() < 2000);
        self.espera.push((mostrar_em, quadro));
        self.espera.sort_by_key(|(instante, _)| *instante);
        let vencidos = self.espera.iter().filter(|(instante, _)| *instante <= agora).count();
        if vencidos > 1 {
            // Uma rajada venceu de uma vez (jogo travou um tempo); só o mais recente aparece, o resto é perdido.
            tracing::warn!("Vídeo: {} quadro(s) perdido(s) na reordenação", vencidos - 1);
        }
        self.espera.drain(..vencidos).next_back().map(|(_, quadro)| quadro)
    }
}

/// Separa os pedaços (NAL) de um quadro, cada um precedido pelo tamanho em `bytes` bytes.
#[cfg_attr(not(target_vendor = "apple"), allow(dead_code))]
fn pedacos(mut dados: &[u8], bytes: usize) -> Option<Vec<&[u8]>> {
    let mut saida = Vec::new();
    while !dados.is_empty() {
        let (tamanho, resto) = dados.split_at_checked(bytes)?;
        let tamanho = tamanho.iter().fold(0usize, |soma, b| (soma << 8) | usize::from(*b));
        let (pedaco, resto) = resto.split_at_checked(tamanho)?;
        saida.push(pedaco);
        dados = resto;
    }
    Some(saida)
}

/// Lê a configuração do H.264 (formato AVCC): bytes do tamanho de cada pedaço, e os parâmetros.
#[cfg_attr(not(target_vendor = "apple"), allow(dead_code))]
fn ler_configuracao(dados: &[u8]) -> Option<(usize, Vec<&[u8]>)> {
    let bytes = usize::from(dados.get(4)? & 3) + 1;
    let mut parametros = Vec::new();
    let mut resto = dados.get(5..)?;
    for mascara in [0x1f, 0xff] {
        let (quantos, depois) = resto.split_first()?;
        resto = depois;
        for _ in 0..quantos & mascara {
            let (tamanho, depois) = resto.split_at_checked(2)?;
            let tamanho = usize::from(u16::from_be_bytes([tamanho[0], tamanho[1]]));
            let (parametro, depois) = depois.split_at_checked(tamanho)?;
            parametros.push(parametro);
            resto = depois;
        }
    }
    Some((bytes, parametros))
}

#[cfg(target_vendor = "apple")]
pub mod h264 {
    use super::{Ordem, ler_configuracao, pedacos};
    use ruffle_render::bitmap::{Bitmap, BitmapFormat};
    use ruffle_video::error::Error;
    use std::ffi::{c_int, c_void};
    use std::ptr::{null, null_mut};

    type Ref = *const c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CMTime {
        value: i64,
        timescale: i32,
        flags: u32,
        epoch: i64,
    }

    #[repr(C)]
    struct Retorno {
        funcao: extern "C" fn(*mut c_void, *mut c_void, i32, u32, Ref, CMTime, CMTime),
        dono: *mut c_void,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFAllocatorNull: Ref;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFRelease(objeto: Ref);
        fn CFNumberCreate(alocador: Ref, tipo: isize, valor: *const c_void) -> Ref;
        fn CFDictionaryCreate(
            alocador: Ref,
            chaves: *const Ref,
            valores: *const Ref,
            quantos: isize,
            das_chaves: *const c_void,
            dos_valores: *const c_void,
        ) -> Ref;
    }

    #[link(name = "CoreMedia", kind = "framework")]
    unsafe extern "C" {
        fn CMVideoFormatDescriptionCreateFromH264ParameterSets(
            alocador: Ref,
            quantos: usize,
            parametros: *const *const u8,
            tamanhos: *const usize,
            bytes_do_tamanho: c_int,
            saida: *mut Ref,
        ) -> i32;
        fn CMBlockBufferCreateWithMemoryBlock(
            alocador: Ref,
            memoria: *mut c_void,
            tamanho: usize,
            alocador_da_memoria: Ref,
            origem: *const c_void,
            inicio: usize,
            quantos: usize,
            opcoes: u32,
            saida: *mut Ref,
        ) -> i32;
        fn CMSampleBufferCreateReady(
            alocador: Ref,
            dados: Ref,
            formato: Ref,
            amostras: isize,
            tempos: isize,
            tempo: *const c_void,
            tamanhos: isize,
            tamanho: *const usize,
            saida: *mut Ref,
        ) -> i32;
    }

    #[link(name = "CoreVideo", kind = "framework")]
    unsafe extern "C" {
        static kCVPixelBufferPixelFormatTypeKey: Ref;
        fn CVPixelBufferLockBaseAddress(imagem: Ref, opcoes: u64) -> i32;
        fn CVPixelBufferUnlockBaseAddress(imagem: Ref, opcoes: u64) -> i32;
        fn CVPixelBufferGetBaseAddress(imagem: Ref) -> *const u8;
        fn CVPixelBufferGetBytesPerRow(imagem: Ref) -> usize;
        fn CVPixelBufferGetWidth(imagem: Ref) -> usize;
        fn CVPixelBufferGetHeight(imagem: Ref) -> usize;
    }

    #[repr(C)]
    struct VImageBuffer {
        data: *mut c_void,
        height: usize,
        width: usize,
        row_bytes: usize,
    }

    #[link(name = "Accelerate", kind = "framework")]
    unsafe extern "C" {
        fn vImagePermuteChannels_ARGB8888(
            src: *const VImageBuffer,
            dest: *const VImageBuffer,
            permute_map: *const u8,
            flags: u32,
        ) -> isize;
    }

    #[link(name = "VideoToolbox", kind = "framework")]
    unsafe extern "C" {
        fn VTDecompressionSessionCreate(
            alocador: Ref,
            formato: Ref,
            decodificador: Ref,
            imagem: Ref,
            retorno: *const Retorno,
            saida: *mut Ref,
        ) -> i32;
        fn VTDecompressionSessionDecodeFrame(
            sessao: Ref,
            amostra: Ref,
            opcoes: u32,
            quadro: *mut c_void,
            situacao: *mut u32,
        ) -> i32;
        fn VTDecompressionSessionWaitForAsynchronousFrames(sessao: Ref) -> i32;
        fn VTDecompressionSessionInvalidate(sessao: Ref);
    }

    /// A sessão morre quando o app vai para o fundo.
    const SESSAO_INVALIDA: i32 = -12903;
    const BGRA: u32 = u32::from_be_bytes(*b"BGRA");
    const NUMERO_DE_32_BITS: isize = 3;
    const SO_LEITURA: u64 = 1;

    fn conferir(etapa: &str, codigo: i32) -> Result<(), Error> {
        if codigo == 0 { Ok(()) } else { Err(Error::DecoderError(format!("{etapa}: erro {codigo}").into())) }
    }

    /// Objeto do sistema, solto junto com o valor.
    struct Objeto(Ref);

    impl Objeto {
        /// `criar` recebe onde gravar um objeto que passa a ser nosso.
        fn novo(etapa: &str, criar: impl FnOnce(*mut Ref) -> i32) -> Result<Self, Error> {
            let mut objeto = null();
            conferir(etapa, criar(&mut objeto))?;
            if objeto.is_null() { conferir(etapa, -1)? }
            Ok(Self(objeto))
        }
    }

    impl Drop for Objeto {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) };
        }
    }

    struct Sessao(Objeto);

    impl Drop for Sessao {
        fn drop(&mut self) {
            unsafe { VTDecompressionSessionInvalidate(self.0.0) };
        }
    }

    struct Quadro {
        largura: u32,
        altura: u32,
        pontos: Vec<u8>,
    }

    /// O que `receber` entrega de volta: o erro do decodificador ou a imagem.
    type Entrega = Result<Option<Quadro>, i32>;

    pub struct H264 {
        bytes_do_tamanho: usize,
        formato: Objeto,
        sessao: Sessao,
        ordem: Ordem<Quadro>,
    }

    extern "C" fn receber(_: *mut c_void, quadro: *mut c_void, codigo: i32, _: u32, imagem: Ref, _: CMTime, _: CMTime) {
        // `decodificar_agora` passa o endereço de uma `Entrega` que continua viva até a sessão terminar o quadro.
        let entrega = unsafe { &mut *quadro.cast::<Entrega>() };
        *entrega = if codigo != 0 { Err(codigo) } else { Ok(unsafe { copiar(imagem) }) };
    }

    /// Copia a imagem do sistema, trocando a ordem das cores para a do Ruffle.
    unsafe fn copiar(imagem: Ref) -> Option<Quadro> {
        unsafe {
            if imagem.is_null() || CVPixelBufferLockBaseAddress(imagem, SO_LEITURA) != 0 {
                return None;
            }
            let (largura, altura) = (CVPixelBufferGetWidth(imagem), CVPixelBufferGetHeight(imagem));
            let (inicio, por_linha) = (CVPixelBufferGetBaseAddress(imagem), CVPixelBufferGetBytesPerRow(imagem));
            let tamanho = largura * altura * 4;
            let quadro = if inicio.is_null() || tamanho == 0 {
                None
            } else {
                let mut pontos = Vec::<u8>::with_capacity(tamanho);
                let origem =
                    VImageBuffer { data: inicio.cast_mut().cast(), height: altura, width: largura, row_bytes: por_linha };
                let destino = VImageBuffer {
                    data: pontos.as_mut_ptr().cast(),
                    height: altura,
                    width: largura,
                    row_bytes: largura * 4,
                };
                // BGRA -> RGBA: troca os canais 0 e 2, mantém 1 e 3.
                let erro = vImagePermuteChannels_ARGB8888(&origem, &destino, [2u8, 1, 0, 3].as_ptr(), 0);
                if erro == 0 {
                    // SAFETY: vImage escreveu os `tamanho` bytes inteiros, sem folga entre as linhas do destino.
                    pontos.set_len(tamanho);
                    Some(Quadro { largura: largura as u32, altura: altura as u32, pontos })
                } else {
                    None
                }
            };
            CVPixelBufferUnlockBaseAddress(imagem, SO_LEITURA);
            quadro
        }
    }

    impl Sessao {
        fn nova(formato: &Objeto) -> Result<Self, Error> {
            unsafe {
                let bgra = Objeto(CFNumberCreate(null(), NUMERO_DE_32_BITS, (&raw const BGRA_FIXO).cast()));
                let imagem = Objeto(CFDictionaryCreate(
                    null(),
                    &kCVPixelBufferPixelFormatTypeKey,
                    &bgra.0,
                    1,
                    &raw const kCFTypeDictionaryKeyCallBacks,
                    &raw const kCFTypeDictionaryValueCallBacks,
                ));
                let retorno = Retorno { funcao: receber, dono: null_mut() };
                Objeto::novo("Abrir o vídeo", |saida| {
                    VTDecompressionSessionCreate(null(), formato.0, null(), imagem.0, &retorno, saida)
                })
                .map(Self)
            }
        }
    }

    static BGRA_FIXO: u32 = BGRA;

    impl H264 {
        pub fn novo(configuracao: &[u8]) -> Result<Self, Error> {
            let (bytes_do_tamanho, parametros) =
                ler_configuracao(configuracao).ok_or_else(|| Error::DecoderError("Configuração inválida".into()))?;
            let enderecos: Vec<_> = parametros.iter().map(|p| p.as_ptr()).collect();
            let tamanhos: Vec<_> = parametros.iter().map(|p| p.len()).collect();
            let formato = Objeto::novo("Ler a configuração do vídeo", |saida| unsafe {
                CMVideoFormatDescriptionCreateFromH264ParameterSets(
                    null(),
                    enderecos.len(),
                    enderecos.as_ptr(),
                    tamanhos.as_ptr(),
                    bytes_do_tamanho as c_int,
                    saida,
                )
            })?;
            let sessao = Sessao::nova(&formato)?;
            Ok(Self { bytes_do_tamanho, formato, sessao, ordem: Ordem { espera: Vec::new() } })
        }

        /// Decodifica um quadro e devolve o que deve aparecer agora, que pode ser um anterior.
        pub fn decodificar(&mut self, dados: &[u8], instante: i64, atraso: i32) -> Result<Bitmap<'static>, Error> {
            // Um quadro cortado no meio faria o sistema ler além dele.
            if pedacos(dados, self.bytes_do_tamanho).is_none_or(|pedacos| pedacos.is_empty()) {
                return Err(Error::DecoderError("Quadro incompleto".into()));
            }
            let quadro = match self.decodificar_agora(dados) {
                Err(SESSAO_INVALIDA) => {
                    self.sessao = Sessao::nova(&self.formato)?;
                    self.decodificar_agora(dados)
                }
                resultado => resultado,
            };
            let quadro = quadro
                .map_err(|codigo| Error::DecoderError(format!("Decodificar: erro {codigo}").into()))?
                .ok_or(Error::DecoderNoOutputFrame)?;
            let Quadro { largura, altura, pontos } = self
                .ordem
                .trocar(instante, instante + i64::from(atraso), quadro)
                .ok_or(Error::DecoderNoOutputFrame)?;
            Ok(Bitmap::new(largura, altura, BitmapFormat::Rgba, pontos))
        }

        fn decodificar_agora(&self, dados: &[u8]) -> Entrega {
            let codigo = |erro: i32| if erro == 0 { Ok(()) } else { Err(erro) };
            let mut entrega: Entrega = Ok(None);
            unsafe {
                // O bloco só aponta para `dados`: tudo termina antes de esta função voltar.
                let mut bloco = null();
                codigo(CMBlockBufferCreateWithMemoryBlock(
                    null(),
                    dados.as_ptr().cast_mut().cast(),
                    dados.len(),
                    kCFAllocatorNull,
                    null(),
                    0,
                    dados.len(),
                    0,
                    &mut bloco,
                ))?;
                let bloco = Objeto(bloco);
                let (mut amostra, tamanho) = (null(), dados.len());
                codigo(CMSampleBufferCreateReady(
                    null(),
                    bloco.0,
                    self.formato.0,
                    1,
                    0,
                    null(),
                    1,
                    &tamanho,
                    &mut amostra,
                ))?;
                let amostra = Objeto(amostra);
                let sessao = self.sessao.0.0;
                let destino = (&raw mut entrega).cast();
                let resultado = VTDecompressionSessionDecodeFrame(sessao, amostra.0, 0, destino, null_mut());
                VTDecompressionSessionWaitForAsynchronousFrames(sessao);
                codigo(resultado)?;
            }
            entrega
        }
    }
}

/// Prova automática no simulador, que não tem conta para chegar a uma luta: decodifica um vídeo do jogo e grava
/// os quadros em `pasta`.
#[cfg(target_abi = "sim")]
pub fn provar(flv: &[u8], pasta: &std::path::Path) -> Result<String, String> {
    let mut decodificador = None;
    let (mut quadros, mut mostrados) = (0, 0);
    let mut resto = flv.get(13..).ok_or("vídeo vazio")?;
    while let Some((cabecalho, depois)) = resto.split_at_checked(11) {
        let numero = |bytes: &[u8]| bytes.iter().fold(0usize, |soma, b| (soma << 8) | usize::from(*b));
        let tamanho = numero(&cabecalho[1..4]);
        let (Some(corpo), Some(proximo)) = (depois.get(..tamanho), depois.get(tamanho + 4..)) else { break };
        resto = proximo;
        if cabecalho[0] != 9 || corpo.len() < 5 || corpo[0] & 15 != 7 {
            continue;
        }
        let instante = numero(&cabecalho[4..7]) as i64;
        match (corpo[1], &mut decodificador) {
            (0, vazio) => *vazio = Some(h264::H264::novo(&corpo[5..]).map_err(|e| e.to_string())?),
            (1, Some(decodificador)) => {
                quadros += 1;
                match decodificador.decodificar(&corpo[5..], instante, numero(&corpo[2..5]) as i32) {
                    Ok(imagem) => {
                        mostrados += 1;
                        if mostrados % 15 == 1 {
                            let (largura, altura) = (imagem.width(), imagem.height());
                            image::RgbaImage::from_raw(largura, altura, imagem.data().to_vec())
                                .ok_or("tamanho errado")?
                                .save(pasta.join(format!("video-{mostrados:03}.png")))
                                .map_err(|e| e.to_string())?;
                        }
                    }
                    Err(ruffle_video::error::Error::DecoderNoOutputFrame) => {}
                    Err(e) => return Err(format!("quadro {quadros}: {e}")),
                }
            }
            _ => {}
        }
    }
    Ok(format!("{mostrados} de {quadros} quadros"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quadros_saem_na_ordem_em_que_aparecem() {
        // Ordem de chegada I P B B P B B, um quadro a cada 40 ms, com 80 ms de atraso.
        let chegada = [(0, 80), (40, 200), (80, 120), (120, 160), (160, 320), (200, 240), (240, 280), (280, 360)];
        let mut ordem = Ordem { espera: Vec::new() };
        let saida: Vec<_> = chegada.iter().filter_map(|&(agora, em)| ordem.trocar(agora, em, em)).collect();
        assert_eq!(saida, [80, 120, 160, 200, 240, 280]);
        // Sem reordenação, cada quadro aparece na hora; ao voltar o vídeo, os antigos são descartados.
        assert_eq!(ordem.trocar(10_000, 10_000, 1), Some(1));
        assert_eq!(ordem.trocar(0, 0, 2), Some(2));
        assert!(ordem.espera.is_empty());
    }

    #[test]
    fn dados_do_h264() {
        assert_eq!(pedacos(&[0, 2, 7, 8, 0, 1, 9], 2), Some(vec![&[7u8, 8][..], &[9]]));
        assert_eq!(pedacos(&[0, 9, 7], 2), None);
        let configuracao = [1, 100, 0, 31, 0xff, 0xe1, 0, 2, 0x67, 1, 1, 0, 1, 0x68];
        assert_eq!(ler_configuracao(&configuracao), Some((4, vec![&[0x67u8, 1][..], &[0x68]])));
        assert_eq!(ler_configuracao(&configuracao[..9]), None);
    }
}
