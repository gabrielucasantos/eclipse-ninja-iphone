//! Login e túnel do jogo, do mesmo jeito que o launcher do computador: cada conexão pede um código de
//! entrada de uso único e se identifica com ele no começo do túnel.
//! A senha fica só na memória, enquanto o jogo está aberto, e nunca vai para o registro.

use crate::arquivos::ORIGEM;
use async_channel::{Receiver, Sender};
use futures::{SinkExt, StreamExt};
use reqwest::header::ORIGIN;
use ruffle_core::socket::{ConnectionState, SocketAction, SocketHandle};
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

#[derive(Clone, Copy)]
pub struct Servidor {
    prefixo: &'static str,
    deslocamento: u16,
}

pub const SERVIDORES: [Servidor; 2] =
    [Servidor { prefixo: "", deslocamento: 10000 }, Servidor { prefixo: "/s2", deslocamento: 11000 }];

#[derive(Deserialize, Default)]
#[serde(default)]
struct Corpo {
    uin: serde_json::Value,
    codigo: serde_json::Value,
    mensagem: String,
    erro: String,
}

impl Corpo {
    fn uin(&self) -> Option<u32> {
        como_texto(&self.uin).parse().ok().filter(|uin| *uin > 0)
    }

    /// Texto escrito para o jogador (os códigos curtos de erro não têm espaço).
    fn mensagem(&self) -> Option<String> {
        [&self.mensagem, &self.erro].into_iter().find(|t| t.contains(' ') && t.chars().count() <= 300).cloned()
    }
}

fn como_texto(valor: &serde_json::Value) -> String {
    valor.as_str().map_or_else(|| valor.to_string(), str::to_owned)
}

pub struct Sessao {
    pub uin: u32,
    servidor: Servidor,
    /// Nada na sessão de teste, que abre o jogo sem conta.
    conta: Option<(String, String)>,
    cliente: reqwest::Client,
}

async fn ler(resposta: reqwest::Response) -> (u16, Corpo) {
    let status = resposta.status().as_u16();
    let corpo = resposta.bytes().await.unwrap_or_default();
    (status, serde_json::from_slice(&corpo).unwrap_or_default())
}

fn falha(status: u16, corpo: &Corpo) -> String {
    corpo.mensagem().unwrap_or_else(|| {
        match status {
            401 => "Usuário ou senha errados.",
            403 => "O servidor recusou o pedido.",
            429 => "Muitas tentativas. Espere um pouco e tente de novo.",
            _ => "O servidor está fora do ar ou em manutenção.",
        }
        .into()
    })
}

const SEM_REDE: &str = "Não deu para falar com o servidor. Confira a sua internet.";

async fn pedir_codigo(
    cliente: &reqwest::Client,
    servidor: Servidor,
    (usuario, senha): &(String, String),
) -> Result<(u32, String), String> {
    let formulario = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("usuario", usuario)
        .append_pair("senha", senha)
        .finish();
    let resposta = cliente
        .post(format!("{ORIGEM}{}/teste/codigo-de-entrada", servidor.prefixo))
        .header(ORIGIN, ORIGEM)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(formulario)
        .send()
        .await
        .map_err(|_| SEM_REDE)?;
    let (status, corpo) = ler(resposta).await;
    if status != 200 {
        return Err(falha(status, &corpo));
    }
    let codigo = como_texto(&corpo.codigo);
    match corpo.uin() {
        Some(uin) if !codigo.is_empty() && codigo.is_ascii() => Ok((uin, codigo)),
        _ => Err("Resposta inesperada do servidor.".into()),
    }
}

impl Sessao {
    /// Um nome de arquivo só desta conta neste servidor.
    pub fn apelido(&self) -> String {
        format!("{}-{}", self.servidor.deslocamento, self.uin)
    }

    /// Confere a conta e descobre o personagem.
    pub async fn entrar(
        cliente: reqwest::Client,
        servidor: Servidor,
        usuario: String,
        senha: String,
    ) -> Result<Self, String> {
        let conta = (usuario, senha);
        let (uin, _) = pedir_codigo(&cliente, servidor, &conta).await?;
        Ok(Self { uin, servidor, conta: Some(conta), cliente })
    }

    pub fn de_teste(cliente: reqwest::Client) -> Self {
        Self { uin: 1, servidor: SERVIDORES[0], conta: None, cliente }
    }

