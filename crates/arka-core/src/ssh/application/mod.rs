//! F-24: aplicación del contexto `ssh`.

#[cfg(test)]
pub mod fakes;
pub mod handlers;
pub mod ports;

pub use handlers::*;
pub use ports::{
    RemoteCloneRequest, RemoteScan, SshConnectionsStore, SshGateway, SshIdGenerator,
    SshRepositoriesStore,
};
