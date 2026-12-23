//! Pedidos de arquivos pela rede do próprio iOS (URLSession, em AppNativo/App.swift): a mesma família de
//! protocolos do navegador (HTTP/2 e HTTP/3), com uma conexão só para todos os arquivos. No computador, onde
//! ela não existe, os pedidos saem pelo reqwest.

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::OnceLock;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

/// Começa um pedido. `inicio` é o primeiro byte que falta; `alca` volta nas funções `en_rede_…`.
pub type Pedir = unsafe extern "C" fn(endereco: *const c_char, inicio: u64, alca: *mut c_void);

static SISTEMA: OnceLock<Pedir> = OnceLock::new();

enum Evento {
    Resposta { status: u16, inicio: u64 },
    Dados(Vec<u8>),
    Fim(Option<String>),
}

#[unsafe(no_mangle)]
pub extern "C" fn en_usar_rede(pedir: Pedir) {
    let _ = SISTEMA.set(pedir);
}

/// # Safety
/// `alca` deve ser a de um pedido que ainda não terminou.
unsafe fn enviar(alca: *mut c_void, evento: Evento) -> bool {
    unsafe { &*alca.cast::<UnboundedSender<Evento>>() }.send(evento).is_ok()
}

/// Devolve falso se ninguém mais espera o arquivo; o pedido deve então ser cancelado (e terminado).
/// # Safety
/// `alca` deve ser a de um pedido que ainda não terminou.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_rede_resposta(alca: *mut c_void, status: u16, inicio: u64) -> bool {
    unsafe { enviar(alca, Evento::Resposta { status, inicio }) }
}

/// # Safety
/// Como `en_rede_resposta`; `dados` deve ter `tamanho` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_rede_dados(alca: *mut c_void, dados: *const u8, tamanho: usize) -> bool {
    let dados = unsafe { std::slice::from_raw_parts(dados, tamanho) }.to_vec();
    unsafe { enviar(alca, Evento::Dados(dados)) }
}

/// Último aviso de um pedido; depois dele a alça não vale mais. `erro` é nulo se deu certo.
/// # Safety
/// `alca` deve ser a de um pedido que ainda não terminou.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn en_rede_fim(alca: *mut c_void, erro: *const c_char) {
    let erro = (!erro.is_null()).then(|| unsafe { CStr::from_ptr(erro) }.to_string_lossy().into_owned());
    let canal = unsafe { Box::from_raw(alca.cast::<UnboundedSender<Evento>>()) };
    let _ = canal.send(Evento::Fim(erro));
}

/// Pede o que falta de `dados` e junta o que chegar, mesmo que a conexão caia no meio.
pub async fn continuar(cliente: &reqwest::Client, endereco: &str, dados: &mut Vec<u8>) -> Result<(), String> {
    match SISTEMA.get() {
        Some(pedir) => pelo_sistema(*pedir, endereco, dados).await,
        None => pelo_reqwest(cliente, endereco, dados).await,
    }
}

/// Confere se a resposta continua `dados`, ou se é preciso recomeçar.
fn conferir(status: u16, inicio: u64, endereco: &str, dados: &mut Vec<u8>) -> Result<(), String> {
    if status == 206 && inicio == dados.len() as u64 {
        return Ok(());
    }
    dados.clear();
    if status == 200 { Ok(()) } else { Err(format!("O site respondeu {status} para {endereco}")) }
}

async fn pelo_sistema(pedir: Pedir, endereco: &str, dados: &mut Vec<u8>) -> Result<(), String> {
    let texto = CString::new(endereco).map_err(|e| e.to_string())?;
    let (envio, mut chegada) = unbounded_channel();
    let alca = Box::into_raw(Box::new(envio)).cast::<c_void>();
    unsafe { pedir(texto.as_ptr(), dados.len() as u64, alca) };
    let mut respondeu = false;
    while let Some(evento) = chegada.recv().await {
        match evento {
            Evento::Resposta { status, inicio } => {
                conferir(status, inicio, endereco, dados)?;
                respondeu = true;
            }
            Evento::Dados(pedaco) => dados.extend_from_slice(&pedaco),
            Evento::Fim(None) if respondeu => return Ok(()),
            Evento::Fim(erro) => return Err(erro.unwrap_or_else(|| "Sem resposta.".into())),
        }
    }
    Err("O pedido foi abandonado.".into())
}

async fn pelo_reqwest(cliente: &reqwest::Client, endereco: &str, dados: &mut Vec<u8>) -> Result<(), String> {
    use reqwest::header::{CONTENT_RANGE, RANGE};
    let mut pedido = cliente.get(endereco);
    if !dados.is_empty() {
        pedido = pedido.header(RANGE, format!("bytes={}-", dados.len()));
    }
    let mut resposta = pedido.send().await.map_err(|e| e.to_string())?;
    let inicio = resposta
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|faixa| faixa.to_str().ok()?.strip_prefix("bytes ")?.split('-').next()?.parse().ok())
        .unwrap_or(0);
    conferir(resposta.status().as_u16(), inicio, endereco, dados)?;
    while let Some(pedaco) = resposta.chunk().await.map_err(|e| e.to_string())? {
        dados.extend_from_slice(&pedaco);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Faz o papel do Swift: responde em outra thread, corta uma vez no meio e continua de onde parou.
    unsafe extern "C" fn sistema_de_mentira(_: *const c_char, inicio: u64, alca: *mut c_void) {
        let alca = alca as usize;
        std::thread::spawn(move || unsafe {
            let alca = alca as *mut c_void;
            let tudo = b"conteudo inteiro";
            assert!(en_rede_resposta(alca, if inicio == 0 { 200 } else { 206 }, inicio));
            let resto = &tudo[inicio as usize..];
            let parte = if inicio == 0 { &resto[..5] } else { resto };
            assert!(en_rede_dados(alca, parte.as_ptr(), parte.len()));
            let erro = CString::new("caiu").unwrap();
            en_rede_fim(alca, if inicio == 0 { erro.as_ptr() } else { std::ptr::null() });
        });
    }

    #[test]
    fn pedido_pelo_sistema_continua_de_onde_parou() {
        let rede = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let mut dados = Vec::new();
        let caiu = rede.block_on(pelo_sistema(sistema_de_mentira, "x", &mut dados));
        assert_eq!(caiu, Err("caiu".into()));
        assert_eq!(dados, b"conte");
        assert_eq!(rede.block_on(pelo_sistema(sistema_de_mentira, "x", &mut dados)), Ok(()));
        assert_eq!(dados, b"conteudo inteiro");
    }
}
