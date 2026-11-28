use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::blocking::{Client, RequestBuilder, Response, multipart};
use reqwest::{Method, StatusCode, Url};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use sha2::{Digest, Sha256};

pub const PROFILE_URL: &str = "https://www.minecraft.net/en-us/msaprofile/mygames/editskin";
pub const PROFILE_URL_RU: &str = "https://www.minecraft.net/ru-ru/msaprofile/mygames/editskin";
const AUTHORIZE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBOX_USER_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XBOX_XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MINECRAFT_LOGIN_URL: &str =
    "https://api.minecraftservices.com/authentication/login_with_xbox";
const MINECRAFT_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const SKIN_UPLOAD_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const CAPE_URL: &str = "https://api.minecraftservices.com/minecraft/profile/capes/active";
const SIGN_IN_SCOPE: &str = "XboxLive.signin";
const MAX_TEXTURE_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    pub name: String,
    #[serde(default)]
    pub skins: Vec<Skin>,
    #[serde(default)]
    pub capes: Vec<Cape>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Skin {
    pub url: String,
    pub state: String,
    pub variant: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Cape {
    pub id: String,
    pub url: String,
    pub state: String,
    pub alias: String,
}

#[derive(Clone, Copy, Debug)]
pub enum CapeChange<'a> {
    Hide,
    Equip(&'a str),
}

#[derive(Debug)]
pub enum AccountError {
    InvalidClientId,
    Browser,
    Loopback,
    Cancelled,
    Timeout,
    OAuthDenied,
    XboxProfile,
    XboxFamily,
    AppNotApproved,
    NoProfile,
    SessionExpired,
    UnownedCape,
    InvalidSkin,
    InvalidTexture,
    Network,
    Unexpected,
    Service(Service, u16),
    SkinAppliedRefreshFailed(Box<Self>),
    SkinAppliedCapeFailed(Box<Self>),
}

#[derive(Clone, Copy, Debug)]
pub enum Service {
    Microsoft,
    Xbox,
    MinecraftSignIn,
    Profile,
    Skin,
    Cape,
    Texture,
}

impl Service {
    fn name(self, russian: bool) -> &'static str {
        match (self, russian) {
            (Self::Microsoft, _) => "Microsoft",
            (Self::Xbox, _) => "Xbox",
            (Self::MinecraftSignIn, false) => "Minecraft sign-in",
            (Self::MinecraftSignIn, true) => "Вход в Minecraft",
            (Self::Profile, false) => "Minecraft profile",
            (Self::Profile, true) => "Профиль Minecraft",
            (Self::Skin, false) => "Skin upload",
            (Self::Skin, true) => "Загрузка скина",
            (Self::Cape, false) => "Cape change",
            (Self::Cape, true) => "Смена плаща",
            (Self::Texture, false) => "Texture download",
            (Self::Texture, true) => "Загрузка текстуры",
        }
    }
}

