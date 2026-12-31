//! Typed equivalents of the four catalog lookup helpers.
use super::{Book, Catalog};
use reqwest::{Client, Error, Url};
use serde::de::DeserializeOwned;

pub struct Bookshop {
    server: Url,
    http: Client,
}
impl Bookshop {
    /// Pass the HTTP(S) origin of the bookstore, e.g. http://localhost:5000/.
    pub fn new(server: Url) -> Result<Self, &'static str> {
        if !matches!(server.scheme(), "http" | "https") {
            return Err("HTTP(S) URL required");
        }
        Ok(Self {
            server,
            http: Client::new(),
        })
    }
    async fn get<T: DeserializeOwned>(&self, path: &[&str]) -> Result<T, Error> {
        let mut url = self.server.clone();
        url.path_segments_mut()
            .expect("HTTP URL")
            .clear()
            .extend(path);
        self.http
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
    }
    pub async fn get_all_books(&self) -> Result<Catalog, Error> {
        self.get(&[]).await
    }
    pub async fn get_book_by_isbn(&self, isbn: &str) -> Result<Book, Error> {
        self.get(&["isbn", isbn]).await
    }
    pub async fn get_books_by_author(&self, author: &str) -> Result<Catalog, Error> {
        self.get(&["author", author]).await
    }
    pub async fn get_books_by_title(&self, title: &str) -> Result<Catalog, Error> {
        self.get(&["title", title]).await
    }
}
