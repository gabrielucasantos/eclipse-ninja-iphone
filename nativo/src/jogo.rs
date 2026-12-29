//! O jogo rodando no Ruffle: arquivos vindos do armazém do app, conexões pelo túnel, som e teclado.

use crate::arquivos::{ORIGEM, Publicacao};
use crate::conta::{Conexao, Sessao, tunel};
use crate::carregadores;
use crate::esquecidos;
use crate::nitidez::Nitidez;
use crate::ocupacao;
use crate::travadas::{Contas, Passos, Travadas};
use async_channel::{Receiver, Sender};
use futures::executor::{LocalPool, LocalSpawner};
use futures::task::LocalSpawnExt;
use indexmap::IndexMap;
use ruffle_core::backend::audio::{
    AudioBackend, AudioMixer, AudioMixerProxy, DecodeError, RegisterError, SoundHandle, SoundInstanceHandle,
    SoundStreamInfo, SoundTransform,
};
use ruffle_core::backend::navigator::{
    ErrorResponse, NavigationMethod, NavigatorBackend, OwnedFuture, Request, SuccessResponse,
};
use ruffle_core::backend::storage::MemoryStorageBackend;
use ruffle_core::backend::ui::{
    DialogResultFuture, FileFilter, FontDefinition, FullscreenError, LanguageIdentifier, MouseCursor,
    MultiDialogResultFuture, UiBackend,
};
use ruffle_core::config::{Letterbox, NetworkingAccessMode};
use ruffle_core::events::{
    KeyDescriptor, KeyLocation, LogicalKey, MouseButton, NamedKey, PhysicalKey, TextControlCode,
};
use ruffle_core::font::{DefaultFont, FontFileData, FontQuery, set_smooth_text};
use ruffle_core::loader::Error;
use ruffle_core::socket::{SocketAction, SocketHandle};
use ruffle_core::{
    FloatDuration, Player, PlayerBuilder, PlayerEvent, StageAlign, StageScaleMode, TickMode, ViewportDimensions,
    impl_audio_mixer_backend, stall_sampler, swf,
};
use ruffle_render::backend::RenderBackend;
use ruffle_render::quality::StageQuality;
use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use url::{ParseError, Url};

struct Resposta {
    url: String,
    dados: Option<Vec<u8>>,
}

impl SuccessResponse for Resposta {
    fn url(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.url)
    }

    fn set_url(&mut self, url: String) {
        self.url = url;
    }

    fn body(self: Box<Self>) -> OwnedFuture<Vec<u8>, Error> {
        Box::pin(async move { Ok(self.dados.unwrap_or_default()) })
    }

    fn text_encoding(&self) -> Option<&'static swf::Encoding> {
        None
    }

    fn status(&self) -> u16 {
        200
    }

    fn redirected(&self) -> bool {
        false
    }

    fn next_chunk(&mut self) -> OwnedFuture<Option<Vec<u8>>, Error> {
        let dados = self.dados.take().filter(|d| !d.is_empty());
        Box::pin(async move { Ok(dados) })
    }

    fn expected_length(&self) -> Result<Option<u64>, Error> {
        Ok(self.dados.as_ref().map(|d| d.len() as u64))
    }
}

struct Navegador {
    base: Url,
    publicacao: Arc<Publicacao>,
    sessao: Arc<Sessao>,
    conexao: Arc<Conexao>,
    rede: Handle,
    tarefas: LocalSpawner,
}

impl NavigatorBackend for Navegador {
    fn navigate_to_url(&self, _: &str, _: &str, _: Option<(NavigationMethod, IndexMap<String, String>)>) {}

    fn fetch(&self, request: Request) -> OwnedFuture<Box<dyn SuccessResponse>, ErrorResponse> {
        let endereco = self.resolve_url(request.url()).map_or_else(|_| request.url().to_owned(), String::from);
        let caminho = endereco.strip_prefix(self.base.as_str()).map(str::to_owned);
        let (publicacao, uin) = (self.publicacao.clone(), self.sessao.uin);
        let pedido = self.rede.spawn(async move {
            match caminho {
                Some(caminho) => publicacao.atender(&caminho, uin).await,
                None => Ok(None),
            }
        });
        Box::pin(async move {
            let resultado = pedido.await.unwrap_or_else(|e| Err(e.to_string()));
            let error = match resultado {
                Ok(Some(dados)) => {
                    let resposta: Box<dyn SuccessResponse> = Box::new(Resposta { url: endereco, dados: Some(dados) });
                    return Ok(resposta);
                }
                Ok(None) => {
                    tracing::warn!("Não publicado: {endereco}");
                    Error::HttpNotOk(endereco.clone(), 404, false, 0)
                }
                Err(e) => {
                    tracing::error!("Não carregou {endereco}: {e}");
                    Error::FetchError(e)
                }
            };
            Err(ErrorResponse { url: endereco, error })
        })
    }

    fn resolve_url(&self, url: &str) -> Result<Url, ParseError> {
        self.base.join(url)
    }

    fn spawn_future(&mut self, future: OwnedFuture<(), Error>) {
        let _ = self.tarefas.spawn_local(async move {
            if let Err(e) = future.await {
                tracing::error!("Tarefa do jogo: {e}");
            }
        });
    }

    fn pre_process_url(&self, url: Url) -> Url {
        url
    }

    fn connect_socket(
        &mut self,
        host: String,
        port: u16,
        timeout: Duration,
        handle: SocketHandle,
        receiver: Receiver<Vec<u8>>,
        sender: Sender<SocketAction>,
    ) {
        // Só as portas do jogo, como o socketProxy da página.
        if host != "127.0.0.1" || !(12001..=12017).contains(&port) {
            tracing::error!("Conexão fora do jogo recusada: {host}:{port}");
            let recusa = SocketAction::Connect(handle, ruffle_core::socket::ConnectionState::Failed);
            let _ = sender.try_send(recusa);
            return;
        }
        self.rede.spawn(tunel(
            self.sessao.clone(),
            self.conexao.clone(),
            port,
            timeout,
            handle,
            receiver,
            sender,
        ));
    }
}