impl AccountError {
    pub fn message(&self, russian: bool) -> String {
        match (self, russian) {
            (Self::InvalidClientId, false) => "Enter the approved Microsoft Application (client) ID.",
            (Self::InvalidClientId, true) => "Укажите одобренный идентификатор приложения Microsoft (Client ID).",
            (Self::Browser, false) => "Could not open your browser for Microsoft sign-in.",
            (Self::Browser, true) => "Не удалось открыть браузер для входа в Microsoft.",
            (Self::Loopback, false) => "Could not start the local Microsoft sign-in callback.",
            (Self::Loopback, true) => "Не удалось принять ответ от браузера для входа в Microsoft.",
            (Self::Cancelled, false) => "Sign-in cancelled.",
            (Self::Cancelled, true) => "Вход отменён.",
            (Self::Timeout, false) => "Sign-in timed out. Try again.",
            (Self::Timeout, true) => "Время ожидания входа истекло. Попробуйте ещё раз.",
            (Self::OAuthDenied, false) => "Microsoft declined sign-in. Check your account and the app registration.",
            (Self::OAuthDenied, true) => "Microsoft отклонила вход. Проверьте аккаунт и регистрацию приложения.",
            (Self::XboxProfile, false) => "Create an Xbox profile for this Microsoft account, then sign in again.",
            (Self::XboxProfile, true) => "Создайте профиль Xbox для этой учётной записи Microsoft, затем войдите снова.",
            (Self::XboxFamily, false) => "Xbox requires this account to be added to a Microsoft family.",
            (Self::XboxFamily, true) => "Xbox требует добавить эту учётную запись в семейную группу Microsoft.",
            (Self::AppNotApproved, false) => "Minecraft Services rejected this app ID. Use an app ID approved for the Java Edition API.",
            (Self::AppNotApproved, true) => "Minecraft Services отклонила ID приложения. Укажите ID с разрешением на доступ к API Java Edition.",
            (Self::NoProfile, false) => "This account has no Minecraft Java Edition profile. Check your license and launch the game once.",
            (Self::NoProfile, true) => "У этой учётной записи нет профиля Minecraft Java Edition. Проверьте лицензию и запустите игру хотя бы раз.",
            (Self::SessionExpired, false) => "The Minecraft session expired. Sign in again.",
            (Self::SessionExpired, true) => "Сеанс Minecraft истёк. Войдите снова.",
            (Self::UnownedCape, false) => "This cape is unavailable on the signed-in Minecraft account.",
            (Self::UnownedCape, true) => "Этот плащ недоступен в подключённом аккаунте Minecraft.",
            (Self::InvalidSkin, false) => "Choose a valid Minecraft skin PNG (64 × 64 or 64 × 32).",
            (Self::InvalidSkin, true) => "Выберите PNG-скин Minecraft размером 64 × 64 или 64 × 32.",
            (Self::InvalidTexture, false) => "Minecraft returned an unsupported texture.",
            (Self::InvalidTexture, true) => "Minecraft вернул неподдерживаемую текстуру.",
            (Self::Network, false) => "Could not reach the service. Check your connection and refresh your Minecraft profile.",
            (Self::Network, true) => "Сервис недоступен. Проверьте соединение и обновите профиль Minecraft.",
            (Self::Unexpected, false) => "The service returned an unexpected response.",
            (Self::Unexpected, true) => "Сервис вернул неожиданный ответ.",
            (Self::Service(service, status), _) => return format!("{} (HTTP {status}).", service.name(russian)),
            (Self::SkinAppliedRefreshFailed(reason), false) => return format!("The skin was applied. Could not refresh the account. {}", reason.message(false)),
            (Self::SkinAppliedRefreshFailed(reason), true) => return format!("Скин применён. Обновить профиль не удалось. {}", reason.message(true)),
            (Self::SkinAppliedCapeFailed(reason), false) => return format!("The skin was applied. The cape could not be changed. {}", reason.message(false)),
            (Self::SkinAppliedCapeFailed(reason), true) => return format!("Скин применён. Сменить плащ не удалось. {}", reason.message(true)),
        }.to_owned()
    }
}

// Tokens live only in the signed-in session and are never stored in presets.
pub struct Account {
    client: Client,
    access_token: String,
}

impl Account {
    pub fn sign_in(
        client_id: &str,
        cancel: &AtomicBool,
        russian: bool,
    ) -> Result<(Self, Profile), AccountError> {
        let client_id = client_id.trim();
        if !valid_client_id(client_id) {
            return Err(AccountError::InvalidClientId);
        }
        check_cancel(cancel)?;

        let client = Client::builder()
            .user_agent(concat!("SkinPresets/", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| AccountError::Network)?;

        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| AccountError::Loopback)?;
        listener
            .set_nonblocking(true)
            .map_err(|_| AccountError::Loopback)?;
        let port = listener
            .local_addr()
            .map_err(|_| AccountError::Loopback)?
            .port();
        let redirect_uri = format!("http://localhost:{port}");
        let state = random_oauth_value()?;
        let verifier = random_oauth_value()?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let authorize_url = Url::parse_with_params(
            AUTHORIZE_URL,
            [
                ("client_id", client_id),
                ("response_type", "code"),
                ("response_mode", "query"),
                ("redirect_uri", redirect_uri.as_str()),
                ("scope", SIGN_IN_SCOPE),
                ("state", state.as_str()),
                ("code_challenge", challenge.as_str()),
                ("code_challenge_method", "S256"),
                ("prompt", "select_account"),
                ("ui_locales", if russian { "ru" } else { "en" }),
            ],
        )
        .map_err(|_| AccountError::Unexpected)?;

        webbrowser::open(authorize_url.as_str()).map_err(|_| AccountError::Browser)?;
        let code = wait_for_code(&listener, &state, cancel, russian)?;
        drop(listener);
        check_cancel(cancel)?;

        let microsoft: AccessToken = decode(send(
            client.post(TOKEN_URL).form(&[
                ("client_id", client_id),
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", redirect_uri.as_str()),
                ("scope", SIGN_IN_SCOPE),
                ("code_verifier", verifier.as_str()),
            ]),
            Service::Microsoft,
        )?)?;
        check_cancel(cancel)?;

        let xbox_user: XboxAuth = decode(send(
            client
                .post(XBOX_USER_URL)
                .header("x-xbl-contract-version", "1")
                .json(&json!({
                    "Properties": {
                        "AuthMethod": "RPS",
                        "SiteName": "user.auth.xboxlive.com",
                        "RpsTicket": format!("d={}", microsoft.access_token),
                    },
                    "RelyingParty": "http://auth.xboxlive.com",
                    "TokenType": "JWT",
                })),
            Service::Xbox,
        )?)?;
        check_cancel(cancel)?;

        let xsts: XboxAuthWithClaims = decode(send(
            client
                .post(XBOX_XSTS_URL)
                .header("x-xbl-contract-version", "1")
                .json(&json!({
                    "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbox_user.token] },
                    "RelyingParty": "rp://api.minecraftservices.com/",
                    "TokenType": "JWT",
                })),
            Service::Xbox,
        )?)?;
        let user_hash = &xsts
            .display_claims
            .xui
            .first()
            .ok_or(AccountError::Unexpected)?
            .uhs;
        check_cancel(cancel)?;

        let minecraft: AccessToken = decode(send(
            client
                .post(MINECRAFT_LOGIN_URL)
                .json(&json!({ "identityToken": format!("XBL3.0 x={user_hash};{}", xsts.token) })),
            Service::MinecraftSignIn,
        )?)?;
        let account = Self {
            client,
            access_token: minecraft.access_token,
        };
        check_cancel(cancel)?;
        let profile = account.profile()?;
        check_cancel(cancel)?;
        Ok((account, profile))
    }

