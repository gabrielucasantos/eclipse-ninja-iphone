//! Arquivos do jogo: lê a publicação do site e guarda cada objeto dentro do app, com o sha256 conferido.
//! As regras de caminho são as mesmas de tradutor.js e manifesto.js, do site.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

pub const ORIGEM: &str = "https://eclipseninja-teste.duckdns.org";
const PREFIXO_VERSAO: &str = "en_narutoalpha";
const FONTES: [&str; 4] = ["Regular", "Bold", "Italic", "BoldItalic"];

pub type Hash = [u8; 32];

#[derive(Deserialize)]
struct Versao {
    formato: u32,
    versao: u32,
    web: Option<VersaoWeb>,
}

#[derive(Deserialize)]
struct VersaoWeb {
    sha256: String,
}

#[derive(Deserialize)]
struct Manifesto {
    formato: u32,
    versao: u32,
    arquivos: HashMap<String, Item>,
    web: ManifestoWeb,
}

#[derive(Deserialize)]
struct ManifestoWeb {
    login: Login,
}

#[derive(Deserialize)]
struct Item {
    h: String,
    #[serde(default)]
    t: u64,
}

#[derive(Deserialize)]
struct Login {
    caminho: String,
    uin: String,
    base: String,
    modelo: Item,
}

pub fn hex(hash: &Hash) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

fn ler_hash(texto: &str) -> Result<Hash, String> {
    let mut saida = [0; 32];
    if texto.len() != 64 || !texto.is_ascii() {
        return Err("Hash inválido na publicação.".into());
    }
    for (i, byte) in saida.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).map_err(|_| "Hash inválido na publicação.")?;
    }
    Ok(saida)
}

/// Mapa de caminho (minúsculas) para objeto.
#[derive(Default)]
pub struct Mapa {
    entradas: HashMap<Box<str>, (Hash, u64)>,
    /// Pastas EN_NarutoAlpha…, da versão mais nova para a mais velha.
    pastas_de_versao: Vec<String>,
}

