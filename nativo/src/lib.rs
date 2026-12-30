//! Eclipse Ninja 2.0: o Ruffle dentro do app, sem navegador. Aqui fica a parte que o Swift chama.
//!
//! Todas as funções `en_…` são chamadas da thread principal, menos `en_som`, que é da thread de áudio.

pub mod aplicar;
pub mod arquivos;
pub mod carregadores;
pub mod comp;
pub mod conta;
pub mod esquecidos;
pub mod jogo;
pub mod nitidez;
pub mod ocupacao;
pub mod pedidos;
pub mod rede;
pub mod registro;
pub mod travadas;
pub mod video;

use arquivos::{Antecipado, Armazem, Publicacao, Trabalho};
use conta::{SERVIDORES, Sessao};
use jogo::{Jogo, Tamanho, Toque};
use ruffle_core::backend::audio::AudioMixerProxy;
use ruffle_core::stats;
use ruffle_render::backend::RenderBackend;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tracing_subscriber::prelude::*;

pub const AMOSTRAS_POR_SEGUNDO: u32 = 44100;
const SESSAO_DE_TESTE: u32 = 99;

/// Tudo o que é preciso para abrir o jogo.
pub struct Pronto {
    pub publicacao: Arc<Publicacao>,
    pub sessao: Arc<Sessao>,
    pub fontes: Vec<Vec<u8>>,
}

enum Fase {
    Parado,
    Ocupado(String),
    Falhou(String),
    Pronto(Box<Pronto>),
}

/// O pedido de melhor time.
#[derive(Default)]
enum Comp {
    #[default]
    Pensando,
    /// Esperando o jogo mandar o que falta, para esta aba e esta patente.
    Pedindo(comp::Aba, usize),
    Falhou(String),
    Pronto(comp::Montagem, HashMap<String, Vec<u8>>),
}

pub struct App {
    pub rede: tokio::runtime::Runtime,
    cliente: reqwest::Client,
    pub armazem: Arc<Armazem>,
    antecipado: Arc<Antecipado>,
    fase: Mutex<Fase>,
    /// Com o número do pedido: o resultado de um antigo não vale mais.
    comp: Mutex<(u64, Comp)>,
}

static APP: OnceLock<App> = OnceLock::new();
static MUDO: AtomicBool = AtomicBool::new(false);
/// Para diagnosticar a falta de som: o maior volume já misturado (em milésimos) e quanto o iOS pediu.
static PICO_DO_SOM: AtomicU32 = AtomicU32::new(0);
static SOM_PEDIDO: AtomicU64 = AtomicU64::new(0);
static SOM: Mutex<Option<AudioMixerProxy>> = Mutex::new(None);

thread_local! {
    static JOGO: RefCell<Option<Jogo>> = const { RefCell::new(None) };
}

impl App {
    pub fn novo(pasta: PathBuf) -> Result<Self, String> {
        let rede = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let cliente = reqwest::Client::builder()
            .user_agent("EclipseNinja/2.0")
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        let armazem = Arc::new(Armazem::novo(pasta, cliente.clone()));
        Ok(Self { rede, cliente, armazem, antecipado: Arc::default(), fase: Mutex::new(Fase::Parado), comp: Mutex::default() })
    }

    pub async fn preparar(&self, sessao: Sessao, avisar: impl Fn(u64, u64)) -> Result<Pronto, String> {
        let publicacao = Arc::new(Publicacao::abrir(self.armazem.clone()).await?);
        let fontes = publicacao.fontes().await?;
        publicacao.preparar_entrada(avisar).await?;
        Ok(Pronto { publicacao, sessao: Arc::new(sessao), fontes })
    }

    pub async fn entrar(&self, servidor: usize, usuario: String, senha: String) -> Result<Sessao, String> {
        let servidor = SERVIDORES.get(servidor).ok_or("Servidor desconhecido.")?;
        Sessao::entrar(self.cliente.clone(), *servidor, usuario, senha).await
    }

    /// Sem conta, só para as provas automáticas: abre o jogo, mas não conecta.
    pub fn sessao_de_teste(&self) -> Sessao {
        Sessao::de_teste(self.cliente.clone())
    }

    fn dizer(&self, fase: Fase) {
        *self.fase.lock().unwrap() = fase;
    }
}