struct Som {
    mixer: AudioMixer,
}

impl AudioBackend for Som {
    impl_audio_mixer_backend!(mixer);

    fn play(&mut self) {}

    fn pause(&mut self) {}
}

/// Se o teclado do iPhone deve estar aberto. O jogo põe o cursor no campo de texto sozinho em várias telas,
/// como no chat da guilda: só um toque no campo abre o teclado.
#[derive(Default)]
struct Teclado {
    aberto: Cell<bool>,
    /// Quando o jogo tirou o cursor do campo em que o jogador escrevia.
    largou: Cell<Option<Instant>>,
}

/// Ao enviar uma mensagem o cursor sai do campo e volta quando o servidor responde: o teclado volta junto.
const VOLTA_DO_CURSOR: Duration = Duration::from_secs(2);

impl Teclado {
    fn tocou_no_campo(&self) {
        self.aberto.set(true);
    }

    fn cursor_entrou(&self, agora: Instant) {
        if self.largou.take().is_some_and(|quando| agora - quando < VOLTA_DO_CURSOR) {
            self.aberto.set(true);
        }
    }

    fn cursor_saiu(&self, agora: Instant) {
        if self.aberto.replace(false) {
            self.largou.set(Some(agora));
        }
    }
}

struct Tela {
    teclado: Rc<Teclado>,
    copiado: String,
}

impl UiBackend for Tela {
    fn mouse_visible(&self) -> bool {
        true
    }

    fn set_mouse_visible(&mut self, _: bool) {}

    fn set_mouse_cursor(&mut self, _: MouseCursor) {}

    fn clipboard_content(&mut self) -> String {
        self.copiado.clone()
    }

    fn set_clipboard_content(&mut self, content: String) {
        self.copiado = content;
    }

    fn set_fullscreen(&mut self, _: bool) -> Result<(), FullscreenError> {
        Ok(())
    }

    fn display_root_movie_download_failed_message(&self, _: bool, erro: String) {
        tracing::error!("O jogo não abriu: {erro}");
    }

    fn message(&self, message: &str) {
        tracing::error!("{message}");
    }

    fn open_virtual_keyboard(&self) {
        self.teclado.cursor_entrou(Instant::now());
    }

    fn close_virtual_keyboard(&self) {
        self.teclado.cursor_saiu(Instant::now());
    }

    fn language(&self) -> LanguageIdentifier {
        unic_langid::langid!("en-US")
    }

    fn display_unsupported_video(&self, _: Url) {}

    fn load_device_font(&self, _: &FontQuery, _: &mut dyn FnMut(FontDefinition)) {}

    fn sort_device_fonts(&self, _: &FontQuery, _: &mut dyn FnMut(FontDefinition)) -> Vec<FontQuery> {
        Vec::new()
    }

    fn display_file_open_dialog(&mut self, _: Vec<FileFilter>) -> Option<DialogResultFuture> {
        None
    }

    fn display_file_open_dialog_multiple(&mut self, _: Vec<FileFilter>) -> Option<MultiDialogResultFuture> {
        None
    }

    fn display_file_save_dialog(&mut self, _: String, _: String) -> Option<DialogResultFuture> {
        None
    }

    fn close_file_dialog(&mut self) {}
}

/// Tamanho pedido pelo app.
#[derive(Clone, Copy)]
pub struct Tamanho {
    /// O palco que o jogo enxerga, no qual chegam os toques.
    pub largura: u32,
    pub altura: u32,
    /// Altura em pontos reais da tela, para desenhar com nitidez; 0 desenha no tamanho do palco.
    pub pontos: u32,
}

impl Tamanho {
    /// O que o motor desenha quando o palco está `afastado` vezes maior.
    pub fn dimensoes(self, afastado: f64) -> ViewportDimensions {
        let altura = f64::from(self.altura) * afastado;
        let scale_factor = (f64::from(self.pontos) / altura).max(1.0);
        let aumentar = |lado: u32| (f64::from(lado) * afastado * scale_factor).round() as u32;
        // Com o palco ampliado, um ponto da imagem não cai mais exatamente em um ponto da tela.
        ruffle_render_wgpu::set_smooth_all_bitmaps(scale_factor > 1.0);
        ViewportDimensions { width: aumentar(self.largura), height: aumentar(self.altura), scale_factor }
    }
}

pub struct Jogo {
    pub player: Arc<Mutex<Player>>,
    tarefas: LocalPool,
    antes: Instant,
    teclado: Rc<Teclado>,
    pub conexao: Arc<Conexao>,
    pub publicacao: Arc<Publicacao>,
    /// Quadros desenhados, para medir a fluidez.
    pub quadros: u64,
    /// Tempo gasto com a lógica do jogo e com o desenho, para saber o que atrasa os quadros.
    pub logica: Duration,
    pub desenho: Duration,
    /// Começo da medição de ritmo em andamento, com os quadros e os tempos daquele instante.
    ritmo: (Instant, u64, Duration, Duration),
    /// O app está em segundo plano, onde o iOS não deixa desenhar.
    de_fundo: bool,
    tamanho: Tamanho,
    /// Quantos pontos desenhar, conforme a memória e a fluidez.
    nitidez: Nitidez,
    /// Quanto o palco está maior que `tamanho`, para caber uma janela alta, ou menor, na luta.
    afastado: f64,
    pub em_luta: bool,
    /// Quando a tela de luta apareceu pela última vez, e se ela está lá agora.
    ultima_luta: Instant,
    luta_aberta: bool,
    carregando: bool,
    /// Quantas limpezas de memória inteiras já foram conferidas.
    limpezas: u32,
    /// Por que os arquivos que o jogo guarda continuavam na memória na última conferência.
    motivos: String,
    acumulo: Instant,
    /// A última busca por quem segura os carregadores.
    busca: Instant,
    /// A última vez que soltou imagens paradas, e quantos bytes soltou desde o último aviso.
    paradas: Instant,
    soltas: usize,
    /// Última altura calculada: só vale quando se repete, para esperar a janela parar de se mexer.
    proposta: f64,
    /// Desde quando a mudança do palco espera uma janela terminar de abrir.
    esperando: Option<Instant>,
    /// Conta o tempo em voltas de `VOLTA`, e quando começou a atual.
    voltas: u32,
    volta: Instant,
    travadas: Travadas,
}

