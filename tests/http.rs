use bookshop::client::Bookshop;
use reqwest::{
    header::{COOKIE, SET_COOKIE},
    Client,
};
use serde_json::{json, Value};
async fn start() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, bookshop::app()).await.unwrap() });
    format!("http://{addr}")
}
#[tokio::test]
async fn catalog_searches() {
    let base = start().await;
    let c = Bookshop::new(base.parse().unwrap()).unwrap();
    let all = c.get_all_books().await.unwrap();
    assert_eq!(all.len(), 10);
    assert!(all
        .keys()
        .map(String::as_str)
        .eq(["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]));
    for (isbn, b) in &all {
        assert_eq!(c.get_book_by_isbn(isbn).await.unwrap(), *b);
        assert_eq!(c.get_books_by_title(&b.title).await.unwrap()[isbn], *b);
        assert_eq!(c.get_books_by_author(&b.author).await.unwrap()[isbn], *b);
    }
    assert_eq!(c.get_books_by_author("Unknown").await.unwrap().len(), 4);
    assert_eq!(
        c.get_book_by_isbn("987")
            .await
            .unwrap_err()
            .status()
            .unwrap(),
        404
    );
    assert_eq!(
        c.get_books_by_title("missing")
            .await
            .unwrap_err()
            .status()
            .unwrap(),
        404
    );
    assert_eq!(
        c.get_books_by_author("missing")
            .await
            .unwrap_err()
            .status()
            .unwrap(),
        404
    );
}
async fn login(base: &str, name: &str) -> String {
    let http = Client::new();
    let input = json!({"username":name,"password":"sample test phrase"});
    assert_eq!(
        http.post(format!("{base}/register"))
            .json(&input)
            .send()
            .await
            .unwrap()
            .status(),
        201
    );
    assert_eq!(
        http.post(format!("{base}/register"))
            .json(&input)
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    let r = http
        .post(format!("{base}/customer/login"))
        .json(&input)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let header = r.headers()[SET_COOKIE].to_str().unwrap();
    assert!(header.contains("HttpOnly"));
    header.split(';').next().unwrap().to_owned()
}
#[tokio::test]
async fn separate_reviews_and_errors() {
    let base = start().await;
    let http = Client::new();
    let route = format!("{base}/customer/auth/review/1");
    assert_eq!(http.put(&route).send().await.unwrap().status(), 403);
    for path in ["register", "customer/login"] {
        assert_eq!(
            http.post(format!("{base}/{path}"))
                .json(&json!({}))
                .send()
                .await
                .unwrap()
                .status(),
            400
        );
    }
    let a = login(&base, "Anna").await;
    let b = login(&base, "Ben").await;
    assert_eq!(
        http.post(format!("{base}/customer/login"))
            .json(&json!({"username":"Ben","password":"wrong"}))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        http.put(&route)
            .header(COOKIE, &a)
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    for (cookie, text, action) in [
        (&a, "Good", "added"),
        (&b, "Yêu thích & hay", "added"),
        (&a, "Great", "updated"),
    ] {
        let r = http
            .put(&route)
            .header(COOKIE, cookie)
            .query(&[("review", text)])
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(
            r.json::<Value>().await.unwrap(),
            json!({"message":format!("Review {action} successfully")})
        );
    }
    for status in [200u16, 404] {
        assert_eq!(
            http.delete(&route)
                .header(COOKIE, &a)
                .send()
                .await
                .unwrap()
                .status(),
            status
        );
    }
    let r = http
        .get(format!("{base}/review/1"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(r, json!({"Ben":"Yêu thích & hay"}));
}
#[tokio::test]
async fn registration_is_atomic() {
    let url = format!("{}/register", start().await);
    let c = Client::new();
    let send = || {
        c.post(&url)
            .json(&json!({"username":"one","password":"example"}))
            .send()
    };
    let (a, b) = tokio::join!(send(), send());
    let mut codes = [a.unwrap().status().as_u16(), b.unwrap().status().as_u16()];
    codes.sort();
    assert_eq!(codes, [201, 409]);
}
