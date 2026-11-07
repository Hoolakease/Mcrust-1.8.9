//! Microsoft device authorization -> Xbox Live -> XSTS -> Minecraft services.
//! IAS-compatible browser login plus device authorization. Passwords are only
//! entered on Microsoft's site. Refresh credentials can be sealed with DPAPI.
//! IAS source attribution and supplied LGPL-3.0 text: docs/THIRD-PARTY-NOTICES.md.
use anyhow::{bail, ensure, Context, Result};
use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const AUTH: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const SCOPE: &str = "XboxLive.signin offline_access";
pub const IAS_CLIENT_ID: &str = "54fd49e4-2103-4044-9603-2b028c814ec3";
const IAS_REDIRECT: &str = "http://localhost:59125";
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct RefreshCredential {
    client_id: String,
    refresh_token: String,
    legacy: bool,
}

#[derive(Clone)]
pub struct Session {
    pub name: String,
    pub uuid: String,
    access_token: String,
    expires: Instant,
    pub(crate) credential: Option<RefreshCredential>,
}
impl Session {
    pub fn valid(&self) -> bool {
        Instant::now() < self.expires && !self.access_token.is_empty()
    }
    pub(crate) fn restored(name: String, uuid: String, credential: RefreshCredential) -> Self {
        Self {
            name,
            uuid,
            credential: Some(credential),
            access_token: String::new(),
            expires: Instant::now(),
        }
    }
    pub fn join(&self, hash: &str) -> Result<()> {
        ensure!(
            Instant::now() < self.expires,
            "Session expired; sign in again"
        );
        let response = client()?.post("https://sessionserver.mojang.com/session/minecraft/join")
            .json(&json!({"accessToken":self.access_token,"selectedProfile":self.uuid,"serverId":hash})).send()?;
        ensure!(
            response.status().is_success(),
            "Minecraft session join rejected (HTTP {}); sign in again",
            response.status()
        );
        Ok(())
    }
}

fn client() -> Result<Client> {
    Ok(Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("Mcrust/0.1.0")
        .build()?)
}

fn checked(response: reqwest::blocking::Response, stage: &str) -> Result<Value> {
    let status = response.status();
    // Do not expose service response bodies, which can include credentials.
    ensure!(status.is_success(), "{stage} failed (HTTP {status}). Check application approval, account ownership, and Xbox account setup.");
    response
        .json()
        .with_context(|| format!("Invalid {stage} response"))
}
fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .with_context(|| format!("Missing {key} in authentication response"))
}

#[derive(Deserialize)]
struct Device {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    #[serde(default = "default_interval")]
    interval: u64,
}
fn default_interval() -> u64 {
    5
}