/// Classe das janelas do jogo, e a das que já se ajustam sozinhas ao tamanho da tela.
const JANELA: &str = "com.tencent.morefun.naruto.plugin.ui.box::BaseBox";
const TELA_CHEIA: &str = "com.tencent.morefun.naruto.plugin.ui.box::IFullScreenBox";
/// A tela de luta, que o jogo não deixa passar desta largura: o que sobra vira faixa dos lados.
const LUTA: &str = "com.tencent.morefun.naruto.plugin.battle.view::BattleView";
const LARGURA_DA_LUTA: f64 = 1300.0;
/// Entre uma luta e a seguinte, o jogo desmonta a tela e deixa nesta camada uma foto dela, com a mesma largura.
const CAMADA_DA_FOTO: &str = "fightUI";
/// Se a próxima luta não vem, a foto não prende o palco.
const ESPERA_DA_PROXIMA_LUTA: Duration = Duration::from_secs(60);
/// Largura do fundo das janelas de tela cheia do jogo, que têm 900 de altura e são cortadas em cima e
/// embaixo de propósito.
const LARGURA_DE_TELA_CHEIA: f64 = 1400.0;
const ALTURA_DE_TELA_CHEIA: f64 = 900.0;
/// A tela "Infinite Illusion", com o título desenhado no fundo, e quanto descer o fundo para o título não
/// ser cortado. Mais que isso, o botão de desafio cobriria o bônus do dia.
const ILUSAO: &str = "com.tencent.morefun.naruto.plugin.idol.view::IdolMainView";
const DESCIDA_DA_ILUSAO: f64 = 28.0;
/// Altura mínima do palco para o jogo não cortar nada.
const ALTURA_MINIMA: f64 = 600.0;
/// A tela de carregamento, que cobre tudo ao trocar de mapa.
const CARREGANDO: &str = "ui.loading::FullScreenProgressLoadingUI";
/// Com menos memória livre que isto, a limpeza não espera a troca de tela.
const RESERVA: usize = 2200 << 20;
/// Com menos que isto, o iOS pode fechar o app: a limpeza insiste, mesmo que a última quase não tenha ajudado.
const POR_UM_FIO: usize = 1000 << 20;
/// Com menos que isto, solta da placa de vídeo as imagens que não aparecem há um tempo. O jogo guarda tudo o que
/// já mostrou, e elas voltam sozinhas quando ele as usa de novo. É mais que a sobra que a nitidez pede para subir.
const RESERVA_DAS_IMAGENS: usize = 2500 << 20;
const IMAGEM_PARADA: Duration = Duration::from_secs(30);
/// As que vêm dentro dos SWF, que são quase todas, precisam ser descompactadas de novo: esperam mais, para não
/// irem e voltarem na mesma luta, a não ser que a memória esteja perto de tirar a nitidez.
const EMBUTIDA_PARADA: Duration = Duration::from_secs(90);
const PERTO_DO_FIM: usize = 1500 << 20;
/// De quantos em quantos MB soltos anotar no registro.
const SOLTAS_POR_AVISO: usize = 128;
/// De quanto em quanto tempo procurar essas imagens.
const INTERVALO_DAS_PARADAS: Duration = Duration::from_secs(5);
/// O jogo registra cada luta nestes atalhos de teste e nunca a tira de lá: todas ficavam na memória.
const LUTA_ESQUECIDA: &str = "com.tencent.morefun.naruto.plugin.motion::MotionPlayer";
const ATALHOS: &str = "com.tencent.morefun.naruto.util.KeyboardManager";
const ATALHOS_DA_LUTA: [(&str, &str); 2] = [("startbattle", "onStartMotionDebug"), ("stopbattle", "onStopMotionDebug")];
/// De quanto em quanto tempo anotar no registro o que se acumula fora da tela.
const INTERVALO_DO_ACUMULO: Duration = Duration::from_secs(300);
/// A busca por quem segura os carregadores e a medição da memória param o jogo por uma fração de segundo: são raras, e só entre uma tela e outra.
const INTERVALO_DA_BUSCA: Duration = Duration::from_secs(600);
/// Uma atualização de uma tela de 60 Hz, com folga. As de 120 Hz chamam `quadro` o dobro de vezes, e as
/// conferências abaixo não precisam rodar em dobro.
const VOLTA: Duration = Duration::from_millis(12);
/// De quantas em quantas voltas ver se uma luta começou ou terminou.
const INTERVALO_DA_LUTA: u32 = 4;
/// Além desta altura, os textos ficariam pequenos demais no iPhone.
const ALTURA_MAXIMA: f64 = 800.0;
/// O jogo centraliza pelo fundo da janela, e os enfeites podem sobrar mais de um lado que do outro.
const FOLGA_MAXIMA: f64 = 80.0;
/// De quantas em quantas voltas procurar janelas altas.
const INTERVALO_DAS_JANELAS: u32 = 30;
/// Uma janela leva menos que isto para abrir; se parece levar mais, é que tem algo sempre transparente.
const ABERTURA_MAXIMA: Duration = Duration::from_secs(3);
/// De quanto em quanto tempo conferir se a imagem nítida deixa o jogo lento.
const INTERVALO_DO_RITMO: Duration = Duration::from_secs(5);

