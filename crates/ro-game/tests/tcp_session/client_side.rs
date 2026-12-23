//! The client side of a zone TCP connection: the framed, ciphered client and the requests it sends.

use super::*;

impl<S: AsyncRead + AsyncWrite + Unpin> Client<S> {
    /// Runs the handshake on `io`: c2s 0x79, the s2c nonce frame.
    pub(super) async fn handshake(mut io: S) -> Self {
        let mut codec = FrameCodec::new(u16::MAX);
        let mut push = Vec::new();
        TcpMessage::LoginPush(LoginPush {})
            .encode(&mut push)
            .unwrap();
        let mut wire = BytesMut::new();
        codec
            .encode(
                Frame {
                    frame_type: FrameType::Cipher,
                    payload: Bytes::from(push),
                },
                &mut wire,
            )
            .unwrap();
        io.write_all(&wire).await.unwrap();
        let mut buf = BytesMut::new();
        let nonce_frame = loop {
            if let Some(frame) = codec.decode(&mut buf).unwrap() {
                break frame;
            }
            assert_ne!(io.read_buf(&mut buf).await.unwrap(), 0, "nonce frame");
        };
        let nonce = read_nonce_frame(&nonce_frame).expect("the first server frame is the nonce");
        Self {
            io,
            codec,
            buf,
            cipher: SessionCipher::new(&CipherKey::from_facts(), &nonce),
        }
    }

    /// Sends one cipher frame with `payload` (opcode first).
    pub(super) async fn send_payload(&mut self, mut payload: Vec<u8>) {
        self.cipher.apply(&mut payload);
        let mut wire = BytesMut::new();
        self.codec
            .encode(
                Frame {
                    frame_type: FrameType::Cipher,
                    payload: Bytes::from(payload),
                },
                &mut wire,
            )
            .unwrap();
        self.io.write_all(&wire).await.unwrap();
    }

    pub(super) async fn send(&mut self, msg: &TcpMessage) {
        let mut payload = Vec::new();
        msg.encode(&mut payload).unwrap();
        self.send_payload(payload).await;
    }

    /// The next s2c message; `None` once the server closed the connection.
    pub(super) async fn recv(&mut self) -> Option<TcpMessage> {
        let frame = tokio::time::timeout(WAIT, async {
            loop {
                if let Some(frame) = self.codec.decode(&mut self.buf).unwrap() {
                    return Some(frame);
                }
                match self.io.read_buf(&mut self.buf).await {
                    Ok(0) | Err(_) => return None,
                    Ok(_) => {}
                }
            }
        })
        .await
        .expect("the server answers or closes in time")?;
        let mut payload = frame.payload.to_vec();
        if frame.frame_type == FrameType::Cipher {
            self.cipher.apply(&mut payload);
        }
        Some(decode_tcp(Dir::S2C, &payload).unwrap())
    }

    /// Reads the login burst and checks its order (Task 23, capture `zone-20261204-141121-multi`).
    pub(super) async fn expect_burst(&mut self) {
        let mut kinds = Vec::new();
        for _ in 0..7 {
            let msg = self.recv().await.expect("a burst message");
            if let TcpMessage::LoginResult(result) = &msg {
                assert_eq!(
                    i64::from(result.result_code),
                    facts::TCP_LOGIN_RESULT_ACCEPTED
                );
                assert!(
                    !result.session_guid.as_bytes().is_empty(),
                    "0x01 carries the UDP credential"
                );
            }
            kinds.push(kind(&msg));
        }
        assert_eq!(
            kinds,
            [
                "0x01",
                "0x35/0x01",
                "0x08/0x01",
                "0x12",
                "0x08/0x00",
                "0x08/0x01",
                "0x13/0x02"
            ]
        );
    }
}

fn kind(msg: &TcpMessage) -> &'static str {
    match msg {
        TcpMessage::LoginResult(_) => "0x01",
        TcpMessage::ZoneInfo(_) => "0x35/0x01",
        TcpMessage::PartyMemberMpUpdate(_) => "0x08/0x01",
        TcpMessage::PartyMemberHpUpdate(_) => "0x08/0x00",
        TcpMessage::ItemWeightUpdate(_) => "0x12",
        TcpMessage::CharStateAttrDelta(_) => "0x13/0x02",
        TcpMessage::Pong(_) => "0x80",
        _ => "other",
    }
}

/// A c2s 0x01 with `LoginType=1`, the options in the client's order.
pub(super) fn login(account: &AccountRow, character: CharacterId, key: &SessionKey) -> TcpMessage {
    let kv = format!(
        "?{}={}?{}={}?{}={}?{}={}?{}={}?MyHash=?MySecondaryHash=?MyClanId=0",
        facts::TCP_LOGIN_LOGIN_TYPE_OPTION,
        facts::TCP_LOGIN_FIRST_LOGIN_TYPE,
        facts::TCP_LOGIN_USER_ID_OPTION,
        account.id.0,
        facts::TCP_LOGIN_FIRST_LOGIN_CHARACTER_OPTION,
        character.0,
        facts::TCP_LOGIN_ACCOUNT_NAME_OPTION,
        account.login_name,
        facts::TCP_LOGIN_FIRST_LOGIN_CREDENTIAL_OPTION,
        key.as_str(),
    );
    TcpMessage::LoginRequest(LoginRequest {
        login_request_kv: kv.into_bytes(),
        cipher_trailer: [0; 4],
        login_tail: Vec::new(),
    })
}

pub(super) fn keepalive(qpc_ticks: u64) -> TcpMessage {
    TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks })
}

pub(super) fn pong(sub_op: u8, qpc_ticks: u64, widget_ping: bool) -> TcpMessage {
    TcpMessage::Pong(Pong {
        sub_op,
        qpc_ticks,
        widget_ping,
    })
}

pub(super) fn smoothsync(position: Vec3, yaw_byte: u8) -> TcpMessage {
    TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            // Position and rotation present (catalog 0x02 `sync_flags`).
            sync_flags: 0x01 | 0x02,
            owner_timestamp: 1.0,
            world_time_seconds: 1.0,
            movement_mode: None,
            position_x: Some(position.x),
            position_y: Some(position.y),
            position_z: Some(position.z),
            yaw_byte: Some(yaw_byte),
            velocity_x_byte: None,
            velocity_y_byte: None,
            velocity_z_byte: None,
            angular_velocity_x: None,
            angular_velocity_y: None,
            angular_velocity_z: None,
        },
    })
}