fn ordem_de_versao(pasta: &str) -> Vec<u64> {
    pasta.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

fn normalizar(caminho: &str) -> String {
    let caminho = caminho.split(['?', '#']).next().unwrap_or_default();
    let decodificado = percent_encoding::percent_decode_str(caminho)
        .decode_utf8()
        .map_or_else(|_| caminho.to_owned(), |texto| texto.into_owned());
    decodificado.replace(" -relaunched", "").trim_start_matches('/').to_lowercase()
}

impl Mapa {
    fn novo(arquivos: impl IntoIterator<Item = (String, Hash, u64)>) -> Self {
        let mut mapa = Self::default();
        for (caminho, hash, tamanho) in arquivos {
            let chave = caminho.to_lowercase();
            if chave.starts_with(PREFIXO_VERSAO)
                && let Some((pasta, _)) = chave.split_once('/')
                && !mapa.pastas_de_versao.iter().any(|p| p == pasta)
            {
                mapa.pastas_de_versao.push(pasta.to_owned());
            }
            mapa.entradas.insert(chave.into(), (hash, tamanho));
        }
        mapa.pastas_de_versao.sort_by_key(|p| std::cmp::Reverse(ordem_de_versao(p)));
        mapa
    }

    /// Caminho publicado que atende o pedido, com ou sem a pasta de versão na frente.
    fn resolver(&self, pedido: &str) -> Option<(String, Hash)> {
        let achar = |chave: String| self.entradas.get(chave.as_str()).map(|(hash, _)| (chave, *hash));
        let chave = normalizar(pedido);
        let resto = chave
            .split_once('/')
            .filter(|_| chave.starts_with(PREFIXO_VERSAO))
            .map(|(_, resto)| resto.to_owned());
        achar(chave).or_else(|| {
            let resto = resto?;
            achar(resto.clone())
                .or_else(|| self.pastas_de_versao.iter().find_map(|pasta| achar(format!("{pasta}/{resto}"))))
        })
    }
}

/// Guarda os objetos em <pasta>/aa/<sha256>. O nome é o conteúdo, então nunca ficam velhos.
pub struct Armazem {
    pasta: PathBuf,
    /// Endereço do site; só os testes usam outro.
    origem: String,
    cliente: reqwest::Client,
    vagas: tokio::sync::Semaphore,
    /// Downloads em andamento: quem pede o mesmo arquivo espera o primeiro terminar.
    andamento: Mutex<HashMap<Hash, Weak<tokio::sync::Mutex<()>>>>,
    /// Arquivos que o jogo está esperando agora; o download de fundo cede a vez a eles.
    esperando: AtomicU64,
    pub baixados: AtomicU64,
    pub do_aparelho: AtomicU64,
}

impl Armazem {
    pub fn novo(pasta: PathBuf, cliente: reqwest::Client) -> Self {
        Self {
            pasta,
            origem: ORIGEM.to_owned(),
            cliente,
            vagas: tokio::sync::Semaphore::new(8),
            andamento: Mutex::default(),
            esperando: AtomicU64::new(0),
            baixados: AtomicU64::new(0),
            do_aparelho: AtomicU64::new(0),
        }
    }

    /// Um arquivo do próprio app, na mesma pasta.
    pub fn ao_lado(&self, nome: &str) -> PathBuf {
        self.pasta.join(nome)
    }

    fn lugar(&self, hash: &Hash) -> PathBuf {
        let nome = hex(hash);
        self.pasta.join(&nome[..2]).join(nome)
    }

    pub async fn pegar(&self, hash: &Hash) -> Result<Vec<u8>, String> {
        if let Ok(dados) = tokio::fs::read(self.lugar(hash)).await {
            self.do_aparelho.fetch_add(1, Relaxed);
            return Ok(dados);
        }
        self.esperando.fetch_add(1, Relaxed);
        let resultado = self.baixar_uma_vez(hash).await;
        self.esperando.fetch_sub(1, Relaxed);
        resultado
    }

    /// O conteúdo do arquivo guardado ainda é o publicado? `None` se ele não está no aparelho.
    async fn intacto(&self, hash: &Hash) -> Option<bool> {
        let (lugar, hash) = (self.lugar(hash), *hash);
        let conferir = move || {
            let mut arquivo = match std::fs::File::open(lugar) {
                Ok(arquivo) => arquivo,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
                Err(_) => return Some(false),
            };
            let mut conta = Sha256::new();
            Some(std::io::copy(&mut arquivo, &mut conta).is_ok() && Hash::from(conta.finalize()) == hash)
        };
        tokio::task::spawn_blocking(conferir).await.unwrap_or(Some(false))
    }

    /// Baixa de novo o arquivo se ele está danificado, ou se falta e `essencial`. Diz se precisou.
    async fn reparar(&self, hash: &Hash, essencial: bool) -> Result<bool, String> {
        match self.intacto(hash).await {
            Some(true) => return Ok(false),
            None if !essencial => return Ok(false),
            None => {}
            Some(false) => {
                tracing::warn!("Arquivo danificado: {}", hex(hash));
                // Sem ele aqui, o jogo o baixa quando precisar, mesmo que o download de agora falhe.
                tokio::fs::remove_file(self.lugar(hash)).await.map_err(|e| e.to_string())?;
            }
        }
        self.baixar_uma_vez(hash).await.map(|_| true)
    }

    async fn baixar_uma_vez(&self, hash: &Hash) -> Result<Vec<u8>, String> {
        let vez = {
            let mut andamento = self.andamento.lock().unwrap();
            andamento.retain(|_, vez| vez.strong_count() > 0);
            let vez = andamento.get(hash).and_then(Weak::upgrade).unwrap_or_default();
            andamento.insert(*hash, Arc::downgrade(&vez));
            vez
        };
        let _minha = vez.lock().await;
        // Outro pedido pode ter acabado de baixar.
        match tokio::fs::read(self.lugar(hash)).await {
            Ok(dados) => Ok(dados),
            Err(_) => self.baixar(hash).await,
        }
    }

    async fn baixar(&self, hash: &Hash) -> Result<Vec<u8>, String> {
        let _vaga = self.vagas.acquire().await.map_err(|e| e.to_string())?;
        let nome = hex(hash);
        let endereco = format!("{}/cliente/objetos/{}/{nome}", self.origem, &nome[..2]);
        let dados = baixar(&self.cliente, &endereco, Some(hash)).await?;
        if let Err(e) = self.gravar(hash, &dados).await {
            // Sem espaço, por exemplo: o jogo segue com o que baixou, só não fica guardado.
            tracing::error!("Não guardou {nome}: {e}");
        }
        self.baixados.fetch_add(1, Relaxed);
        Ok(dados)
    }

    /// Grava em nome provisório e renomeia: um arquivo pela metade nunca fica com o nome final.
    async fn gravar(&self, hash: &Hash, dados: &[u8]) -> std::io::Result<()> {
        static NUMERO: AtomicU64 = AtomicU64::new(0);
        let lugar = self.lugar(hash);
        let provisorio = lugar.with_extension(format!("p{}", NUMERO.fetch_add(1, Relaxed)));
        if let Some(pasta) = lugar.parent() {
            tokio::fs::create_dir_all(pasta).await?;
        }
        let resultado = match tokio::fs::write(&provisorio, dados).await {
            Ok(()) => tokio::fs::rename(&provisorio, &lugar).await,
            falha => falha,
        };
        if resultado.is_err() {
            let _ = tokio::fs::remove_file(&provisorio).await;
        }
        resultado
    }
}

/// Espera inicial entre tentativas, em milissegundos; dobra a cada falha seguida.
const ESPERA: u64 = if cfg!(test) { 5 } else { 500 };

/// Baixa um endereço do site e confere o sha256 quando ele é conhecido. O site é lento e às vezes corta no
/// meio: enquanto chega alguma coisa, continua de onde parou; desiste após 6 tentativas seguidas sem avanço,
/// cada vez mais espaçadas para não parecer um ataque ao servidor.
async fn baixar(cliente: &reqwest::Client, endereco: &str, hash: Option<&Hash>) -> Result<Vec<u8>, String> {
    let mut dados = Vec::new();
    let mut sem_avanco = 0;
    loop {
        let antes = dados.len();
        let erro = match crate::rede::continuar(cliente, endereco, &mut dados).await {
            Ok(()) if hash.is_none_or(|h| Hash::from(Sha256::digest(&dados)) == *h) => return Ok(dados),
            Ok(()) => {
                dados.clear();
                "O arquivo baixado não confere.".to_owned()
            }
            Err(e) => e,
        };
        sem_avanco = if dados.len() > antes { 0 } else { sem_avanco + 1 };
        tracing::warn!("Parou em {} bytes: {erro}", dados.len());
        if sem_avanco == 6 {
            return Err(erro);
        }
        tokio::time::sleep(Duration::from_millis(ESPERA << sem_avanco)).await;
    }
}

/// Uma versão publicada do jogo, pronta para atender os pedidos do Ruffle.
pub struct Publicacao {
    versao: u32,
    sha: Hash,
    mapa: Mapa,
    login: Login,
    pub armazem: Arc<Armazem>,
}

impl Publicacao {
    pub async fn abrir(armazem: Arc<Armazem>) -> Result<Self, String> {
        let doc = baixar(&armazem.cliente, &format!("{ORIGEM}/cliente/versao.json"), None).await?;
        let doc: Versao = serde_json::from_slice(&doc).map_err(|_| "versao.json fora do formato.")?;
        let web = doc.web.filter(|_| doc.formato == 1).ok_or("O jogo não está publicado para o navegador agora.")?;
        let sha = ler_hash(&web.sha256)?;
        // Com a lista danificada, nem o reparo começaria.
        armazem.reparar(&sha, true).await?;
        let fechado = armazem.pegar(&sha).await?;
        let mut aberto = Vec::new();
        flate2::read::GzDecoder::new(&fechado[..])
            .take(128 * 1024 * 1024)
            .read_to_end(&mut aberto)
            .map_err(|_| "O manifesto está danificado.")?;
        let manifesto: Manifesto = serde_json::from_slice(&aberto).map_err(|_| "O manifesto está danificado.")?;
        if manifesto.formato != 1 || manifesto.versao != doc.versao {
            return Err("O manifesto é de outra versão.".into());
        }
        let arquivos = manifesto
            .arquivos
            .into_iter()
            .map(|(caminho, item)| Ok((caminho, ler_hash(&item.h)?, item.t)))
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self { versao: doc.versao, sha, mapa: Mapa::novo(arquivos), login: manifesto.web.login, armazem })
    }

    /// Endereço-base que o jogo enxerga; o mesmo da página do site.
    pub fn base(&self, uin: u32) -> String {
        format!("{ORIGEM}/launcher/jogar/a/{}.{}/u{uin}", self.versao, hex(&self.sha))
    }

    /// Conteúdo de um caminho pedido pelo jogo; `Ok(None)` se ele não existe na publicação.
    pub async fn atender(&self, pedido: &str, uin: u32) -> Result<Option<Vec<u8>>, String> {
        let Some((caminho, hash)) = self.mapa.resolver(pedido) else {
            return Ok(None);
        };
        if caminho != self.login.caminho.to_lowercase() {
            return self.armazem.pegar(&hash).await.map(Some);
        }
        let modelo = self.armazem.pegar(&ler_hash(&self.login.modelo.h)?).await?;
        let modelo = String::from_utf8(modelo).map_err(|_| "Modelo do login fora do formato.")?;
        if !modelo.contains(&self.login.uin) || !modelo.contains(&self.login.base) {
            return Err("Modelo do login fora do formato.".into());
        }
        let pronto = modelo.replace(&self.login.uin, &uin.to_string()).replace(&self.login.base, &self.base(uin));
        Ok(Some(pronto.into_bytes()))
    }

    /// Baixa o que o jogo pede até entrar no mundo. Se um desses arquivos demora, o cliente desiste de
    /// esperar e segue sem ele (sem o menu principal, por exemplo); por isso vêm antes de o jogo abrir.
    pub async fn preparar_entrada(&self, avisar: impl Fn(u64, u64)) -> Result<(), String> {
        use futures::StreamExt;
        let mut faltam = Vec::new();
        for caminho in include_str!("entrada.txt").lines() {
            if let Some((hash, tamanho)) = self.mapa.entradas.get(caminho)
                && !tokio::fs::try_exists(self.armazem.lugar(hash)).await.unwrap_or(false)
            {
                faltam.push((*hash, *tamanho));
            }
        }
        let total = faltam.iter().map(|(_, t)| t).sum();
        let mut feito = 0;
        let mut downloads = futures::stream::iter(faltam)
            .map(async |(hash, tamanho)| self.armazem.pegar(&hash).await.map(|_| tamanho))
            .buffer_unordered(6);
        while let Some(resultado) = downloads.next().await {
            feito += resultado.map_err(|_| "O site do jogo parou de responder. Tente de novo; o que já baixou está guardado.")?;
            avisar(feito, total);
        }
        Ok(())
    }

    /// O que o reparo confere: tudo o que está no aparelho, e o necessário para entrar mesmo que falte.
    fn para_reparar(&self) -> Vec<(Hash, u64, bool)> {
        let essenciais: HashSet<Hash> = include_str!("entrada.txt")
            .lines()
            .filter_map(|caminho| self.mapa.entradas.get(caminho).map(|(hash, _)| *hash))
            .collect();
        let mut lista: HashMap<Hash, u64> = self.mapa.entradas.values().copied().collect();
        if let Ok(modelo) = ler_hash(&self.login.modelo.h) {
            lista.insert(modelo, self.login.modelo.t);
        }
        lista
            .into_iter()
            .map(|(hash, tamanho)| (hash, tamanho, essenciais.contains(&hash)))
            .filter(|(hash, _, essencial)| *essencial || self.armazem.lugar(hash).exists())
            .collect()
    }

    pub async fn fontes(&self) -> Result<Vec<Vec<u8>>, String> {
        let pasta = self.armazem.pasta.join("fontes");
        tokio::fs::create_dir_all(&pasta).await.map_err(|e| e.to_string())?;
        let mut fontes = Vec::new();
        for estilo in FONTES {
            let nome = format!("LiberationSans-{estilo}.ttf");
            let lugar = pasta.join(&nome);
            let dados = match tokio::fs::read(&lugar).await {
                Ok(dados) => dados,
                Err(_) => {
                    let dados =
                        baixar(&self.armazem.cliente, &format!("{ORIGEM}/launcher/jogar/fontes/{nome}"), None).await?;
                    let provisorio = lugar.with_extension("p");
                    if tokio::fs::write(&provisorio, &dados).await.is_ok() {
                        let _ = tokio::fs::rename(&provisorio, &lugar).await;
                    }
                    dados
                }
            };
            fontes.push(dados);
        }
        Ok(fontes)
    }
}