/// Anota quem segura os carregadores e do que é feita a memória, se já passou o tempo desde a última busca, e devolve quando foi a última.
/// Com a memória no fim não procura: a própria busca ocupa até uns 200 MB.
fn procurar_carregadores(player: &mut Player, ultima: Instant) -> Instant {
    if ultima.elapsed() < INTERVALO_DA_BUSCA || livre_agora() < POR_UM_FIO {
        return ultima;
    }
    let comeco = Instant::now();
    let achado = carregadores::procurar(player);
    for linha in carregadores::linhas(&achado, comeco.elapsed()) {
        tracing::warn!("{linha}");
    }
    let comeco = Instant::now();
    let ocupacao = ocupacao::medir(player);
    for linha in ocupacao::linhas(&ocupacao, comeco.elapsed()) {
        tracing::warn!("{linha}");
    }
    Instant::now()
}

/// Altura do palco para caber uma janela que, no palco de altura `atual`, vai de `topo` a `fundo`.
fn altura_para(atual: f64, (topo, fundo): (f64, f64)) -> f64 {
    let janela = fundo - topo;
    let centralizada = (atual - 2.0 * topo).max(2.0 * fundo - atual);
    centralizada.clamp(janela, janela + FOLGA_MAXIMA).min(ALTURA_MAXIMA)
}

/// Altura do palco que, com a mesma proporção da tela, faz a largura não passar de `maxima`.
fn altura_com_largura(maxima: f64, largura: u32, altura: u32) -> f64 {
    let (largura, altura) = (f64::from(largura), f64::from(altura));
    (altura * maxima / largura).max(ALTURA_MINIMA).min(altura)
}

/// Altura do palco conforme as janelas abertas: a mais alta, de `topo` a `fundo`, e se há uma de tela cheia.
fn altura_do_palco(base: f64, atual: f64, mais_alta: Option<(f64, f64)>, tela_cheia: bool) -> f64 {
    if tela_cheia {
        // Quando o palco muda, algumas dessas janelas se arrumam de novo pela medida errada: o ranking do
        // "Infinite Illusion" ia parar no meio da tela. Sobra uma faixa fina dos lados, e nada sai do lugar.
        return atual;
    }
    match mais_alta {
        Some((topo, fundo)) if fundo - topo > base && fundo > 0.0 && topo < atual => {
            // Com a janela aberta, o palco só cresce, para a tela não ficar oscilando.
            altura_para(atual, (topo, fundo)).max(atual)
        }
        _ => base,
    }
}

/// Quanto descer o fundo da `ILUSAO`: só até onde ele sobra em cima.
fn descida_da_ilusao(altura: f64) -> f64 {
    DESCIDA_DA_ILUSAO.min((ALTURA_DE_TELA_CHEIA - altura) / 2.0).max(0.0)
}

/// Quanta memória o iOS ainda deixa o app usar; `None` onde não há esse limite.
fn memoria_livre() -> Option<usize> {
    #[cfg(target_os = "ios")]
    {
        unsafe extern "C" {
            fn os_proc_available_memory() -> usize;
        }
        // SAFETY: função do iOS sem parâmetros, que só lê um número.
        Some(unsafe { os_proc_available_memory() })
    }
    #[cfg(not(target_os = "ios"))]
    None
}

/// O que o jogo solta continua com o malloc, que chegava a segurar o dobro do que estava em uso. Devolve ao iOS o
/// que está vazio e diz quantos bytes foram.
fn devolver_memoria() -> usize {
    #[cfg(target_os = "ios")]
    {
        unsafe extern "C" {
            fn malloc_zone_pressure_relief(zona: *mut std::ffi::c_void, quanto: usize) -> usize;
        }
        // SAFETY: a zona nula quer dizer todas, e 0 quer dizer o máximo possível; não mexe no que está em uso.
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) }
    }
    #[cfg(not(target_os = "ios"))]
    0
}

fn livre_agora() -> usize {
    memoria_livre().unwrap_or(usize::MAX)
}

fn espera_das_embutidas(livre: usize) -> Duration {
    if livre < PERTO_DO_FIM { IMAGEM_PARADA } else { EMBUTIDA_PARADA }
}

/// O jogo tem 30 quadros por segundo. Só conta como lento quando o culpado é o desenho, e não a lógica.
fn ficou_lento(passou: Duration, quadros: u32, logica: Duration, desenho: Duration) -> bool {
    quadros > 0
        && f64::from(quadros) < 27.0 * passou.as_secs_f64()
        && desenho > logica
        && desenho / quadros > Duration::from_millis(15)
}

fn esquecer_lutas(player: &mut Player) {
    player.remove_forgotten_listeners(LUTA_ESQUECIDA, ATALHOS, "removeKeyboardListener", &ATALHOS_DA_LUTA);
}

pub enum Toque {
    Comecou,
    Moveu,
    Terminou,
}

