use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcMessage {
    pub paths: Vec<PathBuf>,
    pub open_about: bool,
}

/// Resolves relative CLI paths against `cwd` so a running instance opens the exact files.
pub fn resolve_cli_paths(paths: &[PathBuf], cwd: Option<&Path>) -> Vec<PathBuf> {
    paths
        .iter()
        .map(|p| {
            if p.is_absolute() {
                p.clone()
            } else if let Some(base) = cwd {
                base.join(p)
            } else {
                p.clone()
            }
        })
        .collect()
}

pub fn default_socket_path() -> PathBuf {
    let file_name = if cfg!(unix) { "ipc.sock" } else { "ipc.port" };
    let dir = ProjectDirs::from(
        crate::brand::XDG_QUALIFIER,
        crate::brand::XDG_ORG,
        crate::brand::XDG_APP,
    )
    .and_then(|proj| {
        if cfg!(unix) {
            proj.runtime_dir().map(Path::to_path_buf)
        } else {
            Some(proj.data_local_dir().to_path_buf())
        }
    })
    .unwrap_or_else(|| std::env::temp_dir().join(crate::brand::APP_SLUG));
    dir.join(file_name)
}

#[cfg(unix)]
mod platform {
    use super::IpcMessage;
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::Duration;

    pub fn try_send(socket_path: &Path, msg: &IpcMessage) -> bool {
        let Ok(mut stream) = UnixStream::connect(socket_path) else {
            return false;
        };
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
        let Ok(mut payload) = serde_json::to_vec(msg) else {
            return false;
        };
        payload.push(b'\n');
        stream.write_all(&payload).is_ok() && stream.flush().is_ok()
    }

    pub struct IpcServer {
        socket_path: PathBuf,
    }

    impl IpcServer {
        pub fn bind(
            socket_path: PathBuf,
            tx: async_channel::Sender<IpcMessage>,
        ) -> std::io::Result<Self> {
            if let Some(parent) = socket_path.parent() {
                fs::create_dir_all(parent)?;
            }
            if socket_path.exists() {
                let _ = fs::remove_file(&socket_path);
            }
            let listener = UnixListener::bind(&socket_path)?;
            thread::Builder::new()
                .name("aksharam-ipc".into())
                .spawn(move || {
                    for stream in listener.incoming().flatten() {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut line = String::new();
                        let mut reader = BufReader::new(stream);
                        if reader.read_line(&mut line).is_ok()
                            && let Ok(msg) = serde_json::from_str::<IpcMessage>(&line)
                            && tx.send_blocking(msg).is_err()
                        {
                            break;
                        }
                    }
                })?;
            Ok(Self { socket_path })
        }
    }

    impl Drop for IpcServer {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.socket_path);
        }
    }
}

/// Loopback TCP IPC backend used on Windows (compiled and unit-tested on all platforms).
#[cfg(any(not(unix), test))]
mod loopback {
    use super::IpcMessage;
    use serde::{Deserialize, Serialize};
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[derive(Serialize, Deserialize)]
    struct WireEnvelope {
        nonce: u64,
        msg: IpcMessage,
    }

    fn make_nonce() -> u64 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let pid = std::process::id() as u64;
        // Mix timestamp and PID via splitmix64 finalizer.
        let mut z = nanos ^ pid.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn parse_endpoint(path: &Path) -> Option<(u16, u64)> {
        let raw = fs::read_to_string(path).ok()?;
        let mut lines = raw.lines();
        let port = lines.next()?.trim().parse::<u16>().ok()?;
        let nonce = lines.next()?.trim().parse::<u64>().ok()?;
        Some((port, nonce))
    }

    pub fn try_send(endpoint_path: &Path, msg: &IpcMessage) -> bool {
        let Some((port, nonce)) = parse_endpoint(endpoint_path) else {
            return false;
        };
        let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        let Ok(mut stream) = TcpStream::connect_timeout(&addr.into(), Duration::from_millis(250))
        else {
            return false;
        };
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
        let envelope = WireEnvelope {
            nonce,
            msg: msg.clone(),
        };
        let Ok(mut payload) = serde_json::to_vec(&envelope) else {
            return false;
        };
        payload.push(b'\n');
        stream.write_all(&payload).is_ok() && stream.flush().is_ok()
    }

