//! 端到端加密底座：`SPAKE2` 房号口令绑定 + `Noise_XX` 握手 / 传输 + WebSocket 帧收发。
//!
//! 所有业务 JSON 都作为 Noise 传输消息的 AEAD 载荷，链路上只能看到握手公钥、密文、包长与时间。

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use rand::RngCore;
use snow::{Builder, HandshakeState, TransportState};
use spake2::{Ed25519Group, Identity as SpakeIdentity, Password, Spake2};
use tungstenite::{Message, WebSocket};

use crate::id::{sha256, to_hex};

/// 单条业务明文（JSON）上限：64 KiB。
pub const MAX_FRAME: usize = 64 * 1024;
pub const LOBBY_PROLOGUE: &[u8] = b"gws-lobby-v1";
const NOISE: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

pub fn random32() -> [u8; 32] {
    let mut b = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    b
}

pub fn random_hex(n_bytes: usize) -> String {
    let mut b = vec![0u8; n_bytes];
    rand::rngs::OsRng.fill_bytes(&mut b);
    to_hex(&b)
}

// ---------------------------------------------------------------- SPAKE2

/// SPAKE2 半程状态：`finish` 消费它并得到 32 字节口令共享密钥。
pub struct SpakeHalf(Option<Spake2<Ed25519Group>>);

/// `client = true` 为 A 方（加入者），`false` 为 B 方（房主）。返回 `(半程, 发给对方的消息)`。
pub fn spake_begin(client: bool, code: &str) -> (SpakeHalf, Vec<u8>) {
    let pw = Password::new(code.as_bytes());
    let id_a = SpakeIdentity::new(b"gws-client");
    let id_b = SpakeIdentity::new(b"gws-host");
    let (s, msg) = if client {
        Spake2::<Ed25519Group>::start_a(&pw, &id_a, &id_b)
    } else {
        Spake2::<Ed25519Group>::start_b(&pw, &id_a, &id_b)
    };
    (SpakeHalf(Some(s)), msg)
}

impl SpakeHalf {
    pub fn finish(mut self, peer_msg: &[u8]) -> Result<[u8; 32], String> {
        let s = self.0.take().ok_or_else(|| "spake 状态已使用".to_string())?;
        let key = s.finish(peer_msg).map_err(|_| "房号口令协商失败".to_string())?;
        Ok(sha256(&[b"gws-spake-v1|", &key]))
    }
}

/// 把 6 位房号与 SPAKE2 共享密钥绑进 Noise prologue：房号错 → 密钥不同 → 握手必败。
pub fn room_prologue(code: &str, spake_key: &[u8; 32]) -> [u8; 32] {
    sha256(&[b"gws-room-v1|", code.as_bytes(), b"|", spake_key])
}

// ---------------------------------------------------------------- Noise

pub struct NoiseHs {
    hs: HandshakeState,
    initiator: bool,
}

impl NoiseHs {
    pub fn new(initiator: bool, local_static: &[u8; 32], prologue: &[u8]) -> Result<Self, String> {
        let params = NOISE.parse().map_err(|_| "noise 参数无效".to_string())?;
        let builder = Builder::new(params)
            .local_private_key(local_static)
            .prologue(prologue);
        let hs = if initiator {
            builder.build_initiator()
        } else {
            builder.build_responder()
        }
        .map_err(|e| format!("noise 初始化失败: {e}"))?;
        Ok(Self { hs, initiator })
    }

    pub fn is_initiator(&self) -> bool {
        self.initiator
    }

    pub fn is_finished(&self) -> bool {
        self.hs.is_handshake_finished()
    }

    /// 写出一条握手消息（XX 的三条消息都为空载荷）。
    pub fn write(&mut self) -> Result<Vec<u8>, String> {
        let mut buf = vec![0u8; 256];
        let n = self
            .hs
            .write_message(&[], &mut buf)
            .map_err(|e| format!("noise 握手写失败: {e}"))?;
        buf.truncate(n);
        Ok(buf)
    }

    pub fn read(&mut self, msg: &[u8]) -> Result<(), String> {
        if msg.len() > 1024 {
            return Err("noise 握手消息过长".into());
        }
        let mut buf = vec![0u8; 1024];
        self.hs
            .read_message(msg, &mut buf)
            .map_err(|e| format!("noise 握手校验失败: {e}"))?;
        Ok(())
    }

