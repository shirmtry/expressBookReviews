# Bookshop API

Start the in-memory bookshop with `cargo run --locked` from the repository root. Open `http://localhost:5000/` for the ten-book catalog. The original `npm start` command in `final_project/` also launches the Rust server when Cargo is installed.

## Routes

| Method | Path | Response or input |
| --- | --- | --- |
| GET | / | Books keyed by ISBN |
| GET | /isbn/{isbn} | One book |
| GET | /author/{author} | Exact author match |
| GET | /title/{title} | Exact title match |
| GET | /review/{isbn} | Review text by username |
| POST | /register | JSON username and password |
| POST | /customer/login | Same JSON, sets a one-hour HTTP-only cookie |
| PUT | /customer/auth/review/{isbn}?review=... | Add or replace the signed-in reader's review |
| DELETE | /customer/auth/review/{isbn} | Remove that reader's review |

URL-encode titles, authors and reviews. Use a cookie-aware HTTP client for the last two routes. Rust clients can use `bookshop::client::Bookshop` for the four async lookup methods. Each lookup returns a typed result and reports HTTP errors.

## Runtime

`HOST` defaults to `0.0.0.0` and `PORT` to 5000. Use `HOST=127.0.0.1` for local-only access. Use HTTPS with `COOKIE_SECURE=1` behind a TLS proxy. Passwords are hashed using Argon2. The server creates a signing key on startup. Users, reviews and sign-ins last only for the current process, as in the exercise. The cookie format changed, so sign in again when switching implementations.

## Verification

    cargo test --locked
    cargo clippy --locked --all-targets -- -D warnings

Tests run on loopback with ephemeral ports. They cover all ten books, exact and accented lookups, missing records, concurrent registration, invalid and expired logins, review isolation, editing and deletion.
