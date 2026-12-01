use std::future::Future;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Map, Value};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufStream,
};
use tokio::net::{TcpListener, TcpStream};

use crate::audio;
use crate::config::DEFAULT_SERVER_PORT;

const MAX_JSON_BYTES: usize = 1024 * 1024;
const MAX_UTTERANCE_SECONDS: usize = 30 * 60;
const BYTES_PER_SAMPLE: usize = 2;
const MAX_UTTERANCE_BYTES: usize =
    MAX_UTTERANCE_SECONDS * audio::TARGET_SAMPLE_RATE as usize * BYTES_PER_SAMPLE;
const CLIENT_CHUNK_BYTES: usize = 8192;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

const LANGUAGES: [&str; 25] = [
    "bg", "hr", "cs", "da", "nl", "en", "et", "fi", "fr", "de", "el", "hu", "it", "lv", "lt", "mt",
    "pl", "pt", "ro", "sk", "sl", "es", "sv", "ru", "uk",
];

pub type Transcribe = Arc<
    dyn Fn(String) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send>> + Send + Sync,
>;

struct Event {
    kind: String,
    data: Map<String, Value>,
    payload: Vec<u8>,
}

impl Event {
    fn new(kind: &str, data: Value) -> Self {
        let data = match data {
            Value::Object(data) => data,
            _ => Map::new(),
        };
        Self {
            kind: kind.to_string(),
            data,
            payload: Vec::new(),
        }
    }

    fn text(&self) -> String {
        self.data
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    }
}

#[derive(Deserialize)]
struct Header {
    #[serde(rename = "type")]
    kind: String,
    data: Option<Map<String, Value>>,
    data_length: Option<usize>,
    payload_length: Option<usize>,
}

#[derive(Debug)]
enum ReadError {
    Io(std::io::Error),
    Malformed(String),
}

async fn read_event<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<Option<Event>, ReadError> {
    let mut line = Vec::new();
    (&mut *reader)
        .take(MAX_JSON_BYTES as u64 + 1)
        .read_until(b'\n', &mut line)
        .await
        .map_err(ReadError::Io)?;
    if line.is_empty() {
        return Ok(None);
    }
    if line.len() > MAX_JSON_BYTES {
        return Err(ReadError::Malformed("Event header is too long".to_string()));
    }
    if line.last() != Some(&b'\n') {
        return Err(ReadError::Io(std::io::ErrorKind::UnexpectedEof.into()));
    }
    let header: Header = serde_json::from_slice(&line)
        .map_err(|e| ReadError::Malformed(format!("Event header is not valid: {e}")))?;
    let data_length = header.data_length.unwrap_or(0);
    let payload_length = header.payload_length.unwrap_or(0);
    if data_length > MAX_JSON_BYTES || payload_length > MAX_UTTERANCE_BYTES {
        return Err(ReadError::Malformed("Event is too large".to_string()));
    }

    let mut data = header.data.unwrap_or_default();
    if data_length > 0 {
        let mut bytes = vec![0; data_length];
        reader.read_exact(&mut bytes).await.map_err(ReadError::Io)?;
        let sent_after_header: Map<String, Value> = serde_json::from_slice(&bytes)
            .map_err(|e| ReadError::Malformed(format!("Event data is not valid: {e}")))?;
        data.extend(sent_after_header);
    }

    let mut payload = Vec::new();
    (&mut *reader)
        .take(payload_length as u64)
        .read_to_end(&mut payload)
        .await
        .map_err(ReadError::Io)?;
    if payload.len() != payload_length {
        return Err(ReadError::Io(std::io::ErrorKind::UnexpectedEof.into()));
    }

    Ok(Some(Event {
        kind: header.kind,
        data,
        payload,
    }))
}

async fn write_event<W: AsyncWrite + Unpin>(writer: &mut W, event: &Event) -> std::io::Result<()> {
    let data = if event.data.is_empty() {
        Vec::new()
    } else {
        serde_json::to_vec(&event.data)?
    };
    let mut header = json!({ "type": event.kind });
    if !data.is_empty() {
        header["data_length"] = data.len().into();
    }
    if !event.payload.is_empty() {
        header["payload_length"] = event.payload.len().into();
    }
    let mut bytes = serde_json::to_vec(&header)?;
    bytes.push(b'\n');
    bytes.extend(data);
    writer.write_all(&bytes).await?;
    writer.write_all(&event.payload).await?;
    writer.flush().await
}

