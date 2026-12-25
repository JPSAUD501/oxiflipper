// SPDX-License-Identifier: GPL-3.0-only

//! The MCP server of `oxi` over HTTP, on this computer alone. `oxi` itself has no such door: this is for the conformance
//! suite of the protocol, which knows no other way in. Each line has a terminal of its own, because the first two go on
//! until someone ends them, and the simulated device ends when nobody can type there. The suite needs Node 22 or newer.
//!
//! ```sh
//! cargo oxi simulate
//! cargo run -p oxiflipper-oxi --example mcp_http -- sim:4242 8931
//! npx @modelcontextprotocol/conformance@0.2.0 server --url http://127.0.0.1:8931/mcp
//! ```

use std::{env, error::Error, net::Ipv4Addr};

use oxiflipper_oxi::mcp::Server;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let device = arguments.next();
    let port = arguments.next().ok_or("say the device and the port")?.parse()?;
    let server = Server::new(device, false);
    let sessions = LocalSessionManager::default().into();
    let service =
        StreamableHttpService::new(move || Ok(server.clone()), sessions, StreamableHttpServerConfig::default());
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    axum::serve(listener, axum::Router::new().route_service("/mcp", service)).await?;
    Ok(())
}