/// Registro de erros em arquivo, recomeçado a cada abertura e limitado a 1 MB.
struct Registro(Mutex<(std::fs::File, usize)>);

impl Write for &Registro {
    fn write(&mut self, dados: &[u8]) -> std::io::Result<usize> {
        let mut registro = self.0.lock().unwrap();
        if registro.1 < 1024 * 1024 {
            registro.1 += dados.len();
            registro.0.write_all(dados)?;
        }
        Ok(dados.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub fn registrar_em(arquivo: &Path) {
    if let Ok(arquivo) = std::fs::File::create(arquivo) {
        let filtro = tracing_subscriber::filter::Targets::new()
            .with_default(tracing::Level::ERROR)
            .with_target("nativo", tracing::Level::WARN);
        let camada = tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_writer(Arc::new(Registro(Mutex::new((arquivo, 0)))))
            .with_filter(filtro);
        let _ = tracing_subscriber::registry().with(camada).try_init();
        std::panic::set_hook(Box::new(|falha| tracing::error!("O motor parou: {falha}")));
    }
}

fn app() -> &'static App {
    APP.get().expect("en_preparar vem primeiro")
}

/// # Safety
/// `texto` deve ser um texto C válido.
unsafe fn ler(texto: *const c_char) -> String {
    unsafe { CStr::from_ptr(texto) }.to_string_lossy().into_owned()
}

fn com_jogo<R>(f: impl FnOnce(&mut Jogo) -> R) -> Option<R> {
    JOGO.with_borrow_mut(|jogo| jogo.as_mut().map(f))
}

/// Primeira chamada. `pasta` guarda os arquivos do jogo; `registro` é o arquivo de erros.
/// # Safety
/// Os dois textos devem ser textos C válidos.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_preparar(pasta: *const c_char, registro: *const c_char) -> bool {
    let (pasta, registro) = unsafe { (ler(pasta), ler(registro)) };
    registrar_em(Path::new(&registro));
    match App::novo(pasta.into()) {
        Ok(app) => APP.set(app).is_ok(),
        Err(e) => {
            tracing::error!("{e}");
            false
        }
    }
}

/// Entra na conta e prepara os arquivos; o andamento sai em `en_estado`. Servidor 0 ou 1, ou
/// `SESSAO_DE_TESTE`.
/// # Safety
/// Os dois textos devem ser textos C válidos.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_entrar(servidor: u32, usuario: *const c_char, senha: *const c_char) {
    let (usuario, senha) = unsafe { (ler(usuario), ler(senha)) };
    let app = app();
    app.dizer(Fase::Ocupado("Entrando na conta…".into()));
    app.rede.spawn(async move {
        let resultado = async {
            let sessao = if servidor == SESSAO_DE_TESTE {
                app.sessao_de_teste()
            } else {
                app.entrar(servidor as usize, usuario, senha).await?
            };
            app.dizer(Fase::Ocupado("Conferindo a versão do jogo…".into()));
            app.preparar(sessao, |feito, total| {
                let mb = |bytes: u64| bytes as f64 / 1e6;
                app.dizer(Fase::Ocupado(format!(
                    "Baixando o necessário para entrar: {:.1} de {:.1} MB. Só na primeira vez.",
                    mb(feito),
                    mb(total)
                )));
            })
            .await
        };
        app.dizer(match resultado.await {
            Ok(pronto) => Fase::Pronto(Box::new(pronto)),
            Err(e) => Fase::Falhou(e),
        });
    });
}

/// Situação em JSON: `fase` (parado, ocupado, falhou, pronto) e `texto`. Devolver com `en_liberar`.
#[unsafe(no_mangle)]
pub extern "C" fn en_estado() -> *mut c_char {
    let app = app();
    let (fase, texto) = match &*app.fase.lock().unwrap() {
        Fase::Parado => ("parado", String::new()),
        Fase::Ocupado(texto) => ("ocupado", texto.clone()),
        Fase::Falhou(texto) => ("falhou", texto.clone()),
        Fase::Pronto(_) => ("pronto", String::new()),
    };
    devolver(serde_json::json!({ "fase": fase, "texto": texto }).to_string())
}