fn audio_format() -> Value {
    json!({ "rate": audio::TARGET_SAMPLE_RATE, "width": BYTES_PER_SAMPLE, "channels": 1 })
}

fn require_supported_audio(data: &Map<String, Value>) -> Result<(), String> {
    let field = |name| data.get(name).and_then(Value::as_u64);
    let supported = field("rate") == Some(audio::TARGET_SAMPLE_RATE.into())
        && field("width") == Some(BYTES_PER_SAMPLE as u64)
        && field("channels") == Some(1);
    if supported {
        Ok(())
    } else {
        Err("Saytype only accepts 16 kHz, 16-bit, mono audio".to_string())
    }
}

fn info() -> Event {
    Event::new(
        "info",
        json!({
            "asr": [{
                "name": "saytype",
                "description": "Parakeet, retrained on the words added in Saytype",
                "attribution": {
                    "name": "Saytype",
                    "url": "https://github.com/RaphaelMitas/saytype",
                },
                "installed": true,
                "version": env!("CARGO_PKG_VERSION"),
                "models": [{
                    "name": "parakeet-tdt-0.6b-v3",
                    "description": "Detects the spoken language by itself",
                    "attribution": {
                        "name": "NVIDIA",
                        "url": "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3",
                    },
                    "installed": true,
                    "version": null,
                    "languages": LANGUAGES,
                }],
            }],
        }),
    )
}

async fn transcribe_pcm(pcm: &[u8], transcribe: &Transcribe) -> Result<String, String> {
    let samples = pcm
        .chunks_exact(BYTES_PER_SAMPLE)
        .map(|sample| i16::from_le_bytes([sample[0], sample[1]]));
    let wav = audio::TempWav::create(samples)?;
    transcribe(wav.path()).await
}

async fn respond(
    event: Event,
    pcm: &mut Vec<u8>,
    transcribe: &Transcribe,
) -> Result<Option<Event>, String> {
    match event.kind.as_str() {
        "describe" => Ok(Some(info())),
        "audio-start" => {
            require_supported_audio(&event.data)?;
            pcm.clear();
            Ok(None)
        }
        "audio-chunk" => {
            require_supported_audio(&event.data)?;
            if pcm.len() + event.payload.len() > MAX_UTTERANCE_BYTES {
                return Err(format!(
                    "Audio is longer than {} minutes",
                    MAX_UTTERANCE_SECONDS / 60
                ));
            }
            pcm.extend(event.payload);
            Ok(None)
        }
        "audio-stop" => {
            let utterance = std::mem::take(pcm);
            Ok(Some(match transcribe_pcm(&utterance, transcribe).await {
                Ok(text) => Event::new("transcript", json!({ "text": text })),
                Err(error) => Event::new("error", json!({ "text": error })),
            }))
        }
        _ => Ok(None),
    }
}

async fn serve_connection(stream: TcpStream, transcribe: Transcribe) {
    let mut stream = BufStream::new(stream);
    let mut pcm = Vec::new();
    loop {
        let reply = match read_event(&mut stream).await {
            Ok(Some(event)) => respond(event, &mut pcm, &transcribe).await,
            Ok(None) | Err(ReadError::Io(_)) => return,
            Err(ReadError::Malformed(reason)) => Err(reason),
        };
        match reply {
            Ok(Some(reply)) => {
                if write_event(&mut stream, &reply).await.is_err() {
                    return;
                }
            }
            Ok(None) => {}
            Err(reason) => {
                let _ =
                    write_event(&mut stream, &Event::new("error", json!({ "text": reason }))).await;
                return;
            }
        }
    }
}

