//! Arquivos do jogo: lê a publicação do site e guarda cada objeto dentro do app, com o sha256 conferido.
//! As regras de caminho são as mesmas de tradutor.js e manifesto.js, do site.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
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
    cliente: reqwest::Client,
    vagas: tokio::sync::Semaphore,
    pub baixados: AtomicU64,
    pub do_aparelho: AtomicU64,
}

impl Armazem {
    pub fn novo(pasta: PathBuf, cliente: reqwest::Client) -> Self {
        Self {
            pasta,
            cliente,
            vagas: tokio::sync::Semaphore::new(8),
            baixados: AtomicU64::new(0),
            do_aparelho: AtomicU64::new(0),
        }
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
        self.baixar(hash).await
    }

    async fn baixar(&self, hash: &Hash) -> Result<Vec<u8>, String> {
        let _vaga = self.vagas.acquire().await.map_err(|e| e.to_string())?;
        let nome = hex(hash);
        let endereco = format!("{ORIGEM}/cliente/objetos/{}/{nome}", &nome[..2]);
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

/// Baixa um endereço do site, com até 4 tentativas, e confere o sha256 quando ele é conhecido.
async fn baixar(cliente: &reqwest::Client, endereco: &str, hash: Option<&Hash>) -> Result<Vec<u8>, String> {
    let mut erro = String::new();
    for tentativa in 0..4u64 {
        tokio::time::sleep(Duration::from_millis(700 * tentativa)).await;
        match tentar(cliente, endereco).await {
            Ok(dados) if hash.is_none_or(|h| Hash::from(Sha256::digest(&dados)) == *h) => return Ok(dados),
            Ok(_) => erro = "O arquivo baixado não confere.".into(),
            Err(e) => erro = e,
        }
        tracing::warn!("Tentativa {}: {erro}", tentativa + 1);
    }
    Err(erro)
}

async fn tentar(cliente: &reqwest::Client, endereco: &str) -> Result<Vec<u8>, String> {
    let resposta = cliente.get(endereco).send().await.map_err(|e| e.to_string())?;
    if !resposta.status().is_success() {
        return Err(format!("O site respondeu {} para {endereco}", resposta.status().as_u16()));
    }
    Ok(resposta.bytes().await.map_err(|e| e.to_string())?.to_vec())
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
    pub parar: AtomicBool,
    pub feitos: AtomicU64,
    pub total: AtomicU64,
    pub falhas: AtomicU64,
}

/// O que não entra no download parcial: lutas e animações de história, que somam a maior parte dos 9 GB.
const SO_NO_COMPLETO: [&str; 3] = ["assets/battle/", "assets/rumorplot/", "assets/plot/"];

impl Antecipado {
    pub async fn baixar(self: Arc<Self>, publicacao: Arc<Publicacao>, tudo: bool) {
        let armazem = publicacao.armazem.clone();
        let mut lista: Vec<(Hash, u64)> = publicacao
            .mapa
            .entradas
            .iter()
            .filter(|(caminho, _)| tudo || !SO_NO_COMPLETO.iter().any(|pasta| caminho.starts_with(pasta)))
            .map(|(_, item)| *item)
            .collect();
        lista.sort_unstable();
        lista.dedup_by_key(|(hash, _)| *hash);
        self.feitos.store(0, Relaxed);
        self.falhas.store(0, Relaxed);
        self.total.store(lista.iter().map(|(_, t)| t).sum(), Relaxed);
        let fila = Arc::new(std::sync::Mutex::new(lista));
        let mut tarefas = tokio::task::JoinSet::new();
        for _ in 0..6 {
            let (eu, armazem, fila) = (self.clone(), armazem.clone(), fila.clone());
            tarefas.spawn(async move {
                while !eu.parar.load(Relaxed) {
                    let Some((hash, tamanho)) = fila.lock().unwrap().pop() else { break };
                    let guardado = tokio::fs::try_exists(armazem.lugar(&hash)).await.unwrap_or(false);
                    if !guardado && let Err(e) = armazem.baixar(&hash).await {
                        tracing::error!("Download antecipado: {e}");
                        // Site ou internet fora: não insiste em milhares de arquivos.
                        if eu.falhas.fetch_add(1, Relaxed) >= 20 {
                            break;
                        }
                    }
                    eu.feitos.fetch_add(tamanho, Relaxed);
                }
            });
        }
        while tarefas.join_next().await.is_some() {}
        self.ativo.store(false, Relaxed);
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

    #[test]
    fn recusa_hash_invalido() {
        assert!(ler_hash("zz").is_err());
        assert!(ler_hash(&"g".repeat(64)).is_err());
        assert_eq!(ler_hash(&"0a".repeat(32)).unwrap(), [10; 32]);
    }
}
