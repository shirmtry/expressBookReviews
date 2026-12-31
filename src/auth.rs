//! Password hashing runs on the blocking pool, outside the account map's lock.
use super::*;
use argon2::{
    password_hash::{rand_core::OsRng, SaltString},
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use rand_core::RngCore;
use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
pub(super) struct Accounts {
    hashes: Arc<RwLock<HashMap<String, String>>>,
    key: Arc<[u8; 32]>,
    jobs: Arc<tokio::sync::Semaphore>,
}
#[derive(Serialize, Deserialize)]
struct Claims {
    username: String,
    exp: u64,
}
impl Accounts {
    pub(super) fn new() -> Self {
        let mut key = [0; 32];
        OsRng.fill_bytes(&mut key);
        Self {
            hashes: Default::default(),
            key: Arc::new(key),
            jobs: Arc::new(tokio::sync::Semaphore::new(4)),
        }
    }
    fn issue(&self, username: String, exp: u64) -> Result<String, jsonwebtoken::errors::Error> {
        encode(
            &Header::default(),
            &Claims { username, exp },
            &EncodingKey::from_secret(self.key.as_ref()),
        )
    }
    pub(super) fn user(&self, headers: &HeaderMap) -> Result<String, &'static str> {
        let token = headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|h| h.to_str().ok())
            .flat_map(|s| s.split(';'))
            .find_map(|kv| kv.trim().strip_prefix("connect.sid="))
            .ok_or("User not logged in")?;
        let mut rules = Validation::new(Algorithm::HS256);
        rules.leeway = 0;
        decode::<Claims>(token, &DecodingKey::from_secret(self.key.as_ref()), &rules)
            .map(|data| data.claims.username)
            .map_err(|_| "User not authenticated")
    }
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Login {
    username: String,
    password: String,
}
fn credentials(
    input: Result<Json<Login>, axum::extract::rejection::JsonRejection>,
) -> Option<Login> {
    input
        .ok()
        .map(|v| v.0)
        .filter(|v| !v.username.is_empty() && !v.password.is_empty())
}
fn bad_input() -> Response {
    message(
        StatusCode::BAD_REQUEST,
        "Username and password are required",
    )
}
fn duplicate() -> Response {
    message(StatusCode::CONFLICT, "User already exists!")
}
fn denied() -> Response {
    message(
        StatusCode::UNAUTHORIZED,
        "Invalid login. Check username and password",
    )
}
fn unavailable() -> Response {
    message(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Unable to complete request",
    )
}
pub(super) async fn register(
    State(store): State<Store>,
    input: Result<Json<Login>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let Some(Login { username, password }) = credentials(input) else {
        return bad_input();
    };
    let accounts = store.accounts;
    if accounts.hashes.read().await.contains_key(&username) {
        return duplicate();
    }
    let Ok(permit) = accounts.jobs.acquire_owned().await else {
        return unavailable();
    };
    let Ok(Ok(hash)) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        Argon2::default()
            .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
            .map(|hash| hash.to_string())
    })
    .await
    else {
        return unavailable();
    };
    let mut users = accounts.hashes.write().await;
    match users.entry(username) {
        std::collections::hash_map::Entry::Occupied(_) => duplicate(),
        std::collections::hash_map::Entry::Vacant(user) => {
            user.insert(hash);
            message(
                StatusCode::CREATED,
                "User successfully registered. Now you can login",
            )
        }
    }
}
pub(super) async fn login(
    State(store): State<Store>,
    input: Result<Json<Login>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let Some(Login { username, password }) = credentials(input) else {
        return bad_input();
    };
    let accounts = store.accounts;
    let Some(hash) = accounts.hashes.read().await.get(&username).cloned() else {
        return denied();
    };
    let Ok(permit) = accounts.jobs.clone().acquire_owned().await else {
        return unavailable();
    };
    let Ok(true) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        PasswordHash::new(&hash).is_ok_and(|h| {
            Argon2::default()
                .verify_password(password.as_bytes(), &h)
                .is_ok()
        })
    })
    .await
    else {
        return denied();
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let Ok(token) = accounts.issue(username, now + 3600) else {
        return unavailable();
    };
    let mut response = message(StatusCode::OK, "User successfully logged in");
    let secure = if std::env::var("COOKIE_SECURE").as_deref() == Ok("1") {
        "; Secure"
    } else {
        ""
    };
    let cookie =
        format!("connect.sid={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age=3600{secure}");
    response
        .headers_mut()
        .insert(header::SET_COOKIE, cookie.parse().expect("JWT is ASCII"));
    response
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expired_login_is_rejected() {
        let a = Accounts::new();
        let mut h = HeaderMap::new();
        let token = a.issue("user".into(), 1).unwrap();
        h.insert(
            header::COOKIE,
            format!("connect.sid={token}").parse().unwrap(),
        );
        assert_eq!(a.user(&h), Err("User not authenticated"));
    }
}
