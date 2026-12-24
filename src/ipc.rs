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
    let dir = ProjectDirs::from(
        crate::brand::XDG_QUALIFIER,
        crate::brand::XDG_ORG,
        crate::brand::XDG_APP,
    )
    .and_then(|proj| proj.runtime_dir().map(Path::to_path_buf))
    .unwrap_or_else(|| std::env::temp_dir().join(crate::brand::APP_SLUG));
    dir.join("ipc.sock")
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

#[cfg(not(unix))]
mod platform {
    use super::IpcMessage;
    use std::path::{Path, PathBuf};

    pub fn try_send(_socket_path: &Path, _msg: &IpcMessage) -> bool {
        false
    }

    pub struct IpcServer;

    impl IpcServer {
        pub fn bind(
            _socket_path: PathBuf,
            _tx: async_channel::Sender<IpcMessage>,
        ) -> std::io::Result<Self> {
            Ok(Self)
        }
    }
}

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
}