/// Download antecipado, para o jogo não esperar a rede a cada clique.
#[derive(Default)]
pub struct Antecipado {
    pub ativo: AtomicBool,
    /// Baixando o jogo inteiro, e não só o principal.
    pub tudo: AtomicBool,
    pub feitos: AtomicU64,
    pub total: AtomicU64,
    pub falhas: AtomicU64,
    /// Conferindo os arquivos do aparelho, em vez de baixar os que faltam.
    pub reparando: AtomicBool,
    /// Quantos arquivos o reparo baixou de novo.
    pub reparados: AtomicU64,
    tarefa: Mutex<Option<tokio::task::AbortHandle>>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Trabalho {
    /// `de_fundo`: um arquivo por vez, e só quando o jogo não está esperando nenhum.
    Baixar { tudo: bool, de_fundo: bool },
    Reparar,
}

/// O que não entra no download parcial: lutas e animações de história, que somam a maior parte dos 9 GB.
const SO_NO_COMPLETO: [&str; 3] = ["assets/battle/", "assets/rumorplot/", "assets/plot/"];

impl Antecipado {
    /// Começa o trabalho, no lugar do que estiver em andamento.
    pub fn comecar(
        self: Arc<Self>,
        rede: &tokio::runtime::Handle,
        publicacao: impl Future<Output = Result<Arc<Publicacao>, String>> + Send + 'static,
        trabalho: Trabalho,
    ) {
        self.parar();
        self.ativo.store(true, Relaxed);
        self.tudo.store(matches!(trabalho, Trabalho::Baixar { tudo: true, .. }), Relaxed);
        self.reparando.store(trabalho == Trabalho::Reparar, Relaxed);
        for numero in [&self.feitos, &self.total, &self.falhas, &self.reparados] {
            numero.store(0, Relaxed);
        }
        let eu = self.clone();
        let tarefa = rede.spawn(async move {
            match publicacao.await {
                Ok(publicacao) => match trabalho {
                    Trabalho::Baixar { tudo, de_fundo } => eu.baixar(&publicacao, tudo, de_fundo).await,
                    Trabalho::Reparar => eu.reparar(publicacao).await,
                },
                Err(e) => {
                    tracing::error!("Download antecipado: {e}");
                    eu.falhas.store(1, Relaxed);
                }
            }
            eu.ativo.store(false, Relaxed);
        });
        *self.tarefa.lock().unwrap() = Some(tarefa.abort_handle());
    }