    pub fn into_conn(self) -> Result<SecureConn, String> {
        let ts = self
            .hs
            .into_transport_mode()
            .map_err(|e| format!("noise 握手未完成: {e}"))?;
        Ok(SecureConn { ts })
    }
}

/// 握手完成后的加密通道：`seal` / `open` 各推进一次 nonce，天然防重放。
pub struct SecureConn {
    ts: TransportState,
}

impl SecureConn {
    pub fn seal(&mut self, plain: &[u8]) -> Result<Vec<u8>, String> {
        if plain.len() > MAX_FRAME {
            return Err("消息超过 64 KiB 上限".into());
        }
        let mut buf = vec![0u8; plain.len() + 64];
        let n = self
            .ts
            .write_message(plain, &mut buf)
            .map_err(|e| format!("加密失败: {e}"))?;
        buf.truncate(n);
        Ok(buf)
    }

    pub fn open(&mut self, frame: &[u8]) -> Result<Vec<u8>, String> {
        if frame.len() > MAX_FRAME + 64 {
            return Err("密文帧过长".into());
        }
        let mut buf = vec![0u8; frame.len() + 64];
        let n = self
            .ts
            .read_message(frame, &mut buf)
            .map_err(|_| "解密失败：密文被篡改或密钥不匹配".to_string())?;
        buf.truncate(n);
        Ok(buf)
    }
}

// ---------------------------------------------------------------- WebSocket

pub type Ws = WebSocket<TcpStream>;

pub fn tcp_connect(addr: SocketAddr, timeout: Duration) -> Result<TcpStream, String> {
    let stream = TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("连接 {addr} 失败: {e}"))?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

/// 设置底层 TCP 读超时（对局/大厅循环用短超时轮询；握手期用较长超时）。
pub fn set_read_timeout(ws: &Ws, ms: u64) {
    let _ = ws.get_ref().set_read_timeout(Some(Duration::from_millis(ms)));
}

pub fn ws_server(stream: TcpStream) -> Result<Ws, String> {
    tungstenite::accept(stream).map_err(|e| format!("ws 握手失败: {e}"))
}

pub fn ws_client(stream: TcpStream, addr: SocketAddr) -> Result<Ws, String> {
    let url = format!("ws://{addr}/");
    let (ws, _resp) = tungstenite::client::client(url, stream).map_err(|e| format!("ws 握手失败: {e}"))?;
    Ok(ws)
}

pub fn ws_send(ws: &mut Ws, data: &[u8]) -> Result<(), String> {
    ws.send(Message::Binary(data.to_vec().into()))
        .map_err(|e| format!("发送失败: {e}"))?;
    ws.flush().map_err(|e| format!("发送失败: {e}"))
}

#[derive(Debug)]
pub enum Recv {
    Data(Vec<u8>),
    Timeout,
    Closed,
}

pub fn ws_recv(ws: &mut Ws) -> Recv {
    match ws.read() {
        Ok(Message::Binary(b)) => Recv::Data(b.to_vec()),
        Ok(Message::Text(t)) => Recv::Data(t.as_bytes().to_vec()),
        Ok(Message::Close(_)) => Recv::Closed,
        Ok(_) => Recv::Timeout,
        Err(tungstenite::Error::Io(e))
            if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut =>
        {
            Recv::Timeout
        }
        Err(_) => Recv::Closed,
    }
}

fn hs_read(ws: &mut Ws) -> Result<Vec<u8>, String> {
    match ws_recv(ws) {
        Recv::Data(d) => Ok(d),
        _ => Err("握手超时或连接已断开".into()),
    }
}

/// 发起方（XX initiator）在已升级的 WS 上完成 Noise 握手。
pub fn noise_initiator(ws: &mut Ws, local_static: &[u8; 32], prologue: &[u8]) -> Result<SecureConn, String> {
    let mut hs = NoiseHs::new(true, local_static, prologue)?;
    let m1 = hs.write()?;
    ws_send(ws, &m1)?;
    let m2 = hs_read(ws)?;
    hs.read(&m2)?;
    let m3 = hs.write()?;
    ws_send(ws, &m3)?;
    hs.into_conn()
}