impl Jogo {
    pub fn abrir(
        rede: Handle,
        publicacao: Arc<Publicacao>,
        sessao: Arc<Sessao>,
        fontes: Vec<Vec<u8>>,
        desenho: Box<dyn RenderBackend>,
        tamanho: Tamanho,
    ) -> Result<(Self, AudioMixerProxy), String> {
        let dimensoes = tamanho.dimensoes(1.0);
        let tarefas = LocalPool::new();
        let teclado = Rc::new(Teclado::default());
        let conexao = Arc::new(Conexao::default());
        let mixer = AudioMixer::new(2, crate::AMOSTRAS_POR_SEGUNDO);
        let som = mixer.proxy();
        let base = Url::parse(&format!("{}/", publicacao.base(sessao.uin))).map_err(|e| e.to_string())?;
        let inicio = base.join("entry.swf").map_err(|e| e.to_string())?;
        let navegador = Navegador {
            base,
            publicacao: publicacao.clone(),
            sessao,
            conexao: conexao.clone(),
            rede,
            tarefas: tarefas.spawner(),
        };
        // Mesma configuração da página (jogo.js); a qualidade baixa já era a do app.
        let player = PlayerBuilder::new()
            .with_boxed_renderer(desenho)
            .with_audio(Som { mixer })
            .with_navigator(navegador)
            .with_storage(Box::new(MemoryStorageBackend::default()))
            .with_ui(Tela { teclado: teclado.clone(), copiado: String::new() })
            .with_video(crate::video::Videos::default())
            .with_viewport_dimensions(dimensoes.width, dimensoes.height, dimensoes.scale_factor)
            .with_letterbox(Letterbox::On)
            .with_max_execution_duration(Duration::from_secs(60))
            .with_allow_networking(NetworkingAccessMode::Internal)
            .with_quality(StageQuality::Low)
            .with_align(StageAlign::TOP | StageAlign::LEFT, false)
            .with_scale_mode(StageScaleMode::NoScale, false)
            .with_tick_mode(TickMode::ConstantRate)
            .with_page_url(Some(format!("{ORIGEM}/launcher/jogar/")))
            .with_autoplay(true)
            .build();
        // A tela inteira com bordas suaves pesaria demais; só as letras, não.
        set_smooth_text(true);
        {
            let mut player = player.lock().unwrap();
            for (i, dados) in fontes.into_iter().enumerate() {
                player.register_device_font(FontDefinition::FontFile {
                    name: "Liberation Sans".into(),
                    is_bold: i % 2 == 1,
                    is_italic: i >= 2,
                    data: FontFileData::new(dados),
                    index: 0,
                });
            }
            for padrao in [DefaultFont::Sans, DefaultFont::Serif, DefaultFont::Typewriter] {
                player.set_default_font(padrao, vec!["Liberation Sans".into()]);
            }
            player.fetch_root_movie(inicio.to_string(), Vec::new(), Box::new(|_| {}));
        }
        Ok((Self { player, tarefas, antes: Instant::now(), teclado, conexao, publicacao, quadros: 0, logica: Duration::ZERO, desenho: Duration::ZERO, ritmo: (Instant::now(), 0, Duration::ZERO, Duration::ZERO), de_fundo: false, tamanho, nitidez: Nitidez::nova(tamanho.pontos, tamanho.altura), afastado: 1.0, em_luta: false, ultima_luta: Instant::now(), luta_aberta: false, carregando: false, limpezas: 0, motivos: String::new(), acumulo: Instant::now(), busca: Instant::now(), paradas: Instant::now(), soltas: 0, proposta: 0.0, esperando: None, voltas: 0, volta: Instant::now(), travadas: Travadas::default() }, som))
    }

    pub fn quadro(&mut self) {
        let (contas, comeco) = (Contas::agora(), Instant::now());
        stall_sampler::begin();
        // As tarefas travam o player por conta própria: rodam antes de ele ser travado aqui.
        self.tarefas.run_until_stalled();
        let agora = Instant::now();
        let passou = agora - self.antes;
        self.antes = agora;
        let nova_volta = agora - self.volta >= VOLTA;
        if nova_volta {
            self.volta = agora;
            self.voltas = self.voltas.wrapping_add(1);
        }
        let ver_luta = nova_volta && self.voltas.is_multiple_of(INTERVALO_DA_LUTA);
        let ver_janelas = nova_volta && self.voltas.is_multiple_of(INTERVALO_DAS_JANELAS);
        if !self.de_fundo && ver_luta {
            self.ajustar_a_luta();
            self.limpar_na_troca_de_tela();
            if self.nitidez.conferir_memoria(livre_agora(), Instant::now()) {
                self.mudar_nitidez("pouca memória");
            }
        }
        if !self.de_fundo && ver_janelas {
            self.enquadrar();
        }
        if ver_janelas {
            self.soltar_esquecidos();
            if self.acumulo.elapsed() >= INTERVALO_DO_ACUMULO {
                self.anotar_acumulo();
            }
            let livre = livre_agora();
            let mut player = self.player.lock().unwrap();
            if livre < RESERVA_DAS_IMAGENS && self.paradas.elapsed() >= INTERVALO_DAS_PARADAS {
                self.paradas = Instant::now();
                self.soltas += player.release_idle_textures(IMAGEM_PARADA, espera_das_embutidas(livre));
                if self.soltas >> 20 >= SOLTAS_POR_AVISO {
                    let soltas = std::mem::take(&mut self.soltas) >> 20;
                    tracing::warn!("Imagens paradas: {soltas} MB soltos ({} MB livres antes)", livre >> 20);
                }
            }
            player.defer_full_collections(livre > RESERVA);
            player.set_memory_is_short(livre < POR_UM_FIO);
        }
        let mut player = self.player.lock().unwrap();
        let antes_do_jogo = Instant::now();
        player.tick(FloatDuration::from_secs(passou.as_secs_f64()));
        let visto = stall_sampler::end();
        if self.de_fundo {
            return;
        }
        let pronto = Instant::now();
        self.logica += pronto - agora;
        if player.needs_render() {
            player.render();
            self.quadros += 1;
            self.desenho += pronto.elapsed();
        }
        let passos = Passos {
            tarefas: agora - comeco,
            app: antes_do_jogo - agora,
            jogo: pronto - antes_do_jogo,
            desenho: pronto.elapsed(),
        };
        self.travadas.conferir(&mut player, passos, contas, visto, livre_agora());
        drop(player);
        if self.ritmo.0.elapsed() >= INTERVALO_DO_RITMO {
            self.conferir_ritmo();
        }
    }