    /// Primeiro pacote do túnel: o personagem em 4 bytes e um código novo.
    async fn identificacao(&self) -> Result<Vec<u8>, String> {
        let conta = self.conta.as_ref().ok_or("Sessão de teste, sem conta.")?;
        let (uin, codigo) = pedir_codigo(&self.cliente, self.servidor, conta).await?;
        if uin != self.uin {
            return Err("O personagem associado à conta mudou.".into());
        }
        Ok([&uin.to_be_bytes()[..], codigo.as_bytes()].concat())
    }
}

/// O que aconteceu com a conexão principal (a primeira que abriu); as outras abrem e fecham à vontade.
#[derive(Default)]
pub struct Conexao {
    principal: Mutex<Option<SocketHandle>>,
    pub caiu: AtomicBool,
    pub codigo: AtomicU16,
}

impl Conexao {
    fn abriu(&self, handle: SocketHandle) {
        self.principal.lock().unwrap().get_or_insert(handle);
    }

    fn fechou(&self, handle: SocketHandle, codigo: u16) {
        if self.principal.lock().unwrap().is_none_or(|principal| principal == handle) {
            self.codigo.store(codigo, Relaxed);
            self.caiu.store(true, Relaxed);
        }
    }

    pub fn motivo(&self) -> &'static str {
        match self.codigo.load(Relaxed) {
            4001 => "Sua conta entrou em outro lugar.",
            4002 => "Você saiu da conta em outro lugar.",
            4003 => "A senha da conta foi trocada.",
            4004 => "Sua sessão venceu. Entre de novo.",
            1008 => "O servidor encerrou a conexão. Espere um minuto e entre de novo.",
            _ => "A conexão com o jogo caiu. Entre de novo.",
        }
    }
}

/// Leva uma conexão TCP do jogo por um WebSocket, com os bytes sem mudança nenhuma.
pub async fn tunel(
    sessao: Arc<Sessao>,
    conexao: Arc<Conexao>,
    porta: u16,
    limite: Duration,
    handle: SocketHandle,
    do_jogo: Receiver<Vec<u8>>,
    para_o_jogo: Sender<SocketAction>,
) {
    let abrir = async {
        let primeiro = sessao.identificacao().await?;
        let endereco = format!(
            "{}{}/teste/jogo/{}",
            ORIGEM.replacen("https", "wss", 1),
            sessao.servidor.prefixo,
            porta + sessao.servidor.deslocamento
        );
        // Sem atraso de Nagle: os pacotes do jogo são pequenos.
        let (mut canal, _) = tokio_tungstenite::connect_async_with_config(endereco, None, true)
            .await
            .map_err(|e| e.to_string())?;
        canal.send(Message::binary(primeiro)).await.map_err(|e| e.to_string())?;
        match canal.next().await {
            Some(Ok(Message::Binary(dados))) if dados[..] == [1] => Ok(canal),
            Some(Ok(Message::Close(motivo))) => Err(format!("O servidor recusou a entrada: {motivo:?}")),
            _ => Err("O servidor não confirmou a entrada.".to_owned()),
        }
    };
    let limite = limite.max(Duration::from_secs(20));
    let canal = match tokio::time::timeout(limite, abrir).await {
        Ok(Ok(canal)) => canal,
        falhou => {
            let estado = if let Ok(Err(e)) = falhou {
                tracing::error!("Túnel da porta {porta}: {e}");
                ConnectionState::Failed
            } else {
                ConnectionState::TimedOut
            };
            let _ = para_o_jogo.send(SocketAction::Connect(handle, estado)).await;
            conexao.fechou(handle, 0);
            return;
        }
    };
    conexao.abriu(handle);
    let _ = para_o_jogo.send(SocketAction::Connect(handle, ConnectionState::Connected)).await;
    let (mut saida, mut entrada) = canal.split();
    let mut codigo = 0;
    loop {
        tokio::select! {
            dados = do_jogo.recv() => match dados {
                Ok(dados) => if saida.send(Message::binary(dados)).await.is_err() { break },
                // O próprio jogo fechou a conexão.
                Err(_) => { let _ = saida.close().await; break }
            },
            mensagem = entrada.next() => match mensagem {
                Some(Ok(Message::Binary(dados))) => {
                    if para_o_jogo.send(SocketAction::Data(handle, dados.to_vec())).await.is_err() { break }
                }
                Some(Ok(Message::Close(motivo))) => {
                    codigo = motivo.map_or(0, |m| m.code.into());
                    break;
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => break,
            },
        }
    }
    let _ = para_o_jogo.send(SocketAction::Close(handle)).await;
    conexao.fechou(handle, codigo);
}