fn devolver(texto: String) -> *mut c_char {
    CString::new(texto).unwrap_or_default().into_raw()
}

/// # Safety
/// `texto` deve ter vindo de uma função daqui, e só pode ser devolvido uma vez.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_liberar(texto: *mut c_char) {
    if !texto.is_null() {
        drop(unsafe { CString::from_raw(texto) });
    }
}

/// Abre o jogo na camada Metal, depois que a fase chega a "pronto". Devolve nulo ou o texto do erro.
/// `pontos` é a altura real da tela, para a imagem nítida, ou 0.
/// # Safety
/// `camada` deve ser um CAMetalLayer que continue vivo até `en_fechar`.
#[cfg(target_vendor = "apple")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_abrir(camada: *mut std::ffi::c_void, largura: u32, altura: u32, pontos: u32) -> *mut c_char {
    use ruffle_render_wgpu::backend::WgpuRenderBackend;
    use ruffle_render_wgpu::wgpu;
    let tamanho = Tamanho { largura, altura, pontos };
    let dimensoes = tamanho.dimensoes(1.0);
    let desenho = unsafe {
        WgpuRenderBackend::for_window_unsafe(
            wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(camada),
            (dimensoes.width, dimensoes.height),
            wgpu::Backends::METAL,
            wgpu::PowerPreference::HighPerformance,
            None,
        )
    };
    let resultado = desenho.map_err(|e| e.to_string()).and_then(|desenho| abrir(Box::new(desenho), tamanho));
    match resultado {
        Ok(()) => std::ptr::null_mut(),
        Err(e) => {
            tracing::error!("Não abriu: {e}");
            devolver(e)
        }
    }
}

pub fn abrir(desenho: Box<dyn RenderBackend>, tamanho: Tamanho) -> Result<(), String> {
    let app = app();
    let fase = std::mem::replace(&mut *app.fase.lock().unwrap(), Fase::Parado);
    let Fase::Pronto(pronto) = fase else {
        return Err("O jogo ainda não está pronto.".into());
    };
    let Pronto { publicacao, sessao, fontes } = *pronto;
    let (jogo, som) =
        Jogo::abrir(app.rede.handle().clone(), publicacao, sessao, fontes, desenho, tamanho)?;
    *SOM.lock().unwrap() = Some(som);
    JOGO.set(Some(jogo));
    Ok(())
}