    /// Em segundo plano o jogo só mantém a conversa com o servidor: roda devagar e não desenha, porque o
    /// iOS recusa trabalho da placa de vídeo.
    pub fn segundo_plano(&mut self, sim: bool) {
        self.de_fundo = sim;
        ruffle_render_wgpu::set_submissions_paused(sim);
        self.antes = Instant::now();
        self.recomecar_ritmo();
    }

    fn recomecar_ritmo(&mut self) {
        self.ritmo = (Instant::now(), self.quadros, self.logica, self.desenho);
    }

    /// A fluidez vale mais que a nitidez: se o desenho não acompanha o jogo, usa menos pontos.
    fn conferir_ritmo(&mut self) {
        let (inicio, quadros, logica, desenho) = self.ritmo;
        let feitos = (self.quadros - quadros) as u32;
        let (logica, desenho) = (self.logica - logica, self.desenho - desenho);
        if ficou_lento(inicio.elapsed(), feitos, logica, desenho) && self.nitidez.atrasou() {
            self.mudar_nitidez("desenho lento");
        }
        self.recomecar_ritmo();
    }

    /// Passa a desenhar com os pontos que `nitidez` escolheu, e anota o porquê no relatório.
    fn mudar_nitidez(&mut self, motivo: &str) {
        let (antes, agora) = (self.tamanho.pontos, self.nitidez.pontos());
        tracing::warn!("Nitidez: de {antes} para {agora} pontos ({motivo}, {} MB livres)", livre_agora() >> 20);
        self.tamanho.pontos = agora;
        self.aplicar_tamanho();
    }

    fn subir_nitidez(&mut self) {
        if self.nitidez.trocou_de_tela(livre_agora(), Instant::now()) {
            self.mudar_nitidez("sobra memória");
        }
    }

    /// Altura desenhada agora, em pontos reais; 0 sem a imagem nítida.
    pub fn pontos(&self) -> u32 {
        self.tamanho.pontos
    }

    pub fn redimensionar(&mut self, tamanho: Tamanho) {
        let mudou = (tamanho.largura, tamanho.altura) != (self.tamanho.largura, self.tamanho.altura);
        self.tamanho = tamanho;
        self.nitidez = Nitidez::nova(tamanho.pontos, tamanho.altura);
        if mudou {
            self.afastado = self.altura_normal() / f64::from(tamanho.altura);
        }
        self.aplicar_tamanho();
    }

    /// Altura do palco sem nenhuma janela alta aberta.
    fn altura_normal(&self) -> f64 {
        if self.em_luta {
            altura_com_largura(LARGURA_DA_LUTA, self.tamanho.largura, self.tamanho.altura)
        } else {
            f64::from(self.tamanho.altura)
        }
    }

    /// A luta ocupa a tela toda, sem as faixas dos lados.
    fn ajustar_a_luta(&mut self) {
        let mut player = self.player.lock().unwrap();
        let aberta = player.is_on_stage(LUTA);
        if aberta {
            self.ultima_luta = Instant::now();
        }
        let entre_lutas = self.em_luta
            && !aberta
            && self.ultima_luta.elapsed() < ESPERA_DA_PROXIMA_LUTA
            && player.has_picture_in_layer(CAMADA_DA_FOTO);
        if self.luta_aberta && entre_lutas {
            // O palco não muda, mas a luta que acabou já pode sair da memória.
            esquecer_lutas(&mut player);
            player.collect_at_good_moment();
        }
        if self.luta_aberta && !aberta {
            self.busca = procurar_carregadores(&mut player, self.busca);
        }
        self.luta_aberta = aberta;
        drop(player);
        let em_luta = aberta || entre_lutas;
        if em_luta != self.em_luta && !self.janela_abrindo() {
            self.em_luta = em_luta;
            self.proposta = 0.0;
            self.afastado = self.altura_normal() / f64::from(self.tamanho.altura);
            self.aplicar_tamanho();
            let mut player = self.player.lock().unwrap();
            esquecer_lutas(&mut player);
            player.collect_at_good_moment();
            drop(player);
            // As lutas são o que mais gasta: não é hora de subir ao entrar em uma.
            if !em_luta {
                self.subir_nitidez();
            }
        }
    }

    /// A limpeza de memória gasta um pouco de cada quadro, o que não se nota enquanto o jogo troca de mapa.
    fn limpar_na_troca_de_tela(&mut self) {
        let mut player = self.player.lock().unwrap();
        let carregando = player.is_on_stage(CARREGANDO);
        if carregando != self.carregando {
            self.carregando = carregando;
            esquecer_lutas(&mut player);
            if carregando {
                self.busca = procurar_carregadores(&mut player, self.busca);
            }
            player.collect_at_good_moment();
            drop(player);
            self.subir_nitidez();
        }
    }

    /// O iOS avisou que falta memória: limpa sem esperar a troca de tela, a não ser que tenha acabado de limpar à toa.
    pub fn limpar(&mut self) {
        self.player.lock().unwrap().collect_at_good_moment();
    }