    /// Para na hora, cancelando os pedidos em andamento.
    pub fn parar(&self) {
        if let Some(tarefa) = self.tarefa.lock().unwrap().take() {
            tarefa.abort();
        }
        self.ativo.store(false, Relaxed);
    }

    async fn reparar(&self, publicacao: Arc<Publicacao>) {
        use futures::StreamExt;
        let armazem = publicacao.armazem.clone();
        let lista = tokio::task::spawn_blocking(move || publicacao.para_reparar()).await.unwrap_or_default();
        self.total.store(lista.iter().map(|(_, tamanho, _)| tamanho).sum(), Relaxed);
        let reparar_um = async |(hash, tamanho, essencial): (Hash, u64, bool)| {
            // Site ou internet fora: para, em vez de apagar mais arquivos que não daria para repor agora.
            if self.falhas.load(Relaxed) >= 5 {
                return;
            }
            match armazem.reparar(&hash, essencial).await {
                Ok(precisou) => {
                    self.reparados.fetch_add(precisou.into(), Relaxed);
                    self.feitos.fetch_add(tamanho, Relaxed);
                }
                Err(e) => {
                    tracing::error!("Reparo: {e}");
                    self.falhas.fetch_add(1, Relaxed);
                }
            }
        };
        futures::stream::iter(lista).map(reparar_um).buffer_unordered(4).collect::<()>().await;
    }

