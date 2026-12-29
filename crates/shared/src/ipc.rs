use crate::models::{IpcRequest, IpcResponse};
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Length-prefix frame size (4 bytes, big-endian u32).
const FRAME_HEADER_SIZE: usize = 4;
const MAX_MESSAGE_SIZE: usize = 64 * 1024 * 1024; // 64MB max message

/// How long a client waits for the daemon to answer before giving up. Without
/// it a wedged daemon would hang the UI forever.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Send an IPC message over a stream with length-prefix framing.
pub async fn send_message<S, T>(stream: &mut S, message: &T) -> std::io::Result<()>
where
    S: AsyncWrite + Unpin + ?Sized,
    T: serde::Serialize,
{
    let data = serde_json::to_vec(message)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    if data.len() > MAX_MESSAGE_SIZE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Message too large: {} bytes", data.len()),
        ));
    }

    // One buffer, one write: on a Windows message-less byte pipe two small
    // writes are fine, but a single write also halves the syscalls.
    let mut frame = Vec::with_capacity(FRAME_HEADER_SIZE + data.len());
    frame.extend_from_slice(&(data.len() as u32).to_be_bytes());
    frame.extend_from_slice(&data);
    stream.write_all(&frame).await?;
    stream.flush().await?;
    Ok(())
}

/// Receive an IPC message from a stream with length-prefix framing.
///
/// Uses `read_exact`: a single `read` returns whatever is currently buffered
/// (at most one pipe buffer on Windows), which truncated every response larger
/// than that and made the history list fail to load.
pub async fn recv_message<S, T>(stream: &mut S) -> std::io::Result<T>
where
    S: AsyncRead + Unpin + ?Sized,
    T: serde::de::DeserializeOwned,
{
    let mut len_buf = [0u8; FRAME_HEADER_SIZE];
    stream.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf) as usize;

    if len > MAX_MESSAGE_SIZE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Message too large: {} bytes", len),
        ));
    }

    let mut data = vec![0u8; len];
    stream.read_exact(&mut data).await?;

    serde_json::from_slice(&data)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// Server side: after the reply has been written, wait (briefly) for the
/// client to close its end before dropping ours.
///
/// The client closes as soon as it has read the whole reply, so this
/// guarantees delivery of large replies no matter how the transport treats
/// data that is still buffered when the writer closes first.
pub async fn linger<S>(stream: &mut S)
where
    S: AsyncRead + Unpin + ?Sized,
{
    let mut scratch = [0u8; 16];
    let _ = tokio::time::timeout(Duration::from_secs(2), async {
        while matches!(stream.read(&mut scratch).await, Ok(n) if n > 0) {}
    })
    .await;
}

/// Connect to the daemon and send a request, returning the response.
pub async fn send_request(
    socket_path: &Path,
    request: &IpcRequest,
) -> std::io::Result<IpcResponse> {
    send_request_to(socket_path, request).await
}

/// Connect to any LinVClipBoard endpoint (daemon or UI control socket), send
/// one message and read one reply.
pub async fn send_request_to<Req, Resp>(endpoint: &Path, request: &Req) -> std::io::Result<Resp>
where
    Req: serde::Serialize,
    Resp: serde::de::DeserializeOwned,
{
    let exchange = async {
        let mut stream = connect(endpoint).await?;
        send_message(&mut stream, request).await?;
        recv_message(&mut stream).await
    };
    match tokio::time::timeout(REQUEST_TIMEOUT, exchange).await {
        Ok(result) => result,
        Err(_) => Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "the daemon did not answer in time",
        )),
    }
}

#[cfg(unix)]
pub type ClientStream = tokio::net::UnixStream;

#[cfg(windows)]
pub type ClientStream = tokio::net::windows::named_pipe::NamedPipeClient;

/// Open a client connection to `endpoint`.
#[cfg(unix)]
pub async fn connect(endpoint: &Path) -> std::io::Result<ClientStream> {
    tokio::net::UnixStream::connect(endpoint).await
}

/// Open a client connection to the named pipe `endpoint`.
///
/// Every pipe instance serves one client; while the server is between
/// `accept`s all instances are busy and `open` fails with ERROR_PIPE_BUSY, so
/// that case is retried briefly. A missing pipe (daemon not running) fails
/// immediately.
#[cfg(windows)]
pub async fn connect(endpoint: &Path) -> std::io::Result<ClientStream> {
    use tokio::net::windows::named_pipe::ClientOptions;
    const ERROR_PIPE_BUSY: i32 = 231;
    let mut last = None;
    for attempt in 0..20u64 {
        match ClientOptions::new().open(endpoint) {
            Ok(client) => return Ok(client),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                last = Some(e);
                tokio::time::sleep(Duration::from_millis(20 + 10 * attempt)).await;
            }
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("pipe busy")))
}

/// A server endpoint: Unix domain socket on Unix, named pipe on Windows.
pub struct Listener {
    #[cfg(unix)]
    inner: tokio::net::UnixListener,
    #[cfg(unix)]
    path: std::path::PathBuf,
    #[cfg(windows)]
    next: tokio::net::windows::named_pipe::NamedPipeServer,
    #[cfg(windows)]
    name: std::ffi::OsString,
}