fn bind(address: SocketAddr) -> std::io::Result<TcpListener> {
    let socket = socket2::Socket::new(
        socket2::Domain::for_address(address),
        socket2::Type::STREAM,
        Some(socket2::Protocol::TCP),
    )?;
    if address.is_ipv6() {
        socket.set_only_v6(true)?;
    }
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&address.into())?;
    socket.listen(128)?;
    TcpListener::from_std(socket.into())
}

pub fn listen(port: u16) -> Result<[TcpListener; 2], String> {
    let both = || {
        let ipv4 = bind((Ipv4Addr::UNSPECIFIED, port).into())?;
        let ipv6 = bind((Ipv6Addr::UNSPECIFIED, ipv4.local_addr()?.port()).into())?;
        Ok([ipv4, ipv6])
    };
    both().map_err(|e: std::io::Error| format!("Can't serve on port {port}: {e}"))
}

async fn accept(listener: TcpListener, transcribe: Transcribe) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                tokio::spawn(serve_connection(stream, Arc::clone(&transcribe)));
            }
            Err(e) => {
                eprintln!("[WYOMING] Failed to accept a connection: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

pub fn serve(listeners: [TcpListener; 2], transcribe: Transcribe) {
    for listener in listeners {
        tokio::spawn(accept(listener, Arc::clone(&transcribe)));
    }
}

#[derive(Debug)]
pub enum ClientError {
    Unreachable(String),
    NotSaytype2,
    Refused(String),
    Lost(String),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(reason) => {
                write!(
                    f,
                    "Not reachable, the server is down or still loading ({reason})"
                )
            }
            Self::NotSaytype2 => write!(f, "Not a Saytype 2 server. Update Saytype on the Mac."),
            Self::Refused(reason) => write!(f, "{reason}"),
            Self::Lost(reason) => write!(f, "Lost the connection to the server ({reason})"),
        }
    }
}

fn host_and_port(address: &str) -> (String, u16) {
    let without_scheme = address.split_once("://").map_or(address, |(_, rest)| rest);
    let authority = without_scheme.split('/').next().unwrap_or_default();
    let (host, port) = match authority.strip_prefix('[') {
        Some(bracketed) => {
            let (host, after) = bracketed.split_once(']').unwrap_or((bracketed, ""));
            (host, after.strip_prefix(':'))
        }
        None => match authority.split_once(':') {
            Some((host, port)) if !port.contains(':') => (host, Some(port)),
            _ => (authority, None),
        },
    };
    let port = port
        .and_then(|port| port.parse().ok())
        .unwrap_or(DEFAULT_SERVER_PORT);
    (host.to_string(), port)
}

async fn connect(address: &str) -> Result<TcpStream, ClientError> {
    let (host, port) = host_and_port(address);
    let mut addresses: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|e| ClientError::Unreachable(e.to_string()))?
        .collect();
    addresses.sort_by_key(SocketAddr::is_ipv6);

    let mut last_failure = format!("{host} has no address");
    for address in addresses {
        match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(address)).await {
            Ok(Ok(stream)) => return Ok(stream),
            Ok(Err(e)) => last_failure = e.to_string(),
            Err(_) => last_failure = format!("{address} did not answer"),
        }
    }
    Err(ClientError::Unreachable(last_failure))
}

struct Connection(BufStream<TcpStream>);

impl Connection {
    async fn open(address: &str) -> Result<(Self, Event), ClientError> {
        let mut connection = Self(BufStream::new(connect(address).await?));
        connection
            .send(&Event::new("describe", Value::Null))
            .await?;
        let info = connection.reply("info").await?;
        Ok((connection, info))
    }

    async fn send(&mut self, event: &Event) -> Result<(), ClientError> {
        write_event(&mut self.0, event)
            .await
            .map_err(|e| ClientError::Lost(e.to_string()))
    }

    async fn reply(&mut self, wanted: &str) -> Result<Event, ClientError> {
        loop {
            match read_event(&mut self.0).await {
                Ok(Some(event)) if event.kind == wanted => return Ok(event),
                Ok(Some(event)) if event.kind == "error" => {
                    return Err(ClientError::Refused(event.text()))
                }
                Ok(Some(_)) => {}
                Ok(None) => return Err(ClientError::Lost("it closed the connection".to_string())),
                Err(ReadError::Malformed(_)) => return Err(ClientError::NotSaytype2),
                Err(ReadError::Io(e)) => return Err(ClientError::Lost(e.to_string())),
            }
        }
    }