pub fn login(client_id: &str, cancel: &AtomicBool, progress: impl Fn(String)) -> Result<Session> {
    ensure!(
        !client_id.trim().is_empty(),
        "Set your Microsoft application client ID first"
    );
    let http = client()?;
    progress("Requesting Microsoft sign-in code…".into());
    let device: Device = serde_json::from_value(checked(
        http.post(format!("{AUTH}/devicecode"))
            .form(&[("client_id", client_id), ("scope", SCOPE)])
            .send()?,
        "Microsoft device authorization",
    )?)?;
    progress(format!(
        "Open {} and enter {}. Waiting for sign-in…",
        device.verification_uri, device.user_code
    ));
    let deadline = Instant::now() + Duration::from_secs(device.expires_in.min(1800));
    let mut interval = device.interval.max(1);
    let tokens = loop {
        let next = Instant::now() + Duration::from_secs(interval);
        while Instant::now() < next {
            ensure!(!cancel.load(Ordering::Relaxed), "Sign-in canceled");
            ensure!(Instant::now() < deadline, "Microsoft sign-in code expired");
            std::thread::sleep(Duration::from_millis(200));
        }
        let response = http
            .post(format!("{AUTH}/token"))
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id),
                ("device_code", device.device_code.as_str()),
            ])
            .send()?;
        let status = response.status();
        let v: Value = response.json()?;
        if status.is_success() {
            break v;
        }
        match v["error"].as_str().unwrap_or("") {
            "authorization_pending" => {},
            "slow_down" => interval += 5,
            "authorization_declined" | "access_denied" => bail!("Microsoft sign-in was declined"),
            "expired_token" => bail!("Microsoft sign-in code expired"),
            _ => bail!("Microsoft token exchange failed (HTTP {status}); check your application configuration"),
        }
    };
    ensure!(!cancel.load(Ordering::Relaxed), "Sign-in canceled");
    let credential = tokens["refresh_token"].as_str().map(|t| RefreshCredential {
        client_id: client_id.to_owned(),
        refresh_token: t.to_owned(),
        legacy: false,
    });
    minecraft_session(
        &http,
        field(&tokens, "access_token")?,
        credential,
        &progress,
    )
}
fn minecraft_session(
    http: &Client,
    msa_token: &str,
    credential: Option<RefreshCredential>,
    progress: &impl Fn(String),
) -> Result<Session> {
    progress("Signing in to Xbox Live…".into());
    let xbox = checked(http.post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&json!({"Properties":{"AuthMethod":"RPS","SiteName":"user.auth.xboxlive.com","RpsTicket":format!("d={msa_token}")},"RelyingParty":"http://auth.xboxlive.com","TokenType":"JWT"})).send()?,"Xbox Live")?;
    let xbox_token = field(&xbox, "Token")?;
    let xsts = checked(http.post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&json!({"Properties":{"SandboxId":"RETAIL","UserTokens":[xbox_token]},"RelyingParty":"rp://api.minecraftservices.com/","TokenType":"JWT"})).send()?,"XSTS")?;
    let uhs = xsts
        .pointer("/DisplayClaims/xui/0/uhs")
        .and_then(Value::as_str)
        .context("XSTS user hash missing")?;
    let xsts_token = field(&xsts, "Token")?;
    progress("Checking Minecraft Java profile…".into());
    let minecraft = checked(
        http.post("https://api.minecraftservices.com/authentication/login_with_xbox")
            .json(&json!({"identityToken":format!("XBL3.0 x={uhs};{xsts_token}")}))
            .send()?,
        "Minecraft authentication",
    )?;
    let token = field(&minecraft, "access_token")?;
    let entitlements = checked(
        http.get("https://api.minecraftservices.com/entitlements/mcstore")
            .bearer_auth(token)
            .send()?,
        "Minecraft ownership check",
    )?;
    ensure!(
        entitlements["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|i| matches!(
                i["name"].as_str(),
                Some("game_minecraft" | "product_minecraft")
            ))),
        "This account has no Minecraft Java entitlement"
    );
    let profile = checked(
        http.get("https://api.minecraftservices.com/minecraft/profile")
            .bearer_auth(token)
            .send()?,
        "Minecraft profile",
    )?;
    let uuid = field(&profile, "id")?.to_owned();
    ensure!(
        uuid.len() == 32 && uuid.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid profile UUID"
    );
    Ok(Session {
        name: field(&profile, "name")?.to_owned(),
        uuid,
        access_token: token.to_owned(),
        credential,
        expires: Instant::now()
            + Duration::from_secs(
                minecraft["expires_in"]
                    .as_u64()
                    .unwrap_or(3600)
                    .saturating_sub(30),
            ),
    })
}

