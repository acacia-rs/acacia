//! Login and the first configuration, on the bare connection before [`crate::link::Link`] takes it over.

use acacia_auth::{Account, JavaProfile};
use acacia_java_proto::packets::{
    ApplyOptions, ClientKey, CookieRequest, CookieResponse, CustomQuery, CustomQueryAnswer, Empty, LoginCompression, LoginFinished, ServerKey, connection_options,
};
use acacia_java_proto::{PROTOCOL_VERSION, Wire, ids};
use md5::{Digest, Md5};

use crate::configuration::{self, Cookies, Registries};
use crate::frame::{Connection, Error};
use crate::key_exchange::{Handshake, SessionKeys, encoded_public, new_secret};

/// The id an offline-mode server gives `name`: a v3 UUID of `OfflinePlayer:<name>`.
pub fn offline_uuid(name: &str) -> u128 {
    let mut hash: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}")).into();
    hash[6] = hash[6] & 0x0f | 0x30;
    hash[8] = hash[8] & 0x3f | 0x80;
    u128::from_be_bytes(hash)
}

/// The account and profile to authenticate with; `None` joins offline.
pub(crate) type Session<'a> = Option<(&'a Account, &'a JavaProfile)>;

/// What `ClientboundKeyPacket` and `ClientboundSetupCompressionPacket` prepare, until the server turns it on.
#[derive(Default)]
struct Pending {
    keys: Option<SessionKeys>,
    threshold: i32,
}

impl Pending {
    /// Answers the server's key with our own, joining the session service first when it asks.
    async fn exchange(&mut self, c: &mut Connection, name: &str, server: ServerKey, session: Session<'_>) -> Result<(), Error> {
        let secret = new_secret();
        let public_key = encoded_public(&secret);
        let handshake = Handshake {
            protocol: PROTOCOL_VERSION,
            salt: server.salt,
            authenticate: server.should_authenticate,
            server_name: &server.server_id,
            client_name: name,
        };
        let keys = handshake.keys(&secret, &server.public_key, &public_key)?;
        if server.should_authenticate {
            let (account, player) = session.ok_or(Error::NeedsAccount)?;
            account.join_java_session(player, &keys.join_digest).await?;
        }
        c.send(ids::login::serverbound::KEY, &ClientKey { public_key, signature: keys.signature }).await?;
        self.keys = Some(keys);
        Ok(())
    }

    /// `applyConnectionOptions`: `options` cover what the server sends next, then `answer`, then what we send next.
    async fn apply(&mut self, c: &mut Connection, options: u8, answer: i32) -> Result<(), Error> {
        let threshold = (options & connection_options::COMPRESSION != 0).then_some(self.threshold);
        let keys = if options & connection_options::ENCRYPTION != 0 {
            Some(self.keys.take().ok_or_else(|| Error::Crypto("encryption turned on before the key exchange".into()))?)
        } else {
            None
        };
        c.set_inbound(keys.as_ref().map(|k| &k.to_client), threshold);
        c.send(answer, &Empty {}).await?;
        c.set_outbound(keys.as_ref().map(|k| &k.to_server), threshold);
        Ok(())
    }
}

/// Logs in as `name`, then sends what a client sends on entering configuration ([`configuration::hello`]).
pub(crate) async fn login(c: &mut Connection, name: &str, session: Session<'_>) -> Result<LoginFinished, Error> {
    use ids::login::{clientbound as from, serverbound as to};
    let mut pending = Pending::default();
    loop {
        let (id, body) = c.read().await?;
        let mut input = &body[..];
        match id {
            from::KEY => pending.exchange(c, name, ServerKey::read(&mut input)?, session).await?,
            from::SETUP_COMPRESSION => pending.threshold = LoginCompression::read(&mut input)?.threshold.0,
            from::APPLY_OPTIONS => pending.apply(c, ApplyOptions::read(&mut input)?.options, to::OPTIONS_APPLIED).await?,
            // A fresh connection has no cookies (only a transfer carries them over).
            from::COOKIE_REQUEST => c.send(to::COOKIE_RESPONSE, &CookieResponse { key: CookieRequest::read(&mut input)?.key, payload: None }).await?,
            // Login plugin queries go unanswered by a vanilla client: "no payload".
            from::CUSTOM_QUERY => c.send(to::CUSTOM_QUERY_ANSWER, &CustomQueryAnswer { transaction: CustomQuery::read(&mut input)?.transaction, payload: None }).await?,
            from::LOGIN_FINISHED => {
                let profile = LoginFinished::read(&mut input)?;
                pending.apply(c, profile.options, to::LOGIN_ACKNOWLEDGED).await?;
                for packet in configuration::hello() {
                    c.write(packet).await?;
                }
                return Ok(profile);
            }
            from::LOGIN_DISCONNECT => return Err(Error::Disconnected(String::read(&mut input)?)),
            other => return Err(Error::Unexpected(other, "login")),
        }
    }
}

/// The first configuration phase, up to its `FinishConfiguration`.
pub(crate) async fn configure(c: &mut Connection, cookies: &mut Cookies) -> Result<Registries, Error> {
    use ids::configuration::clientbound as from;
    let mut registries = Registries::default();
    loop {
        let (id, body) = c.read().await?;
        if id == from::DISCONNECT {
            return Err(Error::Disconnected(format!("{body:02x?}")));
        }
        registries.collect(id, &body)?;
        for packet in configuration::answer(id, &body, cookies)? {
            c.write(packet).await?;
        }
        if id == from::FINISH_CONFIGURATION {
            return Ok(registries);
        }
    }
}