    async fn upload(&mut self, pcm: &[u8]) -> Result<(), ClientError> {
        self.send(&Event::new("transcribe", Value::Null)).await?;
        self.send(&Event::new("audio-start", audio_format()))
            .await?;
        for chunk in pcm.chunks(CLIENT_CHUNK_BYTES) {
            let mut event = Event::new("audio-chunk", audio_format());
            event.payload = chunk.to_vec();
            self.send(&event).await?;
        }
        self.send(&Event::new("audio-stop", Value::Null)).await
    }
}

pub async fn describe(address: &str) -> Result<String, ClientError> {
    let (_, info) = Connection::open(address).await?;
    let program = info.data.get("asr").and_then(|programs| programs.get(0));
    let field = |name| {
        program
            .and_then(|program| program.get(name))
            .and_then(Value::as_str)
    };
    let server = format!(
        "{} {}",
        field("name").unwrap_or("a Wyoming server"),
        field("version").unwrap_or_default()
    );
    Ok(server.trim().to_string())
}

pub async fn transcribe(address: &str, audio_path: &str) -> Result<String, ClientError> {
    let pcm: Vec<u8> = audio::read_wav(audio_path)
        .map_err(ClientError::Refused)?
        .into_iter()
        .flat_map(i16::to_le_bytes)
        .collect();
    let (mut connection, _) = Connection::open(address).await?;
    let uploaded = connection.upload(&pcm).await;
    let transcript = connection.reply("transcript").await?;
    uploaded?;
    Ok(transcript.text())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn read(bytes: &[u8]) -> Result<Option<Event>, ReadError> {
        read_event(&mut tokio::io::BufReader::new(bytes)).await
    }

    #[tokio::test]
    async fn reads_data_sent_inline_in_the_header() {
        let event = read(b"{\"type\": \"transcript\", \"data\": {\"text\": \"hello\"}}\n")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(event.kind, "transcript");
        assert_eq!(event.text(), "hello");
    }

    #[tokio::test]
    async fn rejects_a_header_longer_than_the_cap() {
        let mut header = vec![b' '; MAX_JSON_BYTES + 1];
        header.push(b'\n');
        assert!(matches!(read(&header).await, Err(ReadError::Malformed(_))));
    }

    #[test]
    fn reads_the_address_forms_a_client_may_have_stored() {
        let cases = [
            ("http://192.168.1.100:8765", ("192.168.1.100", 8765)),
            ("http://mac.local:9000/", ("mac.local", 9000)),
            ("mac.local:9000", ("mac.local", 9000)),
            ("mac.local", ("mac.local", DEFAULT_SERVER_PORT)),
            ("http://mac.local", ("mac.local", DEFAULT_SERVER_PORT)),
            ("[::1]:9000", ("::1", 9000)),
            ("::1", ("::1", DEFAULT_SERVER_PORT)),
        ];
        for (address, (host, port)) in cases {
            assert_eq!(
                host_and_port(address),
                (host.to_string(), port),
                "{address}"
            );
        }
    }

    #[tokio::test]
    async fn client_gets_the_transcript_of_the_audio_it_sent() {
        let recording = audio::TempWav::create(vec![0; 20_000]).unwrap();

        let listeners = listen(0).unwrap();
        let port = listeners[0].local_addr().unwrap().port();
        let count_samples: Transcribe = Arc::new(|wav| {
            Box::pin(async move { Ok(format!("{} samples", audio::read_wav(&wav)?.len())) })
        });
        serve(listeners, count_samples);

        for host in ["127.0.0.1", "[::1]"] {
            let address = format!("{host}:{port}");
            assert_eq!(
                describe(&address).await.unwrap(),
                format!("saytype {}", env!("CARGO_PKG_VERSION"))
            );
            let transcript = transcribe(&address, &recording.path()).await.unwrap();
            assert_eq!(transcript, "20000 samples");
        }
    }
}