#[cfg(unix)]
pub type ServerStream = tokio::net::UnixStream;

#[cfg(windows)]
pub type ServerStream = tokio::net::windows::named_pipe::NamedPipeServer;

impl Listener {
    /// Bind `endpoint`. Fails with `AddrInUse` when another live process is
    /// already serving it, so two daemons (or two UIs) never fight over the
    /// same endpoint; a stale socket file left by a crash is replaced.
    #[cfg(unix)]
    pub async fn bind(endpoint: &Path) -> std::io::Result<Self> {
        use std::os::unix::fs::PermissionsExt;

        if endpoint.exists() {
            if tokio::net::UnixStream::connect(endpoint).await.is_ok() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AddrInUse,
                    format!("{} is already being served", endpoint.display()),
                ));
            }
            std::fs::remove_file(endpoint)?;
        }
        let inner = tokio::net::UnixListener::bind(endpoint)?;
        // Owner-only: the history may contain passwords.
        std::fs::set_permissions(endpoint, std::fs::Permissions::from_mode(0o600))?;
        Ok(Self {
            inner,
            path: endpoint.to_path_buf(),
        })
    }

    #[cfg(windows)]
    pub async fn bind(endpoint: &Path) -> std::io::Result<Self> {
        use tokio::net::windows::named_pipe::ServerOptions;
        let name = endpoint.as_os_str().to_os_string();
        // `first_pipe_instance` makes creation fail when the pipe already
        // exists, i.e. when another process is serving it.
        let next = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&name)
            .map_err(|e| {
                std::io::Error::new(
                    std::io::ErrorKind::AddrInUse,
                    format!("{} is already being served ({})", endpoint.display(), e),
                )
            })?;
        Ok(Self { next, name })
    }

    /// Wait for the next client.
    #[cfg(unix)]
    pub async fn accept(&mut self) -> std::io::Result<ServerStream> {
        let (stream, _) = self.inner.accept().await?;
        Ok(stream)
    }

    #[cfg(windows)]
    pub async fn accept(&mut self) -> std::io::Result<ServerStream> {
        use tokio::net::windows::named_pipe::ServerOptions;
        self.next.connect().await?;
        // Create the instance for the following client *before* handing this
        // one out, so the pipe name never disappears between clients.
        let upcoming = ServerOptions::new().create(&self.name)?;
        Ok(std::mem::replace(&mut self.next, upcoming))
    }
}

#[cfg(unix)]
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A response far larger than one pipe/socket buffer must survive framing
    /// even when the transport hands the bytes over in small pieces.
    #[tokio::test]
    async fn large_message_survives_chunked_transport() {
        let (mut a, mut b) = tokio::io::duplex(1024);
        let payload = IpcResponse::Ok {
            message: "x".repeat(300_000),
        };
        let expected = payload.clone();
        let writer = tokio::spawn(async move { send_message(&mut a, &payload).await });
        let got: IpcResponse = recv_message(&mut b).await.unwrap();
        writer.await.unwrap().unwrap();
        match (got, expected) {
            (IpcResponse::Ok { message: g }, IpcResponse::Ok { message: e }) => assert_eq!(g, e),
            _ => panic!("unexpected response"),
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn listener_serves_requests_and_refuses_a_second_bind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sock");
        let mut listener = Listener::bind(&path).await.unwrap();

        let second = Listener::bind(&path).await;
        assert_eq!(second.err().unwrap().kind(), std::io::ErrorKind::AddrInUse);

        let server = tokio::spawn(async move {
            // The probe connection from the failed second bind comes first.
            loop {
                let mut stream = listener.accept().await.unwrap();
                if let Ok(req) = recv_message::<_, IpcRequest>(&mut stream).await {
                    assert!(matches!(req, IpcRequest::Status));
                    let reply = IpcResponse::Ok {
                        message: "y".repeat(200_000),
                    };
                    send_message(&mut stream, &reply).await.unwrap();
                    break;
                }
            }
        });
        let reply = send_request(&path, &IpcRequest::Status).await.unwrap();
        assert!(matches!(reply, IpcResponse::Ok { message } if message.len() == 200_000));
        server.await.unwrap();

        // A stale socket file (no listener behind it) is replaced.
        assert!(
            !path.exists(),
            "socket file is removed when the listener drops"
        );
        std::os::unix::net::UnixListener::bind(&path).unwrap();
        assert!(path.exists());
        Listener::bind(&path).await.unwrap();
    }

    #[tokio::test]
    async fn truncated_message_is_an_error_not_garbage() {
        let (mut a, mut b) = tokio::io::duplex(64);
        tokio::spawn(async move {
            let _ = a.write_all(&100u32.to_be_bytes()).await;
            let _ = a.write_all(b"{\"type\":").await;
            // dropped here: peer closes mid-message
        });
        let got: std::io::Result<IpcResponse> = recv_message(&mut b).await;
        assert!(got.is_err());
    }
}
