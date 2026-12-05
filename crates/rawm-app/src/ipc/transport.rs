//! Platform IPC transport: a Unix domain socket or a Windows named pipe.

use crate::error::Result;

/// A bidirectional, line-oriented IPC stream.
pub trait Stream: Send {
    /// Reads one newline-terminated message.
    ///
    /// Returns `Ok(None)` at end of stream.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Ipc`] when the underlying read fails.
    fn read_line(&mut self) -> Result<Option<String>>;

    /// Writes one message followed by a newline.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Ipc`] when the underlying write fails.
    fn write_line(&mut self, line: &str) -> Result<()>;
}

/// A listening IPC endpoint.
pub struct Server {
    inner: platform::Server,
}

impl Server {
    /// Binds the endpoint, removing a stale socket file if necessary.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Ipc`] when the endpoint cannot be created.
    pub fn bind(endpoint: &str) -> Result<Self> {
        Ok(Self {
            inner: platform::Server::bind(endpoint)?,
        })
    }

    /// Blocks until a client connects.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Ipc`] when the accept fails.
    pub fn accept(&mut self) -> Result<Box<dyn Stream>> {
        self.inner.accept()
    }
}

/// Connects to a running daemon.
///
/// # Errors
///
/// Returns [`Error::DaemonNotRunning`] when nothing is listening.
pub fn connect(endpoint: &str) -> Result<Box<dyn Stream>> {
    platform::connect(endpoint)
}

#[cfg(unix)]
mod platform {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    use super::Stream;
    use crate::error::{Error, Result};

    pub(super) struct Server {
        listener: UnixListener,
        path: PathBuf,
    }

    impl Server {
        pub(super) fn bind(endpoint: &str) -> Result<Self> {
            let path = PathBuf::from(endpoint);
            if path.exists() {
                // A stale socket left behind by `SIGKILL` or `panic = "abort"`
                // refuses connections; only then is it safe to unlink.
                if UnixStream::connect(&path).is_err() {
                    let _ = std::fs::remove_file(&path);
                }
            }
            let listener = UnixListener::bind(&path)?;
            Ok(Self { listener, path })
        }

        pub(super) fn accept(&mut self) -> Result<Box<dyn Stream>> {
            let (stream, _address) = self.listener.accept()?;
            Ok(Box::new(UnixStreamWrapper {
                reader: BufReader::new(stream.try_clone()?),
                writer: stream,
            }))
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    struct UnixStreamWrapper {
        reader: BufReader<UnixStream>,
        writer: UnixStream,
    }

    impl Stream for UnixStreamWrapper {
        fn read_line(&mut self) -> Result<Option<String>> {
            let mut line = String::new();
            let read = self.reader.read_line(&mut line)?;
            if read == 0 {
                return Ok(None);
            }
            Ok(Some(line.trim_end().to_owned()))
        }

        fn write_line(&mut self, line: &str) -> Result<()> {
            self.writer.write_all(line.as_bytes())?;
            self.writer.write_all(b"\n")?;
            self.writer.flush()?;
            Ok(())
        }
    }

    pub(super) fn connect(endpoint: &str) -> Result<Box<dyn Stream>> {
        let stream = UnixStream::connect(endpoint).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound
                || error.kind() == std::io::ErrorKind::ConnectionRefused
            {
                Error::DaemonNotRunning
            } else {
                Error::Io(error)
            }
        })?;
        Ok(Box::new(UnixStreamWrapper {
            reader: BufReader::new(stream.try_clone()?),
            writer: stream,
        }))
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE,
        GetLastError, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
    };

    use super::Stream;
    use crate::error::{Error, Result};

    type Handle = *mut core::ffi::c_void;