/// Um quadro da tela. Devolve nulo ou, se a conexão caiu, o motivo.
#[unsafe(no_mangle)]
pub extern "C" fn en_quadro() -> *mut c_char {
    let motivo = com_jogo(|jogo| {
        jogo.quadro();
        jogo.conexao.caiu.load(Relaxed).then(|| {
            let troca = jogo.aplicar.as_ref().and_then(aplicar::Aplicar::interrompida);
            [Some(jogo.conexao.motivo()), troca.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ")
        })
    });
    motivo.flatten().map_or(std::ptr::null_mut(), devolver)
}

/// Liga ou desliga o autocombate, que só age dentro de uma luta do jogador.
#[unsafe(no_mangle)]
pub extern "C" fn en_combate(ligar: bool) {
    let Some((publicacao, golpes)) = com_jogo(|jogo| {
        jogo.combate.ligar(ligar);
        (jogo.publicacao.clone(), jogo.combate.golpes.clone())
    }) else {
        return;
    };
    if !ligar || golpes.get().is_some() {
        return;
    }
    app().rede.spawn(async move {
        let lidas: Result<_, String> = async {
            let falta = "o jogo não publica mais as fichas";
            let habilidades = publicacao.atender(comp::HABILIDADES, 0).await?.ok_or(falta)?;
            let dos_ninjas = publicacao.atender(comp::DOS_NINJAS, 0).await?.ok_or(falta)?;
            let lidas = tokio::task::spawn_blocking(move || comp::combate::Golpes::ler(&habilidades, &dos_ninjas)).await;
            lidas.map_err(|e| e.to_string())?
        }
        .await;
        match lidas {
            Ok(lidas) => _ = golpes.set(lidas),
            Err(e) => tracing::warn!("Autocombate: sem as fichas: {e}"),
        }
    });
}

/// O que o autocombate tem a dizer, uma vez só, ou nulo.
#[unsafe(no_mangle)]
pub extern "C" fn en_aviso() -> *mut c_char {
    com_jogo(|jogo| jogo.combate.aviso()).flatten().map_or(std::ptr::null_mut(), devolver)
}

/// Fecha o jogo e solta a memória dele; as conexões se encerram junto.
#[unsafe(no_mangle)]
pub extern "C" fn en_fechar() {
    app().antecipado.parar();
    *SOM.lock().unwrap() = None;
    // A conexão pode ter caído em segundo plano: a próxima partida não herda essa situação.
    com_jogo(|jogo| jogo.segundo_plano(false));
    MUDO.store(false, Relaxed);
    JOGO.take();
}

#[unsafe(no_mangle)]
pub extern "C" fn en_segundo_plano(sim: bool) {
    MUDO.store(sim, Relaxed);
    com_jogo(|jogo| jogo.segundo_plano(sim));
}

#[unsafe(no_mangle)]
pub extern "C" fn en_redimensionar(largura: u32, altura: u32, pontos: u32) {
    com_jogo(|jogo| jogo.redimensionar(Tamanho { largura, altura, pontos }));
}

/// `tipo`: 0 começou, 1 moveu, 2 terminou. Posição em pontos do palco do jogo.
#[unsafe(no_mangle)]
pub extern "C" fn en_toque(tipo: u32, x: f64, y: f64) {
    let toque = match tipo {
        0 => Toque::Comecou,
        1 => Toque::Moveu,
        _ => Toque::Terminou,
    };
    com_jogo(|jogo| jogo.toque(toque, x, y));
}

/// O jogo está com um campo de texto aberto?
#[unsafe(no_mangle)]
pub extern "C" fn en_teclado() -> bool {
    com_jogo(|jogo| jogo.quer_teclado()).unwrap_or(false)
}

#[unsafe(no_mangle)]
pub extern "C" fn en_fechar_teclado() {
    com_jogo(|jogo| jogo.fechar_teclado());
}

/// # Safety
/// `texto` deve ser um texto C válido.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_escrever(texto: *const c_char) {
    let texto = unsafe { ler(texto) };
    com_jogo(|jogo| jogo.escrever(&texto));
}

#[unsafe(no_mangle)]
pub extern "C" fn en_apagar() {
    com_jogo(Jogo::apagar);
}

/// Preenche o som: `amostras` números, esquerda e direita alternadas.
/// # Safety
/// `saida` deve ter espaço para `amostras` números.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_som(saida: *mut f32, amostras: usize) {
    let saida = unsafe { std::slice::from_raw_parts_mut(saida, amostras) };
    saida.fill(0.0);
    // A thread de áudio não espera: se a principal estiver trocando o jogo, sai silêncio.
    if let Ok(som) = SOM.try_lock()
        && let Some(som) = &*som
    {
        som.mix::<f32>(saida);
    }
    let pico = saida.iter().fold(0f32, |maior, amostra| maior.max(amostra.abs()));
    if MUDO.load(Relaxed) {
        // O som continua andando, calado: é ele que mantém o app vivo em segundo plano.
        saida.fill(0.0);
    }
    // Vários sons juntos passam do máximo; sem o corte, o alto-falante chia.
    saida.iter_mut().for_each(|amostra| *amostra = amostra.clamp(-1.0, 1.0));
    PICO_DO_SOM.fetch_max((pico * 1000.0) as u32, Relaxed);
    SOM_PEDIDO.fetch_add(amostras as u64 / 2, Relaxed);
}

/// O iOS avisou que falta memória.
#[unsafe(no_mangle)]
pub extern "C" fn en_limpar() {
    com_jogo(Jogo::limpar);
}

