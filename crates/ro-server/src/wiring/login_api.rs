//! World behind the login API (P9-411: moved from `wiring.rs`): [`LoginGateway`] and the login history.

use super::*;

/// World as the login API sees it (`ro_login::WorldGateway`).
#[derive(Debug, Clone)]
pub struct LoginGateway {
    world: WorldHandle,
    history: Option<LoginHistory>,
    /// The address the client is sent to for each zone endpoint: its advertised address and the
    /// UDP port it listens on.
    endpoints: Arc<HashMap<EndpointId, SocketAddr>>,
    /// What a database outage has closed (K234 (3)); `None`: the logins are always open.
    outage: Option<watch::Receiver<OutagePhase>>,
}

impl LoginGateway {
    /// A gateway to `world` that hands out `endpoints` (endpoint → announced address).
    pub fn new(world: WorldHandle, endpoints: HashMap<EndpointId, SocketAddr>) -> Self {
        Self {
            world,
            history: None,
            endpoints: Arc::new(endpoints),
            outage: None,
        }
    }

    /// This gateway, which opens no session and selects no character while `outage` has closed the
    /// logins (K234 (3), [`crate::outage`]).
    pub fn closed_by(mut self, outage: watch::Receiver<OutagePhase>) -> Self {
        self.outage = Some(outage);
        self
    }

    /// # Errors
    /// [`GatewayError::Unavailable`] while a database outage has closed the logins.
    pub(super) fn logins_open(&self) -> Result<(), GatewayError> {
        let open = self
            .outage
            .as_ref()
            .is_none_or(|outage| *outage.borrow() == OutagePhase::Open);
        if open {
            Ok(())
        } else {
            // `watch_outage` wrote its error line; every waiting player tries again and again.
            tracing::debug!(target: subsystem::LOGIN, "login refused: the database gives no answer");
            Err(GatewayError::Unavailable)
        }
    }

    /// The gateway that also writes each login into its account's history (Phase 8 Task 12).
    #[must_use]
    pub fn with_history(self, events: PgAccountEvents, clock: Arc<dyn Clock>) -> Self {
        Self {
            history: Some(LoginHistory { events, clock }),
            ..self
        }
    }
}

/// Where the logins of the game are written down for the owner of the account.
#[derive(Clone)]
pub(super) struct LoginHistory {
    events: PgAccountEvents,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for LoginHistory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoginHistory")
    }
}

impl LoginHistory {
    /// Writes the login of `account` from `from` (its shortened address, K300 (3)); the login does not wait
    /// for it.
    pub(super) fn note(&self, account: AccountId, from: std::net::IpAddr) {
        let Ok(at) = jiff::Timestamp::from_millisecond(self.clock.unix_millis()) else {
            return;
        };
        let events = self.events.clone();
        tokio::spawn(async move {
            let event = NewAccountEvent {
                account,
                kind: AccountEventKind::GameLogin,
                source: AccountEventSource::Game,
                at,
            };
            if let Err(error) = events.record_login(&event, from).await {
                tracing::warn!(target: subsystem::LOGIN, account_id = account.0, %error, "login missing in the account's history");
            }
        });
    }
}

/// What the login API may learn of a World refusal. Errors without a gateway counterpart are
/// logged here and become `Unavailable`; no error carries a credential (R-SEC-1).
pub fn gateway_error(error: WorldError) -> GatewayError {
    match error {
        WorldError::CredentialRejected { .. } => GatewayError::SessionRejected,
        WorldError::CharacterNotOwned(_) => GatewayError::CharacterNotOwned,
        WorldError::Punished => GatewayError::Punished,
        WorldError::ZoneNotServed { .. } => GatewayError::ZoneNotServed,
        WorldError::ChannelsFull { .. } => GatewayError::ChannelsFull,
        other => {
            tracing::warn!(target: subsystem::LOGIN, error = %other, "world refused a login request");
            GatewayError::Unavailable
        }
    }
}

impl WorldGateway for LoginGateway {
    async fn open_session(&self, account: &ro_db::AccountRow) -> Result<SessionKey, GatewayError> {
        self.logins_open()?;
        let session = self
            .world
            .open_session(SessionAccount::from(account))
            .await
            .map_err(gateway_error)?;
        Ok(session)
    }

    async fn open_session_from(
        &self,
        account: &ro_db::AccountRow,
        from: std::net::IpAddr,
    ) -> Result<SessionKey, GatewayError> {
        self.logins_open()?;
        self.world
            .open_session_from(SessionAccount::from(account), from)
            .await
            .map_err(gateway_error)
    }

    async fn hold_session_from(
        &self,
        account: &ro_db::AccountRow,
        from: std::net::IpAddr,
    ) -> Result<SessionKey, GatewayError> {
        self.logins_open()?;
        self.world
            .hold_session_from(SessionAccount::from(account), from)
            .await
            .map_err(gateway_error)
    }

    async fn release_session(
        &self,
        session: &SessionKey,
        from: Option<std::net::IpAddr>,
    ) -> Result<(), GatewayError> {
        self.world
            .release_session(session, from)
            .await
            .map_err(gateway_error)
    }

    async fn session_from(
        &self,
        session: &SessionKey,
        from: std::net::IpAddr,
    ) -> Result<AccountId, GatewayError> {
        self.world
            .session_account_from(session, from)
            .await
            .map(|account| account.id)
            .map_err(gateway_error)
    }

    async fn logged_in(&self, account: AccountId, from: std::net::IpAddr) {
        if let Some(history) = &self.history {
            history.note(account, from);
        }
    }

    async fn session(&self, session: &SessionKey) -> Result<AccountId, GatewayError> {
        self.world
            .session_account(session)
            .await
            .map(|account| account.id)
            .map_err(gateway_error)
    }

    async fn select(
        &self,
        account: AccountId,
        session: &SessionKey,
        character: CharacterId,
    ) -> Result<ZoneTicket, GatewayError> {
        self.logins_open()?;
        let selection = self
            .world
            .select(account, session, character)
            .await
            .map_err(gateway_error)?;
        let Some(addr) = self.endpoints.get(&selection.zone_endpoint) else {
            tracing::error!(
                target: subsystem::LOGIN,
                endpoint_id = selection.zone_endpoint.0,
                "world picked an endpoint without a configured address"
            );
            return Err(GatewayError::Unavailable);
        };
        let Some(wire_zone) = ChannelKey::new(selection.zone, selection.channel).wire_zone_number()
        else {
            tracing::error!(
                target: subsystem::LOGIN,
                zone_id = selection.zone.0,
                channel = selection.channel.get(),
                "world picked a channel without a wire zone number"
            );
            return Err(GatewayError::Unavailable);
        };
        Ok(ZoneTicket {
            zone_ip: addr.ip(),
            zone_port: addr.port(),
            zone: selection.zone,
            channel: u32::from(selection.channel.get()),
            wire_zone,
        })
    }

    async fn open_channels(&self) -> Result<Vec<(ZoneId, u16)>, GatewayError> {
        let overview = self.world.overview().await.map_err(gateway_error)?;
        Ok(overview
            .instances
            .iter()
            .filter_map(|i| Some((ZoneId(i.zone_id), u16::try_from(i.channel).ok()?)))
            .collect())
    }

    async fn logout(&self, session: &SessionKey) -> Result<(), GatewayError> {
        self.world.logout(session).await.map_err(gateway_error)
    }
}