    /// Logo depois de uma limpeza dá para saber quais arquivos ninguém mais usa: saem da memória na próxima.
    fn soltar_esquecidos(&mut self) {
        let mut player = self.player.lock().unwrap();
        let limpezas = player.full_collections();
        if limpezas == self.limpezas {
            return;
        }
        self.limpezas = limpezas;
        let (arquivos, animacoes) = esquecidos::soltar(&mut player);
        self.motivos = esquecidos::motivos(&arquivos);
        if arquivos.dropped + animacoes.dropped >= 10 {
            tracing::warn!(
                "Esquecidos: soltou {} de {} arquivos e {} de {} animações (limpeza {limpezas})",
                arquivos.dropped, arquivos.cached, animacoes.dropped, animacoes.cached
            );
        }
        drop(player);
        let (livre, comeco) = (livre_agora(), Instant::now());
        let devolvida = devolver_memoria() >> 20;
        if devolvida >= 32 {
            tracing::warn!(
                "Memória devolvida ao iOS: {devolvida} MB em {:?} ({} MB livres antes, {} depois)",
                comeco.elapsed(), livre >> 20, livre_agora() >> 20
            );
        }
    }

    /// As animações que o jogo guarda fora da tela só aumentam durante a partida: anota de que tipo são.
    fn anotar_acumulo(&mut self) {
        self.acumulo = Instant::now();
        let classes = self.player.lock().unwrap().orphan_classes(12);
        let lista: Vec<_> = classes.iter().map(|(classe, quantas)| format!("{quantas} {classe}")).collect();
        tracing::warn!("Fora da tela: {}", lista.join("; "));
        tracing::warn!("Arquivos guardados: {}", self.motivos);
    }

    /// Algumas janelas do jogo são mais altas que o palco do iPhone e ficariam cortadas: enquanto
    /// uma delas está aberta, o palco aumenta.
    fn enquadrar(&mut self) {
        let base = self.altura_normal();
        let atual = f64::from(self.tamanho.altura) * self.afastado;
        let janelas = self.player.lock().unwrap().survey_windows(JANELA, TELA_CHEIA, LARGURA_DE_TELA_CHEIA - 1.0);
        let altura = altura_do_palco(base, atual, janelas.tallest, janelas.full_screen);
        if janelas.full_screen {
            self.player.lock().unwrap().move_first_child(ILUSAO, descida_da_ilusao(altura));
        }
        let repetida = (altura - self.proposta).abs() < 1.0;
        self.proposta = altura;
        if repetida && (altura - atual).abs() >= 1.0 && !self.janela_abrindo() {
            self.afastado = altura / f64::from(self.tamanho.altura);
            self.aplicar_tamanho();
        }
    }

    /// O jogo abre a janela pequena e a faz crescer. Quando o palco muda de tamanho, ele a centraliza pela
    /// medida do momento: se ainda está crescendo, ela fica fora do lugar. O palco espera ela terminar.
    fn janela_abrindo(&mut self) -> bool {
        let janelas = self.player.lock().unwrap().survey_windows(JANELA, TELA_CHEIA, LARGURA_DE_TELA_CHEIA - 1.0);
        let espera = janelas.opening
            && self.esperando.get_or_insert_with(Instant::now).elapsed() < ABERTURA_MAXIMA;
        if !espera {
            self.esperando = None;
        }
        espera
    }

    fn aplicar_tamanho(&mut self) {
        let dimensoes = self.tamanho.dimensoes(self.afastado);
        self.player.lock().unwrap().set_viewport_dimensions(dimensoes);
    }

    pub fn toque(&mut self, toque: Toque, x: f64, y: f64) {
        let escala = self.afastado * self.tamanho.dimensoes(self.afastado).scale_factor;
        let (x, y) = (x * escala, y * escala);
        let mut player = self.player.lock().unwrap();
        player.set_mouse_in_stage(true);
        player.handle_event(PlayerEvent::MouseMove { x, y });
        let button = MouseButton::Left;
        match &toque {
            Toque::Comecou => player.handle_event(PlayerEvent::MouseDown { x, y, button, index: None }),
            Toque::Terminou => player.handle_event(PlayerEvent::MouseUp { x, y, button }),
            Toque::Moveu => false,
        };
        if matches!(toque, Toque::Comecou) && player.is_over_focused_input() {
            self.teclado.tocou_no_campo();
        }
    }

    pub fn quer_teclado(&self) -> bool {
        self.teclado.aberto.get()
    }

    pub fn fechar_teclado(&self) {
        self.teclado.aberto.set(false);
    }

    pub fn escrever(&mut self, texto: &str) {
        let mut player = self.player.lock().unwrap();
        for codepoint in texto.chars() {
            if codepoint == '\n' {
                tecla(&mut player, PhysicalKey::Enter, NamedKey::Enter, TextControlCode::Enter);
                continue;
            }
            let key = KeyDescriptor {
                physical_key: PhysicalKey::Unknown,
                logical_key: LogicalKey::Character(codepoint),
                key_location: KeyLocation::Standard,
            };
            player.handle_event(PlayerEvent::KeyDown { key });
            player.handle_event(PlayerEvent::TextInput { codepoint });
            player.handle_event(PlayerEvent::KeyUp { key });
        }
    }

    pub fn apagar(&mut self) {
        let mut player = self.player.lock().unwrap();
        tecla(&mut player, PhysicalKey::Backspace, NamedKey::Backspace, TextControlCode::Backspace);
    }
}