/// 应答方（XX responder）在已升级的 WS 上完成 Noise 握手。
pub fn noise_responder(ws: &mut Ws, local_static: &[u8; 32], prologue: &[u8]) -> Result<SecureConn, String> {
    let mut hs = NoiseHs::new(false, local_static, prologue)?;
    let m1 = hs_read(ws)?;
    hs.read(&m1)?;
    let m2 = hs.write()?;
    ws_send(ws, &m2)?;
    let m3 = hs_read(ws)?;
    hs.read(&m3)?;
    hs.into_conn()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(prologue_a: &[u8], prologue_b: &[u8]) -> Result<(SecureConn, SecureConn), String> {
        let sa = random32();
        let sb = random32();
        let mut a = NoiseHs::new(true, &sa, prologue_a)?;
        let mut b = NoiseHs::new(false, &sb, prologue_b)?;
        let m1 = a.write()?;
        b.read(&m1)?;
        let m2 = b.write()?;
        a.read(&m2)?;
        let m3 = a.write()?;
        b.read(&m3)?;
        assert!(a.is_finished() && b.is_finished());
        Ok((a.into_conn()?, b.into_conn()?))
    }

    #[test]
    fn noise_xx_round_trip_and_bidirectional_sealing() {
        let (mut a, mut b) = pair(b"prologue", b"prologue").unwrap();
        let c1 = a.seal(b"hello from a").unwrap();
        assert_ne!(c1, b"hello from a");
        assert!(std::str::from_utf8(&c1).map(|s| !s.contains("hello")).unwrap_or(true));
        assert_eq!(b.open(&c1).unwrap(), b"hello from a");
        let c2 = b.seal(b"reply from b").unwrap();
        assert_eq!(a.open(&c2).unwrap(), b"reply from b");
        // 同一明文两次加密得到不同密文（nonce 递增）
        let c3 = a.seal(b"hello from a").unwrap();
        assert_ne!(c1, c3);
    }

    #[test]
    fn noise_tampered_ciphertext_and_replay_are_rejected() {
        // 篡改密文：解密必失败（失败后该通道即视为失效）
        let (mut a, mut b) = pair(b"p", b"p").unwrap();
        let mut c = a.seal(b"secret").unwrap();
        let last = c.len() - 1;
        c[last] ^= 0x01;
        assert!(b.open(&c).is_err());

        // 重放已解开过的旧帧（nonce 已推进）必失败
        let (mut a2, mut b2) = pair(b"p", b"p").unwrap();
        let good = a2.seal(b"one").unwrap();
        assert_eq!(b2.open(&good).unwrap(), b"one");
        assert!(b2.open(&good).is_err());
        // 下一帧仍可正常解开（单向失败不影响后续帧的测试仅用于确认 nonce 不倒退）
        let next = a2.seal(b"two").unwrap();
        assert_eq!(b2.open(&next).unwrap(), b"two");
    }

    #[test]
    fn noise_handshake_fails_with_mismatched_prologue() {
        assert!(pair(b"prologue-a", b"prologue-b").is_err());
    }

    #[test]
    fn spake2_same_code_agrees_and_wrong_code_differs() {
        let (a, ma) = spake_begin(true, "482917");
        let (b, mb) = spake_begin(false, "482917");
        let ka = a.finish(&mb).unwrap();
        let kb = b.finish(&ma).unwrap();
        assert_eq!(ka, kb);

        let (a, ma) = spake_begin(true, "482917");
        let (b, mb) = spake_begin(false, "482918");
        let ka = a.finish(&mb).unwrap();
        let kb = b.finish(&ma).unwrap();
        assert_ne!(ka, kb);
    }

    #[test]
    fn room_prologue_binds_code_and_spake_key() {
        let k = [7u8; 32];
        let p1 = room_prologue("482917", &k);
        let p2 = room_prologue("482918", &k);
        let p3 = room_prologue("482917", &[8u8; 32]);
        assert_ne!(p1, p2);
        assert_ne!(p1, p3);
        // 房号错 → prologue 不同 → Noise 握手失败
        let (a, ma) = spake_begin(true, "111111");
        let (b, mb) = spake_begin(false, "222222");
        let pa = room_prologue("111111", &a.finish(&mb).unwrap());
        let pb = room_prologue("222222", &b.finish(&ma).unwrap());
        assert!(pair(&pa, &pb).is_err());
    }

    #[test]
    fn oversized_plaintext_is_rejected() {
        let (mut a, _b) = pair(b"p", b"p").unwrap();
        assert!(a.seal(&vec![0u8; MAX_FRAME + 1]).is_err());
    }
}