fn pkce_challenge(verifier: &str) -> String {
    use base64::Engine;
    use sha2::Digest;
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(sha2::Sha256::digest(verifier.as_bytes()))
}
fn callback_code(target: &str, expected: &str) -> Result<Option<String>> {
    ensure!(target.starts_with("/?"), "Unexpected sign-in callback path");
    let url = reqwest::Url::parse(&format!("http://localhost{target}"))?;
    let pairs = url.query_pairs().collect::<Vec<_>>();
    let states = pairs
        .iter()
        .filter(|(k, _)| k == "state")
        .collect::<Vec<_>>();
    ensure!(
        states.len() == 1 && states[0].1 == expected,
        "Sign-in callback state mismatch"
    );
    if pairs.iter().any(|(k, _)| k == "error") {
        return Ok(None);
    }
    let codes = pairs
        .iter()
        .filter(|(k, _)| k == "code")
        .collect::<Vec<_>>();
    ensure!(
        codes.len() == 1 && !codes[0].1.is_empty(),
        "Missing sign-in authorization code"
    );
    Ok(Some(codes[0].1.to_string()))
}
pub fn login_browser(cancel: &AtomicBool, progress: impl Fn(String)) -> Result<Session> {
    use base64::Engine;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:59125")
        .context("Cannot bind IAS login callback on port 59125; another login may be running")?;
    listener.set_nonblocking(true)?;
    let verifier =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
    let state = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
    let challenge = pkce_challenge(&verifier);
    let mut url = reqwest::Url::parse("https://login.live.com/oauth20_authorize.srf")?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", IAS_CLIENT_ID),
        ("response_type", "code"),
        ("redirect_uri", IAS_REDIRECT),
        ("scope", "XboxLive.signin XboxLive.offline_access"),
        ("prompt", "select_account"),
        ("state", state.as_str()),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
    ]);
    progress("Complete Microsoft sign-in in your browser (In-Game Account Switcher).".into());
    webbrowser::open(url.as_str()).context("Could not open the sign-in browser")?;
    let deadline = Instant::now() + Duration::from_secs(600);
    let code = loop {
        ensure!(!cancel.load(Ordering::Relaxed), "Sign-in canceled");
        ensure!(Instant::now() < deadline, "Browser sign-in timed out");
        match listener.accept() {
            Ok((mut stream, peer)) => {
                ensure!(
                    peer.ip().is_loopback(),
                    "Non-loopback authentication callback"
                );
                stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                stream.set_write_timeout(Some(Duration::from_secs(2)))?;
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                while request.len() < 8192 && !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => request.extend_from_slice(&chunk[..n]),
                        Err(_) => break,
                    }
                }
                let text = String::from_utf8_lossy(&request);
                let mut parts = text.lines().next().unwrap_or("").split_whitespace();
                let method = parts.next().unwrap_or("");
                let target = parts.next().unwrap_or("");
                let result = if method == "GET" {
                    callback_code(target, &state)
                } else {
                    Err(anyhow::anyhow!("Unexpected callback method"))
                };
                let (status, body) = if result.is_ok() {
                    (
                        "200 OK",
                        "Minecraft sign-in received. You can close this tab and return to Mcrust.",
                    )
                } else {
                    ("400 Bad Request","This sign-in callback was not accepted. Return to the game or finish the original sign-in request.")
                };
                let response=format!("HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len());
                let _ = stream.write_all(response.as_bytes());
                if let Ok(code) = result {
                    break code.context("Microsoft sign-in declined")?;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100))
            }
            Err(e) => return Err(e.into()),
        }
    };
    drop(listener);
    let http = client()?;
    progress("Exchanging Microsoft authorization…".into());
    let tokens = checked(
        http.post("https://login.live.com/oauth20_token.srf")
            .form(&[
                ("client_id", IAS_CLIENT_ID),
                ("redirect_uri", IAS_REDIRECT),
                ("scope", "XboxLive.signin XboxLive.offline_access"),
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("code_verifier", verifier.as_str()),
            ])
            .send()?,
        "IAS Microsoft authorization",
    )?;
    ensure!(!cancel.load(Ordering::Relaxed), "Sign-in canceled");
    let credential = tokens["refresh_token"].as_str().map(|t| RefreshCredential {
        client_id: IAS_CLIENT_ID.into(),
        refresh_token: t.to_owned(),
        legacy: true,
    });
    minecraft_session(
        &http,
        field(&tokens, "access_token")?,
        credential,
        &progress,
    )
}
pub fn refresh(session: &Session, progress: impl Fn(String)) -> Result<Session> {
    let credential = session
        .credential
        .as_ref()
        .context("This account needs a new browser sign-in")?;
    let http = client()?;
    progress(format!("Refreshing {}…", session.name));
    let endpoint = if credential.legacy {
        "https://login.live.com/oauth20_token.srf".to_owned()
    } else {
        format!("{AUTH}/token")
    };
    let mut form = vec![
        ("client_id", credential.client_id.as_str()),
        ("grant_type", "refresh_token"),
        ("refresh_token", credential.refresh_token.as_str()),
    ];
    if credential.legacy {
        form.extend([
            ("redirect_uri", IAS_REDIRECT),
            ("scope", "XboxLive.signin XboxLive.offline_access"),
        ]);
    }
    let tokens = checked(
        http.post(endpoint).form(&form).send()?,
        "Microsoft session refresh",
    )?;
    let mut updated = credential.clone();
    if let Some(token) = tokens["refresh_token"].as_str() {
        updated.refresh_token = token.to_owned();
    }
    minecraft_session(
        &http,
        field(&tokens, "access_token")?,
        Some(updated),
        &progress,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_reference_vector() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
    #[test]
    fn callback_validates_state_and_decodes_code() {
        assert_eq!(
            callback_code("/?state=nonce&code=a%2Bb%3D&extra=yes", "nonce").unwrap(),
            Some("a+b=".to_owned())
        );
        assert!(callback_code("/?code=secret&state=wrong", "nonce").is_err());
        assert!(callback_code("/?code=secret&state=nonce&state=nonce", "nonce").is_err());
        assert_eq!(
            callback_code("/?error=access_denied&state=nonce", "nonce").unwrap(),
            None
        );
    }
}