#[repr(C)]
pub struct Numeros {
    /// Bytes em uso pelo motor e pelas imagens.
    pub motor: u64,
    pub imagens: u64,
    pub quadros: u64,
    /// Arquivos que vieram da internet e do aparelho desde que o app abriu.
    pub baixados: u64,
    pub do_aparelho: u64,
    /// Download antecipado, em bytes.
    pub antecipado: u64,
    pub antecipado_total: u64,
    pub antecipado_falhas: u64,
    pub som_segundos: u64,
    /// Milissegundos gastos com a lógica, o desenho e a limpeza de memória.
    pub logica: u64,
    pub desenho: u64,
    pub limpeza: u64,
    /// Partes da lógica, em milissegundos: trocas de quadro de animação, código que o jogo roda a cada
    /// quadro, animações fora da tela e a coleta de memória aos poucos.
    pub trocas_ms: u64,
    pub eventos_ms: u64,
    pub fora_da_tela_ms: u64,
    pub coleta_ms: u64,
    pub trocas: u64,
    /// Animações fora da tela que o motor ainda processa.
    pub fora_da_tela: u64,
    /// Quantas delas têm algo a fazer; as outras o motor deixa de lado.
    pub acordadas: u64,
    /// Bytes das imagens prontas dos objetos com filtro, que o motor guarda para não refazer.
    pub guardadas: u64,
    pub som_pico: u32,
    /// Altura desenhada, em pontos reais; 0 sem a imagem nítida.
    pub pontos: u32,
    pub antecipando: bool,
    pub antecipando_tudo: bool,
    pub em_luta: bool,
    /// O trabalho atual, ou o último, é o reparo.
    pub reparando: bool,
    /// Arquivos que o reparo baixou de novo.
    pub reparados: u64,
}

#[unsafe(no_mangle)]
pub extern "C" fn en_numeros() -> Numeros {
    let app = app();
    let antecipado = &app.antecipado;
    let (quadros, logica, desenho, pontos, em_luta) =
        com_jogo(|jogo| (jogo.quadros, jogo.logica, jogo.desenho, jogo.pontos(), jogo.em_luta)).unwrap_or_default();
    Numeros {
        motor: ruffle_core::heap::live_bytes() as u64,
        imagens: ruffle_core::heap::texture_bytes() as u64,
        quadros,
        logica: logica.as_millis() as u64,
        desenho: desenho.as_millis() as u64,
        limpeza: ruffle_core::heap::collection_millis() as u64,
        trocas_ms: stats::GOTOS.millis(),
        eventos_ms: stats::ENTER_FRAME.millis(),
        fora_da_tela_ms: stats::ORPHANS.millis(),
        coleta_ms: stats::INCREMENTAL_GC.millis(),
        trocas: stats::GOTOS.count(),
        fora_da_tela: stats::ORPHAN_COUNT.load(Relaxed),
        acordadas: stats::ORPHANS_AWAKE.load(Relaxed),
        guardadas: ruffle_core::heap::cache_bytes() as u64,
        pontos,
        baixados: app.armazem.baixados.load(Relaxed),
        do_aparelho: app.armazem.do_aparelho.load(Relaxed),
        antecipado: antecipado.feitos.load(Relaxed),
        antecipado_total: antecipado.total.load(Relaxed),
        antecipado_falhas: antecipado.falhas.load(Relaxed),
        som_segundos: SOM_PEDIDO.load(Relaxed) / u64::from(AMOSTRAS_POR_SEGUNDO),
        som_pico: PICO_DO_SOM.load(Relaxed),
        antecipando: antecipado.ativo.load(Relaxed),
        antecipando_tudo: antecipado.tudo.load(Relaxed),
        em_luta,
        reparando: antecipado.reparando.load(Relaxed),
        reparados: antecipado.reparados.load(Relaxed),
    }
}

/// O máximo que as imagens temporárias do desenho ocuparam desde a última chamada, em bytes.
#[unsafe(no_mangle)]
pub extern "C" fn en_pico_das_temporarias() -> u64 {
    ruffle_render_wgpu::take_pooled_texture_peak() as u64
}

/// Tudo o que já foi criado de imagens na placa de vídeo, em bytes, contando o que já foi solto.
#[unsafe(no_mangle)]
pub extern "C" fn en_imagens_criadas() -> u64 {
    ruffle_render_wgpu::created_texture_bytes() as u64
}

/// Quantas vezes o desenho enviou trabalho à placa de vídeo. Cada envio ocupa memória do sistema que não aparece
/// na conta das imagens.
#[unsafe(no_mangle)]
pub extern "C" fn en_envios() -> u64 {
    ruffle_render_wgpu::submissions() as u64
}