    async fn baixar(&self, publicacao: &Publicacao, tudo: bool, de_fundo: bool) {
        use futures::StreamExt;
        let armazem = &publicacao.armazem;
        let mut lista: Vec<(Hash, u64)> = publicacao
            .mapa
            .entradas
            .iter()
            .filter(|(caminho, _)| tudo || !SO_NO_COMPLETO.iter().any(|pasta| caminho.starts_with(pasta)))
            .map(|(_, item)| *item)
            .collect();
        lista.sort_unstable();
        lista.dedup_by_key(|(hash, _)| *hash);
        self.total.store(lista.iter().map(|(_, t)| t).sum(), Relaxed);
        let baixar_um = async |(hash, tamanho): (Hash, u64)| {
            // Site ou internet fora: não insiste em milhares de arquivos.
            if self.falhas.load(Relaxed) >= 5 {
                return;
            }
            if !tokio::fs::try_exists(armazem.lugar(&hash)).await.unwrap_or(false) {
                while de_fundo && armazem.esperando.load(Relaxed) > 0 {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
                if let Err(e) = armazem.baixar_uma_vez(&hash).await {
                    tracing::error!("Download antecipado: {e}");
                    self.falhas.fetch_add(1, Relaxed);
                    return;
                }
            }
            self.feitos.fetch_add(tamanho, Relaxed);
        };
        let simultaneos = if de_fundo { 1 } else { 6 };
        futures::stream::iter(lista).map(baixar_um).buffer_unordered(simultaneos).collect::<()>().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapa() -> Mapa {
        Mapa::novo(
            ["Entry.swf", "EN_NarutoAlpha9.39Build300/m/a.swf", "EN_NarutoAlpha9.63Build302/m/a.swf", "x/ç.png"]
                .into_iter()
                .enumerate()
                .map(|(i, nome)| (nome.to_owned(), [i as u8; 32], 1)),
        )
    }

    #[test]
    fn resolve_como_o_site() {
        let mapa = mapa();
        let achar = |p: &str| mapa.resolver(p).map(|(_, h)| h[0]);
        assert_eq!(achar("/ENTRY.swf?v=1"), Some(0));
        assert_eq!(achar("EN_NarutoAlpha9.99Build1/entry.swf"), Some(0));
        assert_eq!(achar("EN_NarutoAlpha9.39Build300/m/a.swf"), Some(1));
        // Pasta de versão desconhecida: vale a mais nova que tem o arquivo.
        assert_eq!(achar("EN_NarutoAlpha9.99Build1/m/a.swf"), Some(2));
        assert_eq!(achar("x/%C3%A7.png"), Some(3));
        assert_eq!(achar("nada.swf"), None);
    }

    /// Servidor que manda só 10 bytes por conexão e corta, como o site faz às vezes.
    fn servidor_que_corta(conteudo: &'static [u8], aceita_faixa: bool) -> String {
        use std::io::{BufRead, BufReader, Write};
        let escuta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endereco = format!("http://{}/x", escuta.local_addr().unwrap());
        std::thread::spawn(move || {
            for canal in escuta.incoming() {
                let mut canal = canal.unwrap();
                let mut inicio = 0;
                for linha in BufReader::new(canal.try_clone().unwrap()).lines().map_while(Result::ok) {
                    if linha.is_empty() {
                        break;
                    }
                    if let Some(faixa) = linha.to_lowercase().strip_prefix("range: bytes=") {
                        inicio = faixa.trim_end_matches('-').parse().unwrap();
                    }
                }
                let resto = if aceita_faixa { &conteudo[inicio..] } else { conteudo };
                let cabecalho = if aceita_faixa && inicio > 0 {
                    let fim = conteudo.len();
                    format!("206 Partial Content\r\nContent-Range: bytes {inicio}-{}/{fim}", fim - 1)
                } else {
                    "200 OK".to_owned()
                };
                write!(canal, "HTTP/1.1 {cabecalho}\r\nContent-Length: {}\r\n\r\n", resto.len()).unwrap();
                canal.write_all(&resto[..resto.len().min(10)]).unwrap();
            }
        });
        endereco
    }

    #[test]
    fn continua_de_onde_parou() {
        let conteudo = b"um arquivo do jogo com mais de quarenta bytes, cortado varias vezes";
        let hash = Hash::from(Sha256::digest(conteudo));
        let rede = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let cliente = reqwest::Client::new();
        let baixado = rede.block_on(baixar(&cliente, &servidor_que_corta(conteudo, true), Some(&hash)));
        assert_eq!(baixado.unwrap(), conteudo);
        // Sem retomada, o servidor nunca entrega tudo: precisa desistir, e não ficar preso.
        assert!(rede.block_on(baixar(&cliente, &servidor_que_corta(conteudo, false), Some(&hash))).is_err());
    }

    /// Site com estes arquivos, no endereço dos objetos. Conta os pedidos.
    fn site(arquivos: Vec<&'static [u8]>) -> (String, Arc<AtomicU64>) {
        use std::io::{BufRead, BufReader, Write};
        let escuta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endereco = format!("http://{}", escuta.local_addr().unwrap());
        let pedidos = Arc::new(AtomicU64::new(0));
        let conta = pedidos.clone();
        std::thread::spawn(move || {
            for canal in escuta.incoming() {
                let mut canal = canal.unwrap();
                let linhas = BufReader::new(canal.try_clone().unwrap()).lines().map_while(Result::ok);
                let cabecalho: Vec<_> = linhas.take_while(|linha| !linha.is_empty()).collect();
                conta.fetch_add(1, Relaxed);
                let achado = arquivos.iter().find(|dados| cabecalho[0].contains(&hex(&Sha256::digest(dados).into())));
                let (situacao, dados) = achado.map_or(("404 Not Found", &b""[..]), |dados| ("200 OK", *dados));
                write!(canal, "HTTP/1.1 {situacao}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", dados.len()).unwrap();
                canal.write_all(dados).unwrap();
            }
        });
        (endereco, pedidos)
    }

    #[test]
    fn reparo_so_baixa_o_que_precisa() {
        let [bom, ruim, ausente, essencial, modelo] =
            [&b"bom"[..], b"danificado no aparelho", b"nunca foi baixado", b"necessario para entrar", b"modelo"];
        let hash = |dados: &[u8]| Hash::from(Sha256::digest(dados));
        let (origem, pedidos) = site(vec![bom, ruim, ausente, essencial, modelo]);
        let pasta = std::env::temp_dir().join(format!("eclipse-reparo-{}", std::process::id()));
        let mut armazem = Armazem::novo(pasta.clone(), reqwest::Client::new());
        armazem.origem = origem;
        let armazem = Arc::new(armazem);
        let entrada = include_str!("entrada.txt").lines().next().unwrap();
        let arquivos = [("a", bom), ("b", ruim), ("b-repetido", ruim), ("c", ausente), (entrada, essencial)];
        let publicacao = Arc::new(Publicacao {
            versao: 1,
            sha: [0; 32],
            mapa: Mapa::novo(arquivos.map(|(nome, dados)| (nome.to_owned(), hash(dados), dados.len() as u64))),
            login: Login {
                caminho: String::new(),
                uin: String::new(),
                base: String::new(),
                modelo: Item { h: hex(&hash(modelo)), t: modelo.len() as u64 },
            },
            armazem: armazem.clone(),
        });
        let rede = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let trabalho = Antecipado::default();
        rede.block_on(async {
            armazem.gravar(&hash(bom), bom).await.unwrap();
            armazem.gravar(&hash(ruim), b"danificado no aparelhO").await.unwrap();
            armazem.gravar(&hash(modelo), b"").await.unwrap();
            trabalho.reparar(publicacao.clone()).await;
            for dados in [bom, ruim, essencial, modelo] {
                assert_eq!(tokio::fs::read(armazem.lugar(&hash(dados))).await.unwrap(), dados);
            }
        });
        let numeros = |t: &Antecipado| [&t.reparados, &t.falhas].map(|n| n.load(Relaxed));
        assert!(!armazem.lugar(&hash(ausente)).exists());
        assert_eq!(numeros(&trabalho), [3, 0]);
        assert_eq!(trabalho.feitos.load(Relaxed), trabalho.total.load(Relaxed));
        assert_eq!(pedidos.load(Relaxed), 3);
        // Da segunda vez está tudo certo, e nada é baixado.
        let de_novo = Antecipado::default();
        rede.block_on(de_novo.reparar(publicacao));
        assert_eq!((numeros(&de_novo), pedidos.load(Relaxed)), ([0, 0], 3));
        std::fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn lista_de_entrada_no_formato_do_mapa() {
        for caminho in include_str!("entrada.txt").lines() {
            assert_eq!(normalizar(caminho), caminho);
        }
    }

    #[test]
    fn recusa_hash_invalido() {
        assert!(ler_hash("zz").is_err());
        assert!(ler_hash(&"g".repeat(64)).is_err());
        assert_eq!(ler_hash(&"0a".repeat(32)).unwrap(), [10; 32]);
    }
}
