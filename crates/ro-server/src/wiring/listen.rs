//! The listeners and the numbers of the start of the game (P9-411: moved from the start in `wiring.rs`): the
//! zone endpoints' sockets, the login API's configuration, the endpoints' generators and the server's number.

use super::*;

/// The sockets of the zone endpoints, bound before anything serves.
pub(super) struct ZoneListeners {
    /// What each endpoint is bound to and announces.
    pub(super) addrs: Vec<ZoneAddrs>,
    /// The TCP listener and the UDP socket of each endpoint.
    pub(super) endpoints: Vec<(TcpEndpoint, UdpEndpoint)>,
    /// The address the login API hands out for each endpoint.
    pub(super) announced: HashMap<EndpointId, SocketAddr>,
}

/// Binds every zone endpoint of the rows.
///
/// # Errors
/// [`BootError::Listen`] for a socket that cannot be bound.
pub(super) fn bind_zone_endpoints(network: &Network) -> Result<ZoneListeners, BootError> {
    let mut addrs = Vec::new();
    let mut endpoints = Vec::new();
    let mut announced = HashMap::new();
    for endpoint in &network.zone_endpoints {
        let tcp = TcpEndpoint::bind(endpoint).map_err(|e| endpoint_error(endpoint, "tcp", e))?;
        let udp = UdpEndpoint::bind(endpoint).map_err(|e| endpoint_error(endpoint, "udp", e))?;
        let name = || format!("zone endpoint {}", endpoint.endpoint.0);
        let tcp_configured = endpoint
            .tcp_bind_addr()
            .unwrap_or_else(|_| endpoint.udp_bind_addr());
        let tcp_addr = bound(name, tcp_configured, tcp.local_addr())?;
        let udp_addr = bound(name, endpoint.udp_bind_addr(), udp.local_addr())?;
        let public = SocketAddr::new(endpoint.public_ip, udp_addr.port());
        announced.insert(endpoint.endpoint, public);
        addrs.push(ZoneAddrs {
            endpoint: endpoint.endpoint,
            tcp: tcp_addr,
            udp: udp_addr,
            announced: public,
        });
        endpoints.push((tcp, udp));
    }
    Ok(ZoneListeners {
        addrs,
        endpoints,
        announced,
    })
}

/// The login API's configuration from the rows and the settings; says what is not checked.
///
/// # Errors
/// [`BootError::Config`] for limits or GM networks that do not parse.
pub(super) fn login_config(cfg: &Config, network: &Network) -> Result<LoginConfig, BootError> {
    let login_config = LoginConfig {
        bind: network.login_bind,
        dev_bind: network.login_dev_bind,
        tls: cfg.login.tls.clone(),
        server_id: network.server_id,
        servers: network.listed.clone(),
        session_ttl_s: cfg.login.session_ttl_s,
        lan_public_ip: network.lan_public_ip,
        limits: cfg
            .limits
            .clone()
            .unwrap_or_default()
            .login()
            .map_err(|e| BootError::Config(format!("{e:#}")))?,
        gm_networks: cfg
            .gm_networks()
            .map_err(|e| BootError::Config(format!("{e:#}")))?,
        pre_login_salt: cfg
            .pre_login_salt
            .as_ref()
            .and_then(|salt| ro_login::PreLoginSalt::new(salt.expose())),
    };
    if login_config.pre_login_salt.is_none() {
        tracing::info!(
            target: subsystem::BOOT,
            "the secret of /pre-login is not checked: RO_PRELOGIN_SALT is not set"
        );
    }
    if login_config.gm_networks.is_nobody() {
        tracing::warn!(
            target: subsystem::BOOT,
            "no GM can log in: RO_GM_NETWORKS names no network (docs/tools/deployment.md)"
        );
    }
    Ok(login_config)
}

/// The generators and links of `count` zone endpoints, drawn before the first instance.
///
/// # Errors
/// [`BootError::Rng`] when the operating system's generator fails.
pub(super) fn endpoint_deps(
    count: usize,
    cfg: &Config,
    clock: &Arc<dyn Clock>,
    wire: &WireDump,
) -> Result<Vec<(TcpEndpointDeps, UdpEndpointDeps<UeConnector>)>, BootError> {
    let mut endpoint_deps = Vec::new();
    for _ in 0..count {
        endpoint_deps.push((
            TcpEndpointDeps {
                conn: TcpConn::new(CipherKey::from_facts(), cfg.net, Arc::clone(clock)),
                rng: csprng()?,
                clock: Arc::clone(clock),
                wire: wire.clone(),
            },
            UdpEndpointDeps {
                connector: UeConnector,
                handshake_rng: csprng()?,
                rng: csprng()?,
                clock: Arc::clone(clock),
                wire: wire.clone(),
            },
        ));
    }
    Ok(endpoint_deps)
}

/// The server's own number; K374: the row's `crafting_recipe_list`, when set, names the recipe list this
/// server offers.
///
/// # Errors
/// [`BootError::Config`] for a `server_id` that is no `game_server_id`.
pub(super) fn server_number(network: &Network) -> Result<ServerNumber, BootError> {
    let server = ServerNumber::new(network.server_id)
        .ok_or_else(|| {
            BootError::Config(format!(
                "server_id {} is not a game_server_id",
                network.server_id
            ))
        })?
        .with_recipe_list(network.crafting_recipe_list);
    if let Some(list) = network.crafting_recipe_list {
        tracing::info!(
            target: subsystem::BOOT,
            list,
            server_id = network.server_id,
            "the crafting recipe list is game_server.crafting_recipe_list, not server_id"
        );
    }
    Ok(server)
}