/// Começa a montar o melhor time com os ninjas do jogador; sai em `en_comp`. A aba é 0 Força, 1 Coração,
/// 2 Vontade, 3 PvP, 4 Evoluir, 5 Teste do Ápice, 6 o padrão do ranking, 7 a raposa, 8 Stack e 9 o Teste Shinobi; a patente, de 0 Genin
/// a 5 Sábio, só conta no Ápice, e no Teste Shinobi é o andar, ou 0 para aquele em que ele está. Pede tudo de novo ao servidor. Pedir outra abandona a conta da anterior.
#[unsafe(no_mangle)]
pub extern "C" fn en_montar_comp(aba: i32, patente: i32) {
    let aba = comp::Aba::nova(aba);
    com_jogo(|jogo| jogo.pedir(aba, patente.max(0) as u32));
    let mut comp = app().comp.lock().unwrap();
    *comp = (comp.0 + 1, Comp::Pedindo(aba, patente.max(0) as usize));
}

/// Faz a conta com o que o jogo já mandou.
fn montar_comp(aba: comp::Aba, patente: usize) {
    let app = app();
    let pedido = {
        let mut comp = app.comp.lock().unwrap();
        comp.1 = Comp::Pensando;
        comp.0
    };
    let Some((conta, publicacao)) = com_jogo(|jogo| (jogo.conta(aba), jogo.publicacao.clone())) else {
        app.comp.lock().unwrap().1 = Comp::Falhou("O jogo não está aberto.".into());
        return;
    };
    let conta = comp::Conta { patente, ..conta };
    let comp::Conta { ninjas, formacao, talentos, taticas, ajudas, ranking, bolsa, recursos, invocacoes: _, apice: _, patente: _, exame, registro: _, em_luta } = &conta;
    let taticas = taticas.as_ref().map(|taticas| taticas.iter().map(comp::Tatica::resumo).collect::<Vec<_>>());
    tracing::warn!(
        "Comp: {} ninjas, {} na formação, {} com atributos, {} despertos; talentos: {talentos:?}; táticas: {taticas:?}; ajuda: {ajudas:?}; times do ranking: {:?}, {} de perto com peças; bolsa: {:?}; ajuda com nós: {}; pergaminhos: {}; peças: {}; joias: {}; invocações: {}; Myoboku: {:?}; Teste Shinobi: {exame:?}; em luta: {em_luta}",
        ninjas.len(),
        formacao.len(),
        ninjas.iter().filter(|ninja| ninja.ataque.is_some()).count(),
        ninjas.iter().filter(|ninja| !ninja.despertas.is_empty()).count(),
        ranking.as_ref().map(Vec::len),
        ranking.iter().flatten().filter(|time| time.no_geral > 0 && !time.pecas.is_empty()).count(),
        bolsa.as_ref().map(|bolsa| (bolsa.itens.len(), bolsa.cartas.len())),
        recursos.ajuda.len(),
        recursos.pergaminhos.len(),
        recursos.pecas.len(),
        recursos.joias.len(),
        recursos.invocacoes.len(),
        recursos.myoboku.iter().map(|treino| (treino.qual, treino.pagina, treino.feitos, treino.faltam.first().map(|ponto| ponto.custo))).collect::<Vec<_>>()
    );
    app.rede.spawn(async move {
        let resultado = async {
            let mut arquivos = Vec::new();
            for caminho in comp::ARQUIVOS {
                arquivos.push(publicacao.atender(caminho, 0).await?.ok_or("O jogo não publica mais as fichas.")?);
            }
            let (mut origens, mut da_bolsa) = (Vec::new(), Vec::new());
            if aba == comp::Aba::Evoluir {
                for caminho in [comp::evoluir::ALBUM, comp::evoluir::LOJA] {
                    origens.extend(publicacao.atender(caminho, 0).await.ok().flatten());
                }
            }
            // A Stack conta os pacotes do Monte Myoboku.
            if matches!(aba, comp::Aba::Evoluir | comp::Aba::Stack) {
                for caminho in comp::pacotes::ARQUIVOS {
                    da_bolsa.extend(publicacao.atender(caminho, 0).await.ok().flatten());
                }
            }
            let (mut dos_custos, mut dos_extras) = (Vec::new(), Vec::new());
            if aba == comp::Aba::Stack {
                for caminho in comp::alocar::ARQUIVOS {
                    dos_custos.extend(publicacao.atender(caminho, 0).await.ok().flatten());
                }
                for caminho in comp::alocar::extras::ARQUIVOS {
                    dos_extras.extend(publicacao.atender(caminho, 0).await.ok().flatten());
                }
            }
            // A conta demora: fora das threads da rede.
            let conta = tokio::task::spawn_blocking(move || {
                let mut fichas = comp::Fichas::ler(std::array::from_fn(|i| arquivos[i].as_slice()))?;
                if let [album, loja] = &origens[..]
                    && let Err(e) = fichas.ler_origens(album, loja)
                {
                    tracing::warn!("Comp: sem a origem dos ninjas: {e}");
                }
                if let [cartas, itens, premios, vem, invocacoes] = &da_bolsa[..] {
                    let catalogo = comp::pacotes::Catalogo::ler([cartas, itens, premios, vem, invocacoes]);
                    fichas.pacotes = catalogo.inspect_err(|e| tracing::warn!("Comp: sem os pacotes: {e}")).ok();
                }
                if let [ajuda, pergaminhos, folhas] = &dos_custos[..] {
                    let custos = comp::alocar::Tabelas::ler([ajuda, pergaminhos, folhas]);
                    fichas.custos = custos.inspect_err(|e| tracing::warn!("Comp: sem os custos: {e}")).ok();
                }
                if let (Some(custos), [joias, invocacoes, livros, desenhos, casas, avancos]) = (&mut fichas.custos, &dos_extras[..]) {
                    let extras = comp::alocar::extras::Tabelas::ler([joias, invocacoes, livros, desenhos, casas, avancos]);
                    custos.extras = extras.inspect_err(|e| tracing::warn!("Comp: sem as joias e invocações: {e}")).ok();
                }
                let desistiu = || app.comp.lock().unwrap().0 != pedido;
                comp::montar(&fichas, conta, aba, &desistiu)
            });
            let montagem = conta.await.map_err(|e| e.to_string())??;
            // Sem um desenho a tela mostra só o nome.
            let mut imagens = HashMap::new();
            for caminho in montagem.imagens() {
                if !imagens.contains_key(caminho)
                    && let Ok(Some(imagem)) = publicacao.atender(caminho, 0).await
                {
                    imagens.insert(caminho.to_owned(), imagem);
                }
            }
            Ok((montagem, imagens))
        };
        let resultado: Result<_, String> = resultado.await;
        let resultado = match resultado {
            Ok((montagem, imagens)) => Comp::Pronto(montagem, imagens),
            Err(e) => {
                tracing::warn!("Comp: {e}");
                Comp::Falhou(e)
            }
        };
        let mut comp = app.comp.lock().unwrap();
        if comp.0 == pedido {
            comp.1 = resultado;
        }
    });
}

