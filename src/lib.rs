//! In-memory catalog, review API and asynchronous client.
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use tokio::sync::RwLock;
mod auth;
pub mod client;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Book {
    pub author: String,
    pub title: String,
    pub reviews: IndexMap<String, String>,
}
pub type Catalog = IndexMap<String, Book>;
#[derive(Clone)]
struct Store {
    books: Arc<RwLock<Catalog>>,
    accounts: auth::Accounts,
}
fn message(status: StatusCode, text: &str) -> Response {
    (status, Json(json!({"message":text}))).into_response()
}
fn missing() -> Response {
    message(StatusCode::NOT_FOUND, "Book not found")
}
async fn list(State(store): State<Store>) -> Json<Catalog> {
    Json(store.books.read().await.clone())
}
async fn by_isbn(State(store): State<Store>, Path(id): Path<String>) -> Response {
    match store.books.read().await.get(&id) {
        Some(book) => Json(book).into_response(),
        None => missing(),
    }
}
async fn search(store: Store, query: String, field: &str) -> Response {
    let matches: Catalog = store
        .books
        .read()
        .await
        .iter()
        .filter(|(_, b)| {
            if field == "author" {
                b.author == query
            } else {
                b.title == query
            }
        })
        .map(|(id, b)| (id.clone(), b.clone()))
        .collect();
    if matches.is_empty() {
        message(
            StatusCode::NOT_FOUND,
            &format!("No books found for {field}"),
        )
    } else {
        Json(matches).into_response()
    }
}
async fn author(State(store): State<Store>, Path(name): Path<String>) -> Response {
    search(store, name, "author").await
}
async fn title(State(store): State<Store>, Path(name): Path<String>) -> Response {
    search(store, name, "title").await
}
async fn reviews(State(store): State<Store>, Path(id): Path<String>) -> Response {
    match store.books.read().await.get(&id) {
        Some(book) => Json(&book.reviews).into_response(),
        None => missing(),
    }
}
#[derive(Deserialize)]
struct Text {
    review: Option<String>,
}
async fn save_review(
    State(store): State<Store>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(input): Query<Text>,
) -> Response {
    let user = match store.accounts.user(&headers) {
        Ok(u) => u,
        Err(msg) => return message(StatusCode::FORBIDDEN, msg),
    };
    let mut catalog = store.books.write().await;
    let Some(book) = catalog.get_mut(&id) else {
        return missing();
    };
    let Some(text) = input.review.filter(|s| !s.is_empty()) else {
        return message(
            StatusCode::BAD_REQUEST,
            "Review is required as a query parameter",
        );
    };
    let update = book.reviews.insert(user, text).is_some();
    message(
        StatusCode::OK,
        if update {
            "Review updated successfully"
        } else {
            "Review added successfully"
        },
    )
}
async fn delete_review(
    State(store): State<Store>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let user = match store.accounts.user(&headers) {
        Ok(u) => u,
        Err(msg) => return message(StatusCode::FORBIDDEN, msg),
    };
    let mut catalog = store.books.write().await;
    let Some(book) = catalog.get_mut(&id) else {
        return missing();
    };
    if book.reviews.shift_remove(&user).is_some() {
        message(StatusCode::OK, "Review deleted successfully")
    } else {
        message(StatusCode::NOT_FOUND, "Review not found for this user")
    }
}
pub fn app() -> Router {
    let store = Store {
        books: Arc::new(RwLock::new(
            serde_json::from_str(include_str!("books.json")).expect("checked catalog"),
        )),
        accounts: auth::Accounts::new(),
    };
    Router::new()
        .route("/", get(list))
        .route("/isbn/{isbn}", get(by_isbn))
        .route("/author/{author}", get(author))
        .route("/title/{title}", get(title))
        .route("/review/{isbn}", get(reviews))
        .route("/register", post(auth::register))
        .route("/customer/login", post(auth::login))
        .route(
            "/customer/auth/review/{isbn}",
            put(save_review).delete(delete_review),
        )
        .with_state(store)
}