    pub fn profile(&self) -> Result<Profile, AccountError> {
        decode(send(
            self.authorized(Method::GET, MINECRAFT_PROFILE_URL),
            Service::Profile,
        )?)
    }

    pub fn set_cape(&self, cape_id: Option<&str>) -> Result<Profile, AccountError> {
        let mut profile = self.profile()?;
        let change = cape_id.map_or(CapeChange::Hide, CapeChange::Equip);
        self.change_cape(&mut profile, change)?;
        Ok(profile)
    }

    pub fn apply_preset(
        &self,
        png: Vec<u8>,
        slim: bool,
        cape: CapeChange<'_>,
    ) -> Result<Profile, AccountError> {
        if matches!(cape, CapeChange::Equip(_)) {
            // Reject an unavailable cape before uploading the skin.
            owned_cape_id(&self.profile()?, cape)?;
        }
        let response = self.send_skin(png, slim)?;
        let mut profile = decode(response)
            .or_else(|_| self.profile())
            .map_err(|reason| AccountError::SkinAppliedRefreshFailed(Box::new(reason)))?;
        self.change_cape(&mut profile, cape)
            .map_err(|reason| AccountError::SkinAppliedCapeFailed(Box::new(reason)))?;
        Ok(profile)
    }

    pub fn texture(&self, url: &str) -> Result<Vec<u8>, AccountError> {
        let url = texture_url(url)?;
        let response = send(self.client.get(url), Service::Texture)?;
        let mut png = Vec::new();
        response
            .take(MAX_TEXTURE_BYTES + 1)
            .read_to_end(&mut png)
            .map_err(|_| AccountError::Network)?;
        if png.len() as u64 > MAX_TEXTURE_BYTES || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(AccountError::InvalidTexture);
        }
        Ok(png)
    }

    fn authorized(&self, method: Method, url: &str) -> RequestBuilder {
        self.client
            .request(method, url)
            .bearer_auth(&self.access_token)
    }

    fn send_skin(&self, png: Vec<u8>, slim: bool) -> Result<Response, AccountError> {
        if !valid_skin_header(&png) {
            return Err(AccountError::InvalidSkin);
        }
        let texture = multipart::Part::bytes(png)
            .file_name("skin.png")
            .mime_str("image/png")
            .map_err(|_| AccountError::Unexpected)?;
        let form = multipart::Form::new()
            .text("variant", if slim { "slim" } else { "classic" })
            .part("file", texture);
        send(
            self.authorized(Method::POST, SKIN_UPLOAD_URL)
                .multipart(form),
            Service::Skin,
        )
    }

    fn change_cape(&self, profile: &mut Profile, cape: CapeChange<'_>) -> Result<(), AccountError> {
        let desired = owned_cape_id(profile, cape)?.map(str::to_owned);
        let active = profile
            .capes
            .iter()
            .find(|cape| cape.state.eq_ignore_ascii_case("active"));
        if desired.as_deref() == active.map(|cape| cape.id.as_str()) {
            return Ok(());
        }

        let request = match &desired {
            Some(id) => self
                .authorized(Method::PUT, CAPE_URL)
                .json(&json!({ "capeId": id })),
            None => self.authorized(Method::DELETE, CAPE_URL),
        };
        send(request, Service::Cape)?;
        for cape in &mut profile.capes {
            cape.state = if desired.as_deref() == Some(cape.id.as_str()) {
                "ACTIVE"
            } else {
                "INACTIVE"
            }
            .into();
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct AccessToken {
    access_token: String,
}

#[derive(Deserialize)]
struct XboxAuth {
    #[serde(rename = "Token")]
    token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XboxAuthWithClaims {
    token: String,
    display_claims: DisplayClaims,
}

#[derive(Deserialize)]
struct DisplayClaims {
    xui: Vec<XboxUser>,
}

#[derive(Deserialize)]
struct XboxUser {
    uhs: String,
}

#[derive(Deserialize)]
struct XboxError {
    #[serde(rename = "XErr")]
    error: u64,
}

fn valid_client_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, byte)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn random_oauth_value() -> Result<String, AccountError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| AccountError::Unexpected)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), AccountError> {
    if cancel.load(Ordering::Relaxed) {
        Err(AccountError::Cancelled)
    } else {
        Ok(())
    }
}