/// Em JSON: `andamento` enquanto o jogo manda o que falta, `erro`, ou `montagem` e `imagens` (os bytes de cada
/// uma); nada enquanto a conta não termina. Os pedidos ao jogo só andam aqui. Devolver com `en_liberar`.
#[unsafe(no_mangle)]
pub extern "C" fn en_comp() -> *mut c_char {
    let pedindo = if let Comp::Pedindo(aba, patente) = app().comp.lock().unwrap().1 { Some((aba, patente)) } else { None };
    if let Some((aba, patente)) = pedindo {
        if let Some(andamento) = com_jogo(Jogo::andar_pedidos).flatten() {
            return devolver(serde_json::json!({ "andamento": andamento }).to_string());
        }
        montar_comp(aba, patente);
    }
    match &app().comp.lock().unwrap().1 {
        Comp::Pensando | Comp::Pedindo(..) => std::ptr::null_mut(),
        Comp::Falhou(erro) => devolver(serde_json::json!({ "erro": erro }).to_string()),
        Comp::Pronto(montagem, imagens) => {
            devolver(serde_json::json!({ "montagem": montagem, "imagens": imagens }).to_string())
        }
    }
}

/// Quantas das últimas lutas de PvP o jogador venceu, vezes 100, mais quantas foram.
#[unsafe(no_mangle)]
pub extern "C" fn en_placar() -> i32 {
    let [venceu, lutas] = com_jogo(|jogo| jogo.anotador.registro.recentes(registro::PVP)).unwrap_or_default();
    (venceu * 100 + lutas) as i32
}