    fn to_wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) struct Server {
        name: Vec<u16>,
        handle: Handle,
    }

    impl Server {
        pub(super) fn bind(endpoint: &str) -> Result<Self> {
            let name = to_wide(endpoint);
            let handle = create_instance(&name)?;
            Ok(Self { name, handle })
        }

        pub(super) fn accept(&mut self) -> Result<Box<dyn Stream>> {
            // SAFETY: the handle is a valid pipe instance.
            unsafe {
                let connected = ConnectNamedPipe(self.handle, std::ptr::null_mut());
                if connected == 0 && GetLastError() != ERROR_PIPE_CONNECTED {
                    return Err(Error::Ipc("ConnectNamedPipe failed".to_owned()));
                }
            }
            // Hand the connected instance to the stream and prepare a fresh
            // instance for the next client.
            let connected_handle = self.handle;
            self.handle = create_instance(&self.name)?;
            Ok(Box::new(PipeStream {
                handle: connected_handle,
                buffer: Vec::new(),
                owns_handle: true,
            }))
        }
    }

    fn create_instance(name: &[u16]) -> Result<Handle> {
        // SAFETY: `name` is NUL-terminated and outlives the call.
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                8192,
                8192,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(Error::Ipc("CreateNamedPipeW failed".to_owned()));
        }
        Ok(handle)
    }

    impl Drop for Server {
        fn drop(&mut self) {
            // SAFETY: the handle was created by `CreateNamedPipeW`.
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }

    struct PipeStream {
        handle: Handle,
        buffer: Vec<u8>,
        owns_handle: bool,
    }

    // SAFETY: the handle is only used from the thread that owns the stream;
    // `Stream` requires `Send` so the daemon can move a connection into its
    // own worker thread, which never shares the handle with another thread.
    unsafe impl Send for PipeStream {}

    impl PipeStream {
        fn fill(&mut self) -> Result<usize> {
            let mut chunk = [0u8; 4096];
            let mut read = 0u32;
            // SAFETY: `chunk` is a valid buffer and `read` is a valid
            // out-pointer.
            let ok = unsafe {
                ReadFile(
                    self.handle,
                    chunk.as_mut_ptr(),
                    chunk.len() as u32,
                    &raw mut read,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(Error::Ipc("ReadFile failed".to_owned()));
            }
            self.buffer.extend_from_slice(&chunk[..read as usize]);
            Ok(read as usize)
        }
    }

    impl Stream for PipeStream {
        fn read_line(&mut self) -> Result<Option<String>> {
            loop {
                if let Some(position) = self.buffer.iter().position(|byte| *byte == b'\n') {
                    let line: Vec<u8> = self.buffer.drain(..=position).collect();
                    let text = String::from_utf8_lossy(&line[..line.len() - 1]).into_owned();
                    return Ok(Some(text));
                }
                if self.fill()? == 0 {
                    return Ok(None);
                }
            }
        }

        fn write_line(&mut self, line: &str) -> Result<()> {
            let mut payload = line.as_bytes().to_vec();
            payload.push(b'\n');
            let mut written = 0u32;
            // SAFETY: `payload` is a valid buffer and `written` is a valid
            // out-pointer.
            let ok = unsafe {
                WriteFile(
                    self.handle,
                    payload.as_ptr(),
                    payload.len() as u32,
                    &raw mut written,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(Error::Ipc("WriteFile failed".to_owned()));
            }
            Ok(())
        }
    }

    impl Drop for PipeStream {
        fn drop(&mut self) {
            // SAFETY: the handle is still owned by the server when
            // `owns_handle` is false.
            unsafe {
                if self.owns_handle {
                    CloseHandle(self.handle);
                } else {
                    DisconnectNamedPipe(self.handle);
                }
            }
        }
    }

    pub(super) fn connect(endpoint: &str) -> Result<Box<dyn Stream>> {
        let name = to_wide(endpoint);
        for _ in 0..8 {
            // SAFETY: `name` is NUL-terminated and outlives the call.
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if handle != INVALID_HANDLE_VALUE {
                return Ok(Box::new(PipeStream {
                    handle,
                    buffer: Vec::new(),
                    owns_handle: true,
                }));
            }
            // SAFETY: thread-local OS last error.
            let err = unsafe { GetLastError() };
            if err != ERROR_PIPE_BUSY {
                return Err(Error::DaemonNotRunning);
            }
            // All server instances are temporarily busy while the daemon
            // finishes cycling `ConnectNamedPipe`; wait briefly and retry.
            // SAFETY: `name` is NUL-terminated.
            let waited = unsafe { WaitNamedPipeW(name.as_ptr(), 250) };
            if waited == 0 {
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }
        Err(Error::Ipc("named pipe busy".to_owned()))
    }
}