    pub struct IpcServer {
        endpoint_path: PathBuf,
        port: u16,
        stopping: Arc<AtomicBool>,
    }

    impl IpcServer {
        pub fn bind(
            endpoint_path: PathBuf,
            tx: async_channel::Sender<IpcMessage>,
        ) -> std::io::Result<Self> {
            if let Some(parent) = endpoint_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            let port = listener.local_addr()?.port();
            let nonce = make_nonce();
            let stopping = Arc::new(AtomicBool::new(false));
            let stop_flag = Arc::clone(&stopping);

            fs::write(&endpoint_path, format!("{port}\n{nonce}\n"))?;

            thread::Builder::new()
                .name("aksharam-ipc".into())
                .spawn(move || {
                    for stream in listener.incoming().flatten() {
                        if stop_flag.load(Ordering::Acquire) {
                            break;
                        }
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut line = String::new();
                        let mut reader = BufReader::new(stream);
                        if reader.read_line(&mut line).is_ok()
                            && let Ok(env) = serde_json::from_str::<WireEnvelope>(&line)
                            && env.nonce == nonce
                            && tx.send_blocking(env.msg).is_err()
                        {
                            break;
                        }
                    }
                })?;

            Ok(Self {
                endpoint_path,
                port,
                stopping,
            })
        }
    }

    impl Drop for IpcServer {
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::Release);
            let _ = fs::remove_file(&self.endpoint_path);
            let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port);
            let _ = TcpStream::connect_timeout(&addr.into(), Duration::from_millis(100));
        }
    }
}

#[cfg(not(unix))]
use loopback as platform;

pub use platform::{IpcServer, try_send};

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn resolve_cli_paths_makes_relative_paths_absolute() {
        let cwd = Path::new("/home/user/docs");
        let resolved = resolve_cli_paths(
            &[PathBuf::from("note.md"), PathBuf::from("/abs/file.txt")],
            Some(cwd),
        );
        assert_eq!(
            resolved,
            vec![
                PathBuf::from("/home/user/docs/note.md"),
                PathBuf::from("/abs/file.txt"),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn ipc_server_receives_forwarded_message_and_cleans_up_socket() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("aksharam_ipc_test_{nanos}"));
        let sock = dir.join("ipc.sock");
        let (tx, rx) = async_channel::unbounded();

        let server = IpcServer::bind(sock.clone(), tx).unwrap();
        assert!(sock.exists());

        let msg = IpcMessage {
            paths: vec![PathBuf::from("/tmp/hello.txt")],
            open_about: false,
        };
        assert!(try_send(&sock, &msg));
        assert_eq!(rx.recv_blocking().unwrap(), msg);

        drop(server);
        assert!(!sock.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loopback_ipc_forwards_message_rejects_bad_nonce_and_cleans_up() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("aksharam_loopback_ipc_{nanos}"));
        let endpoint = dir.join("ipc.port");
        let (tx, rx) = async_channel::unbounded();

        let server = loopback::IpcServer::bind(endpoint.clone(), tx).unwrap();
        assert!(endpoint.exists());

        // Bad nonce file is ignored cleanly.
        let bad_endpoint = dir.join("bad.port");
        let endpoint_text = std::fs::read_to_string(&endpoint).unwrap();
        let mut lines = endpoint_text.lines();
        let port = lines.next().unwrap();
        let real_nonce = lines.next().unwrap().parse::<u64>().unwrap();
        let bad_nonce = real_nonce.wrapping_add(1);
        std::fs::write(&bad_endpoint, format!("{port}\n{bad_nonce}\n")).unwrap();
        let ignored = IpcMessage {
            paths: vec![PathBuf::from("ignored.txt")],
            open_about: true,
        };
        assert!(loopback::try_send(&bad_endpoint, &ignored));
        assert!(rx.is_empty());

        // Matching nonce delivers the message intact.
        let msg = IpcMessage {
            paths: vec![PathBuf::from("C:/Users/demo/note.md")],
            open_about: false,
        };
        assert!(loopback::try_send(&endpoint, &msg));
        assert_eq!(rx.recv_blocking().unwrap(), msg);

        drop(server);
        assert!(!endpoint.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