/// Põe um time na formação do jogo; anda com os quadros e sai em `en_aplicacao`. `patente` é a do Teste do Ápice, de 0
/// Genin a 5 Sábio, ou -1 para a formação normal.
/// `time` são quatro `ninja:casa` separados por vírgula. `resto` é o `para_o_resto` da sugestão, para deixar tudo pronto,
/// ou vazio para mexer só na formação.
/// # Safety
/// `time` e `resto` devem ser textos C válidos.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_aplicar(patente: i32, time: *const c_char, resto: *const c_char) {
    let (time, resto) = unsafe { (ler(time), ler(resto)) };
    let posto = |posto: &str| posto.split_once(':').and_then(|(id, casa)| Some((id.parse().ok()?, casa.parse().ok()?)));
    let time = time.split(',').filter_map(posto).collect();
    let onde = u32::try_from(patente).map_or(aplicar::Onde::Normal, aplicar::Onde::Apice);
    com_jogo(|jogo| {
        // Uma troca no meio não pode ser abandonada.
        if jogo.aplicar.as_ref().is_none_or(aplicar::Aplicar::acabou) {
            jogo.aplicar = Some(aplicar::Aplicar::novo(onde, time, aplicar::etapas(onde, &resto)));
        }
    });
}

/// Em JSON, `andamento`, `feito` ou `erro`, com o que dizer ao jogador; em `partes`, como foi cada uma, e em `parou`, por
/// que não foi até o fim. Nulo se nada foi pedido.
#[unsafe(no_mangle)]
pub extern "C" fn en_aplicacao() -> *mut c_char {
    let estado = com_jogo(|jogo| jogo.aplicar.as_ref().map(|aplicar| aplicar.relato().to_string()));
    estado.flatten().map_or(std::ptr::null_mut(), devolver)
}

/// Baixa os arquivos antes de jogar: todos, ou todos menos lutas e animações de história.
#[unsafe(no_mangle)]
pub extern "C" fn en_baixar(tudo: bool) {
    let app = app();
    let publicacao = async { Publicacao::abrir(app.armazem.clone()).await.map(Arc::new) };
    app.antecipado.clone().comecar(app.rede.handle(), publicacao, Trabalho::Baixar { tudo, de_fundo: false });
}

/// Confere os arquivos que estão no aparelho e baixa de novo só os danificados, e os necessários para entrar
/// que faltarem. Para com `en_parar_de_baixar`.
#[unsafe(no_mangle)]
pub extern "C" fn en_reparar() {
    let app = app();
    let publicacao = async { Publicacao::abrir(app.armazem.clone()).await.map(Arc::new) };
    app.antecipado.clone().comecar(app.rede.handle(), publicacao, Trabalho::Reparar);
}

/// Com o jogo aberto, baixa o resto aos poucos, sem atrapalhar o que o jogo pede.
#[unsafe(no_mangle)]
pub extern "C" fn en_baixar_jogando() {
    let app = app();
    if let Some(publicacao) = com_jogo(|jogo| jogo.publicacao.clone()) {
        let trabalho = Trabalho::Baixar { tudo: false, de_fundo: true };
        app.antecipado.clone().comecar(app.rede.handle(), async { Ok(publicacao) }, trabalho);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn en_parar_de_baixar() {
    app().antecipado.parar();
}

/// Só na prova automática: decodifica um vídeo de luta com o iOS e anota o resultado em `pasta`.
/// # Safety
/// `pasta` deve ser um texto C válido.
#[cfg(target_abi = "sim")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_provar_video(pasta: *const c_char) {
    let pasta = PathBuf::from(unsafe { ler(pasta) });
    let app = app();
    app.rede.spawn(async move {
        let resultado = async {
            let publicacao = Publicacao::abrir(app.armazem.clone()).await?;
            let flv = publicacao.atender("assets/battle/video/YOUyd_over.flv", 0).await?.ok_or("vídeo não publicado")?;
            video::provar(&flv, &pasta)
        };
        let texto = resultado.await.unwrap_or_else(|e| format!("FALHOU: {e}"));
        let _ = std::fs::write(pasta.join("video.txt"), texto);
    });
}
