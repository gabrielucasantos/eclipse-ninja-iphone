//! O jogo rodando no Ruffle: arquivos vindos do armazém do app, conexões pelo túnel, som e teclado.

use crate::arquivos::{ORIGEM, Publicacao};
use crate::conta::{Conexao, Sessao, tunel};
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
use ruffle_core::font::{DefaultFont, FontFileData, FontQuery};
use ruffle_core::loader::Error;
use ruffle_core::socket::{SocketAction, SocketHandle};
use ruffle_core::{
    FloatDuration, Player, PlayerBuilder, PlayerEvent, StageAlign, StageScaleMode, TickMode, ViewportDimensions,
    impl_audio_mixer_backend, swf,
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

struct Tela {
    teclado: Rc<Cell<bool>>,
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
        self.teclado.set(true);
    }

    fn close_virtual_keyboard(&self) {
        self.teclado.set(false);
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

pub struct Jogo {
    pub player: Arc<Mutex<Player>>,
    tarefas: LocalPool,
    antes: Instant,
    teclado: Rc<Cell<bool>>,
    pub conexao: Arc<Conexao>,
    pub publicacao: Arc<Publicacao>,
    /// Quadros desenhados, para medir a fluidez.
    pub quadros: u64,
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
        (width, height): (u32, u32),
    ) -> Result<(Self, AudioMixerProxy), String> {
        let tarefas = LocalPool::new();
        let teclado = Rc::new(Cell::new(false));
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
            .with_video(ruffle_video_software::backend::SoftwareVideoBackend::new())
            .with_viewport_dimensions(width, height, 1.0)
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
        Ok((Self { player, tarefas, antes: Instant::now(), teclado, conexao, publicacao, quadros: 0 }, som))
    }

    pub fn quadro(&mut self) {
        // As tarefas travam o player por conta própria: rodam antes de ele ser travado aqui.
        self.tarefas.run_until_stalled();
        let agora = Instant::now();
        let passou = agora - self.antes;
        self.antes = agora;
        let mut player = self.player.lock().unwrap();
        player.tick(FloatDuration::from_secs(passou.as_secs_f64()));
        if player.needs_render() {
            player.render();
            self.quadros += 1;
        }
    }

    pub fn pausar(&mut self, sim: bool) {
        self.antes = Instant::now();
        self.player.lock().unwrap().set_is_playing(!sim);
    }

    pub fn redimensionar(&mut self, width: u32, height: u32) {
        let dimensoes = ViewportDimensions { width, height, scale_factor: 1.0 };
        self.player.lock().unwrap().set_viewport_dimensions(dimensoes);
    }

    pub fn toque(&mut self, toque: Toque, x: f64, y: f64) {
        let mut player = self.player.lock().unwrap();
        player.set_mouse_in_stage(true);
        player.handle_event(PlayerEvent::MouseMove { x, y });
        let button = MouseButton::Left;
        match toque {
            Toque::Comecou => player.handle_event(PlayerEvent::MouseDown { x, y, button, index: None }),
            Toque::Terminou => player.handle_event(PlayerEvent::MouseUp { x, y, button }),
            Toque::Moveu => false,
        };
    }

    pub fn quer_teclado(&self) -> bool {
        self.teclado.get()
    }

    pub fn fechar_teclado(&self) {
        self.teclado.set(false);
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