fn wait_for_code(
    listener: &TcpListener,
    expected_state: &str,
    cancel: &AtomicBool,
    russian: bool,
) -> Result<String, AccountError> {
    let end = Instant::now() + Duration::from_secs(180);
    loop {
        check_cancel(cancel)?;
        if Instant::now() >= end {
            return Err(AccountError::Timeout);
        }

        match listener.accept() {
            Ok((mut stream, _)) => {
                let result = read_callback(&mut stream, expected_state);
                let body = match (&result, russian) {
                    (Some(Ok(_)), false) => "Return to Skin Presets to finish signing in.",
                    (Some(Ok(_)), true) => "Вернитесь в Skin Presets, чтобы завершить вход.",
                    (Some(Err(_)), false) => "Sign-in was declined. Return to Skin Presets.",
                    (Some(Err(_)), true) => "Вход отклонён. Вернитесь в Skin Presets.",
                    (None, false) => "This request does not match the current sign-in.",
                    (None, true) => "Этот запрос не относится к текущему входу.",
                };
                let status = if result.is_some() {
                    "200 OK"
                } else {
                    "400 Bad Request"
                };
                let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                if let Some(result) = result {
                    return result;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(60))
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(AccountError::Loopback),
        }
    }
}

fn read_callback(
    stream: &mut TcpStream,
    expected_state: &str,
) -> Option<Result<String, AccountError>> {
    stream
        .set_read_timeout(Some(Duration::from_millis(600)))
        .ok()?;
    let mut request = Vec::new();
    let mut buffer = [0; 1024];
    let deadline = Instant::now() + Duration::from_secs(2);
    while request.len() < 16 * 1024 && Instant::now() < deadline {
        let count = stream.read(&mut buffer).ok()?;
        if count == 0 {
            return None;
        }
        request.extend_from_slice(&buffer[..count]);
        // Read the complete header so closing the socket doesn't discard the response.
        if request.windows(4).any(|bytes| bytes == b"\r\n\r\n") {
            let line_end = request.iter().position(|byte| *byte == b'\n')?;
            return parse_callback(
                std::str::from_utf8(&request[..line_end]).ok()?,
                expected_state,
            );
        }
    }
    None
}

fn parse_callback(line: &str, expected_state: &str) -> Option<Result<String, AccountError>> {
    let mut request = line.split_whitespace();
    if request.next()? != "GET" {
        return None;
    }
    let target = request.next()?.strip_prefix("/?")?;
    let url = Url::parse(&format!("http://localhost/?{target}")).ok()?;
    let mut state = None;
    let mut code = None;
    let mut error = None;
    for (key, value) in url.query_pairs() {
        let field = match key.as_ref() {
            "state" => &mut state,
            "code" => &mut code,
            "error" => &mut error,
            _ => continue,
        };
        if field.replace(value).is_some() {
            return None;
        }
    }
    if state.as_deref() != Some(expected_state) {
        return None;
    }
    match (code, error) {
        (Some(code), None) if !code.is_empty() => Some(Ok(code.into_owned())),
        (None, Some(_)) => Some(Err(AccountError::OAuthDenied)),
        _ => None,
    }
}

fn decode<T: DeserializeOwned>(response: Response) -> Result<T, AccountError> {
    response.json().map_err(|_| AccountError::Unexpected)
}

fn send(request: RequestBuilder, service: Service) -> Result<Response, AccountError> {
    let response = request.send().map_err(|_| AccountError::Network)?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let detail = match (service, status) {
        (Service::Microsoft, StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED) => {
            AccountError::OAuthDenied
        }
        (Service::Xbox, StatusCode::UNAUTHORIZED) => {
            match response.json::<XboxError>().map(|value| value.error) {
                Ok(2148916233) => AccountError::XboxProfile,
                Ok(2148916238) => AccountError::XboxFamily,
                _ => AccountError::Service(service, status.as_u16()),
            }
        }
        (Service::MinecraftSignIn, StatusCode::FORBIDDEN) => AccountError::AppNotApproved,
        (Service::Profile, StatusCode::NOT_FOUND) => AccountError::NoProfile,
        (Service::Profile | Service::Skin | Service::Cape, StatusCode::UNAUTHORIZED) => {
            AccountError::SessionExpired
        }
        _ => AccountError::Service(service, status.as_u16()),
    };
    Err(detail)
}

fn valid_skin_header(png: &[u8]) -> bool {
    // Check the PNG signature and IHDR width/height before sending the file.
    png.len() as u64 <= MAX_TEXTURE_BYTES
        && png.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x40")
        && matches!(
            png.get(20..24),
            Some(b"\x00\x00\x00\x20" | b"\x00\x00\x00\x40")
        )
}

fn owned_cape_id<'a>(
    profile: &'a Profile,
    change: CapeChange<'_>,
) -> Result<Option<&'a str>, AccountError> {
    match change {
        CapeChange::Hide => Ok(None),
        CapeChange::Equip(id) => profile
            .capes
            .iter()
            .find(|cape| cape.id.eq_ignore_ascii_case(id))
            .map(|cape| Some(cape.id.as_str()))
            .ok_or(AccountError::UnownedCape),
    }
}

