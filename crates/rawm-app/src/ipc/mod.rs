//! Daemon ↔ UI IPC.

pub mod protocol;
pub mod transport;

use rawm_platform::AppPaths;

pub use protocol::{
    DaemonState, DeviceSnapshot, PacketDirection, PacketLogEntry, Request, Response,
};
pub use transport::{Server, Stream};

/// Returns the platform IPC endpoint.
///
/// # Errors
///
/// Returns [`crate::Error::Platform`] when the application directory cannot be
/// discovered.
pub fn endpoint() -> crate::Result<String> {
    let paths = AppPaths::discover()?;
    #[cfg(windows)]
    {
        Ok(paths.ipc_pipe_name())
    }
    #[cfg(unix)]
    {
        Ok(paths.ipc_socket().display().to_string())
    }
}

/// Sends one request and waits for the reply.
///
/// # Errors
///
/// Returns [`crate::Error::DaemonNotRunning`] when nothing is listening and
/// [`crate::Error::Ipc`] when the exchange fails.
pub fn call(request: &Request) -> crate::Result<Response> {
    let endpoint = endpoint()?;
    let mut stream = transport::connect(&endpoint)?;
    let payload = serde_json::to_string(request)?;
    stream.write_line(&payload)?;
    let line = stream
        .read_line()?
        .ok_or_else(|| crate::Error::Ipc("daemon closed the connection".to_owned()))?;
    Ok(serde_json::from_str(&line)?)
}

/// Returns `true` when a daemon answers a ping.
#[must_use]
pub fn is_running() -> bool {
    matches!(call(&Request::Ping), Ok(Response::Ok))
}
