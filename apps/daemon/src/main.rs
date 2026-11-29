use std::{
    env,
    error::Error,
    io::{self, Write},
    net::{IpAddr, Ipv4Addr},
    str::FromStr,
};

use axum::Router;
use slate_protocol::DaemonPhase;
use tokio::net::TcpListener;

const DEFAULT_HOST: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const DEFAULT_PORT: u16 = 7473;
const OS_ASSIGNED_PORT: u16 = 0;
const HOST_ENV: &str = "SLATE_HOST";
const PORT_ENV: &str = "SLATE_PORT";

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let host = env_var(HOST_ENV)?.unwrap_or(DEFAULT_HOST);
    let port = env_var(PORT_ENV)?;

    let listener = bind(host, port).await?;
    let shutdown = shutdown_signal()?;
    announce(DaemonPhase::Ready {
        address: listener.local_addr()?,
    })?;

    axum::serve(listener, Router::new())
        .with_graceful_shutdown(async {
            shutdown.await;
            announce(DaemonPhase::Stopping).ok();
        })
        .await?;
    Ok(())
}

fn env_var<T>(name: &str) -> Result<Option<T>, String>
where
    T: FromStr,
    T::Err: std::fmt::Display,
{
    env::var(name)
        .ok()
        .map(|value| {
            value
                .parse()
                .map_err(|error| format!("{name}={value}: {error}"))
        })
        .transpose()
}

async fn bind(host: IpAddr, port: Option<u16>) -> io::Result<TcpListener> {
    if let Some(port) = port {
        return TcpListener::bind((host, port)).await;
    }
    match TcpListener::bind((host, DEFAULT_PORT)).await {
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            TcpListener::bind((host, OS_ASSIGNED_PORT)).await
        }
        result => result,
    }
}

fn announce(phase: DaemonPhase) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &phase)?;
    writeln!(stdout)
}

#[cfg(unix)]
fn shutdown_signal() -> io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
    })
}

#[cfg(windows)]
fn shutdown_signal() -> io::Result<impl Future<Output = ()>> {
    let mut ctrl_c = tokio::signal::windows::ctrl_c()?;
    Ok(async move {
        ctrl_c.recv().await;
    })
}