fn texture_url(input: &str) -> Result<Url, AccountError> {
    let mut url = Url::parse(input).map_err(|_| AccountError::InvalidTexture)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str() != Some("textures.minecraft.net")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AccountError::InvalidTexture);
    }
    let hash = url
        .path()
        .strip_prefix("/texture/")
        .ok_or(AccountError::InvalidTexture)?;
    if hash.is_empty() || hash.len() > 128 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(AccountError::InvalidTexture);
    }
    url.set_scheme("https")
        .map_err(|_| AccountError::InvalidTexture)?;
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_accepts_only_the_matching_authorization_request() {
        let result = parse_callback("GET /?code=abc%2Bdef&state=expected HTTP/1.1", "expected");
        assert_eq!(result.unwrap().unwrap(), "abc+def");
        assert!(parse_callback("GET /?code=abc&state=wrong HTTP/1.1", "expected").is_none());
        assert!(
            parse_callback(
                "GET /?code=abc&state=expected&state=expected HTTP/1.1",
                "expected"
            )
            .is_none()
        );
        assert!(matches!(
            parse_callback(
                "GET /?error=access_denied&state=expected HTTP/1.1",
                "expected"
            ),
            Some(Err(AccountError::OAuthDenied))
        ));
    }

    #[test]
    fn texture_download_only_accepts_official_textures_and_uses_https() {
        let official = texture_url("http://textures.minecraft.net/texture/abc123").unwrap();
        assert_eq!(
            official.as_str(),
            "https://textures.minecraft.net/texture/abc123"
        );
        assert!(texture_url("https://textures.minecraft.net.example.com/texture/abc123").is_err());
        assert!(texture_url("https://example.com@textures.minecraft.net/texture/abc123").is_err());
        assert!(texture_url("https://textures.minecraft.net/texture/not-a-hash").is_err());
    }

    #[test]
    fn owned_capes_are_validated_before_changes() {
        let profile: Profile = serde_json::from_str(r#"{"id":"1","name":"Test","capes":[{"id":"A","url":"","state":"ACTIVE","alias":"Cape"}]}"#).unwrap();
        assert_eq!(
            owned_cape_id(&profile, CapeChange::Equip("a")).unwrap(),
            Some("A")
        );
        assert!(matches!(
            owned_cape_id(&profile, CapeChange::Equip("missing")),
            Err(AccountError::UnownedCape)
        ));
        assert_eq!(owned_cape_id(&profile, CapeChange::Hide).unwrap(), None);
    }
}