fn tecla(player: &mut Player, physical_key: PhysicalKey, nome: NamedKey, code: TextControlCode) {
    let key = KeyDescriptor { physical_key, logical_key: LogicalKey::Named(nome), key_location: KeyLocation::Standard };
    player.handle_event(PlayerEvent::KeyDown { key });
    player.handle_event(PlayerEvent::TextControl { code });
    player.handle_event(PlayerEvent::KeyUp { key });
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use ruffle_core::tag_utils::SwfMovieData;
    use super::swf::{DoAbc2, DoAbc2Flag, FileAttributes, Header, SymbolClassLink, Tag};

    pub fn jogo_com(codigo: &[u8]) -> Arc<Mutex<Player>> {
        let codigo = DoAbc2 { flags: DoAbc2Flag::empty(), name: "".into(), data: codigo };
        let partes = [
            Tag::FileAttributes(FileAttributes::IS_ACTION_SCRIPT_3),
            Tag::DoAbc2(codigo),
            Tag::SymbolClass(vec![SymbolClassLink { id: 0, class_name: "Principal".into() }]),
            Tag::ShowFrame,
        ];
        let mut swf = Vec::new();
        swf::write_swf(&Header::default_with_swf_version(20), &partes, &mut swf).unwrap();
        let filme = SwfMovieData::from_data(&swf, "file:///teste.swf".into(), None, None).unwrap();
        let player = PlayerBuilder::new().with_movie(filme).with_autoplay(true).build();
        for _ in 0..3 {
            player.lock().unwrap().run_frame();
        }
        player
    }

    #[test]
    fn tela_nitida_usa_os_pontos_reais() {
        let medidas = |pontos, afastado| {
            let d = Tamanho { largura: 1420, altura: 750, pontos }.dimensoes(afastado);
            (d.width, d.height, (d.scale_factor * 100.0).round())
        };
        assert_eq!(medidas(1290, 1.0), (2442, 1290, 172.0));
        // Uma janela mais alta muda só a escala, não o tamanho da imagem.
        assert_eq!(medidas(1290, 800.0 / 750.0), (2442, 1290, 161.0));
        assert_eq!(medidas(0, 1.0), (1420, 750, 100.0));
        assert_eq!(medidas(0, 800.0 / 750.0), (1515, 800, 100.0));
    }

    #[test]
    fn o_teclado_so_abre_com_um_toque_no_campo() {
        let (teclado, agora) = (Teclado::default(), Instant::now());
        let depois = |segundos| agora + Duration::from_secs(segundos);
        // O chat da guilda abre com o cursor no campo.
        teclado.cursor_entrou(agora);
        assert!(!teclado.aberto.get());
        teclado.tocou_no_campo();
        assert!(teclado.aberto.get());
        // Depois de enviar, o cursor volta e o teclado também.
        teclado.cursor_saiu(depois(10));
        assert!(!teclado.aberto.get());
        teclado.cursor_entrou(depois(11));
        assert!(teclado.aberto.get());
        // Muito depois já é outra tela.
        teclado.cursor_saiu(depois(20));
        teclado.cursor_saiu(depois(23));
        teclado.cursor_entrou(depois(23));
        assert!(!teclado.aberto.get());
    }

    #[test]
    fn luta_ocupa_a_tela_toda() {
        for (largura, altura) in [(1420, 750), (1626, 750), (1334, 750)] {
            let afastado = altura_com_largura(LARGURA_DA_LUTA, largura, altura) / f64::from(altura);
            let d = Tamanho { largura, altura, pontos: 1290 }.dimensoes(afastado);
            let palco = (f64::from(d.width) / d.scale_factor, f64::from(d.height) / d.scale_factor);
            assert!((palco.0 - 1300.0).abs() < 1.0 || palco.1 <= 600.5, "{palco:?}");
            assert_eq!(d.height, 1290);
        }
        // Em telas mais quadradas não há faixas, e o palco não muda.
        assert_eq!(altura_com_largura(LARGURA_DA_LUTA, 1020, 765), 765.0);
    }

    #[test]
    fn janela_de_tela_cheia_nao_mexe_no_palco() {
        assert_eq!(altura_do_palco(750.0, 750.0, None, true), 750.0);
        // Nem se outra janela alta abre ou fecha enquanto isso.
        assert_eq!(altura_do_palco(750.0, 750.0, Some((-20.0, 770.0)), true), 750.0);
        assert_eq!(altura_do_palco(750.0, 790.0, None, true), 790.0);
        // Sem ela, o palco cresce para a janela alta e depois volta.
        assert_eq!(altura_do_palco(750.0, 750.0, Some((-20.0, 770.0)), false), 790.0);
        assert_eq!(altura_do_palco(750.0, 790.0, None, false), 750.0);
    }

    #[test]
    fn titulo_da_ilusao_aparece_inteiro() {
        // Ele começa a 57 do topo do fundo, que nunca descola do topo da tela.
        assert!((900.0 - 750.0) / 2.0 - descida_da_ilusao(750.0) < 57.0);
        assert_eq!(descida_da_ilusao(890.0), 5.0);
        assert_eq!(descida_da_ilusao(1000.0), 0.0);
    }

    #[test]
    fn lento_so_quando_o_desenho_atrasa() {
        let ms = Duration::from_millis;
        assert!(ficou_lento(ms(5000), 100, ms(1000), ms(3500)));
        assert!(!ficou_lento(ms(5000), 150, ms(1000), ms(3500)));
        assert!(!ficou_lento(ms(5000), 100, ms(3500), ms(1000)));
        assert!(!ficou_lento(ms(5000), 0, ms(0), ms(0)));
    }

    #[test]
    fn altura_cabe_a_janela_toda() {
        // Janela de 747 centralizada em 600, e a mesma depois de o palco crescer.
        assert_eq!(altura_para(600.0, (-73.5, 673.5)), 747.0);
        assert_eq!(altura_para(747.0, (0.0, 747.0)), 747.0);
        // Sobrando mais para cima: cresce até os dois lados caberem, também sem oscilar.
        assert_eq!(altura_para(600.0, (-88.5, 658.5)), 777.0);
        assert_eq!(altura_para(777.0, (0.0, 747.0)), 777.0);
        // Limites.
        assert_eq!(altura_para(600.0, (-300.0, 447.0)), 800.0);
        assert_eq!(altura_para(600.0, (-2000.0, 2000.0)), 800.0);
    }
}
