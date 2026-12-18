//! Release gate for the generated client, against a stub server on a local port.

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::Duration,
};

use socialapi::*;

struct Request {
    /// Method and path, as in `GET /v1/brands`.
    route: String,
    authorization: Option<String>,
    content_type: String,
    body: Vec<u8>,
}

struct Stub {
    url: String,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl Stub {
    /// Answers every request with this status and JSON body.
    fn new(status: u16, body: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut reader = BufReader::new(stream.unwrap());
                let request = read_request(&mut reader);
                seen.lock().unwrap().push(request);
                let length = body.len();
                let response = format!(
                    "HTTP/1.1 {status} Stub\r\ncontent-type: application/json\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{body}"
                );
                reader.get_mut().write_all(response.as_bytes()).unwrap();
            }
        });
        Self { url, requests }
    }

    fn client(&self) -> HttpClient {
        client("sapi_key_test").unwrap().with_base_url(&self.url)
    }

    /// The one request the stub received.
    fn request(&self) -> Request {
        let mut requests = self.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        requests.remove(0)
    }
}

fn read_request(reader: &mut impl BufRead) -> Request {
    let mut lines = reader.by_ref().lines().map(Result::unwrap);
    let route = lines.next().unwrap().replace(" HTTP/1.1", "");
    let headers: Vec<(String, String)> = lines
        .take_while(|line| !line.is_empty())
        .map(|line| {
            let (name, value) = line.split_once(':').unwrap();
            (name.to_ascii_lowercase(), value.trim().to_owned())
        })
        .collect();
    let header = |name| {
        let found = headers.iter().find(|(n, _)| n == name);
        found.map(|(_, value)| value.clone())
    };
    let length = header("content-length").map_or(0, |value| value.parse().unwrap());
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    Request {
        route,
        authorization: header("authorization"),
        content_type: header("content-type").unwrap_or_default(),
        body,
    }
}

const POST: &str = r#"{"id":"p_1","status":"published","text":"hi","hidden":false,"retry_count":0,"queue_id":null,
    "created_at":"2026-03-14T09:00:00Z","updated_at":"2026-03-14T09:00:00Z"}"#;

#[tokio::test]
async fn sends_the_key_to_the_path_under_the_base_url() {
    let stub = Stub::new(200, POST);
    stub.client().get_post("p_1").await.unwrap();
    let request = stub.request();
    assert_eq!(request.route, "GET /v1/posts/p_1");
    assert_eq!(
        request.authorization.as_deref(),
        Some("Bearer sapi_key_test")
    );
}

#[tokio::test]
async fn path_parameters_are_encoded() {
    let stub = Stub::new(200, POST);
    stub.client().get_post("a/b c").await.unwrap();
    assert_eq!(stub.request().route, "GET /v1/posts/a%2Fb%20c");
}

#[tokio::test]
async fn the_default_base_url_is_the_api() {
    // The stub is a proxy that refuses the tunnel: nothing leaves this machine.
    let stub = Stub::new(502, "");
    let proxy = reqwest::Proxy::all(&stub.url).unwrap();
    let http = reqwest::Client::builder().proxy(proxy).build().unwrap();
    let error = HttpClient::with_client(http)
        .list_brands()
        .await
        .unwrap_err();
    assert!(format!("{error:?}").contains("https://api.social-api.ai/v1/brands"));
    assert_eq!(stub.request().route, "CONNECT api.social-api.ai:443");
}

#[tokio::test]
async fn unknown_enum_value_unknown_field_and_null_decode() {
    let stub = Stub::new(
        200,
        r#"{"id":"p_1","status":"status_from_the_future","text":null,"hidden":false,"retry_count":0,"queue_id":null,
        "created_at":"2026-03-14T09:00:00Z","updated_at":"2026-03-14T09:00:00Z","field_from_the_future":{"a":1},
        "targets":[{"platform":"platform_from_the_future","status":"published"}]}"#,
    );
    let post = stub.client().get_post("p_1").await.unwrap();
    assert_eq!(post.id, "p_1");
    assert_eq!(post.text, None);
    assert_eq!(
        post.status,
        PostStatus::Custom("status_from_the_future".into())
    );
    let target = &post.targets.unwrap()[0];
    assert_eq!(target.platform.as_str(), "platform_from_the_future");
}

#[tokio::test]
async fn an_error_keeps_its_status_and_body() {
    // The spec lists 404 for this call, and no 500.
    for (status, body, code) in [
        (
            404,
            r#"{"error":{"code":"post.not_found","message":"Post not found"},"request_id":"req_1"}"#,
            "post.not_found",
        ),
        (
            500,
            r#"{"error":{"code":"internal","message":"Oops"},"request_id":"req_2"}"#,
            "internal",
        ),
    ] {
        let error = Stub::new(status, body)
            .client()
            .get_post("p_1")
            .await
            .unwrap_err();
        let api = error.api().unwrap();
        assert_eq!((api.status, api.body.as_str()), (status, body));
        let Some(GetPostApiError::Default(typed)) = &api.typed else {
            panic!("{api:?}")
        };
        assert_eq!(typed.error.code, code);
    }
}

#[tokio::test]
async fn an_error_that_is_not_json_keeps_its_status_and_body() {
    let error = Stub::new(502, "<h1>Bad Gateway</h1>")
        .client()
        .get_post("p_1")
        .await
        .unwrap_err();
    let api = error.api().unwrap();
    assert_eq!(
        (api.status, api.body.as_str()),
        (502, "<h1>Bad Gateway</h1>")
    );
}

#[tokio::test]
async fn an_update_with_only_text_sends_only_text() {
    let stub = Stub::new(200, POST);
    let mut update = UpdatePostRequest::default();
    update.text = Some("new text".into());
    stub.client().update_post("p_1", update).await.unwrap();
    let request = stub.request();
    assert_eq!(request.route, "PATCH /v1/posts/p_1");
    assert_eq!(
        String::from_utf8(request.body).unwrap(),
        r#"{"text":"new text"}"#
    );
}

#[tokio::test]
async fn queue_id_can_be_sent_as_null() {
    let stub = Stub::new(200, POST);
    let mut update = UpdatePostRequest::default();
    update.queue_id = Some(None);
    stub.client().update_post("p_1", update).await.unwrap();
    assert_eq!(
        String::from_utf8(stub.request().body).unwrap(),
        r#"{"queue_id":null}"#
    );
}

#[tokio::test]
async fn connect_account_answers_202_with_an_auth_url() {
    let stub = Stub::new(
        202,
        r#"{"auth_url":"https://example.test/oauth","message":"Redirect the user","state":"s1"}"#,
    );
    let result = stub
        .client()
        .connect_account(ConnectRequest::new(Platform::Instagram))
        .await
        .unwrap();
    let ConnectAccountResult::ConnectOAuthResponse(oauth) = result else {
        panic!("{result:?}")
    };
    assert_eq!(oauth.auth_url, "https://example.test/oauth");
}

#[tokio::test]
async fn connect_account_answers_201_with_the_account() {
    let stub = Stub::new(
        201,
        r#"{"account_id":"acc1","brand_id":"b1","display_name":"Acme","platform":"bluesky","username":"acme"}"#,
    );
    let result = stub
        .client()
        .connect_account(ConnectRequest::new(Platform::Bluesky))
        .await
        .unwrap();
    let ConnectAccountResult::ConnectAccountResponse(account) = result else {
        panic!("{result:?}")
    };
    assert_eq!(account.account_id, "acc1");
}

#[tokio::test]
async fn an_integer_above_2_31_decodes() {
    let stub = Stub::new(
        200,
        r#"{"count":1,"limit_bytes":5368709120,"used_bytes":3000000000}"#,
    );
    let storage = stub.client().get_media_storage().await.unwrap();
    assert_eq!(storage.used_bytes, 3_000_000_000);
}

#[tokio::test]
async fn an_upload_sends_the_file() {
    let stub = Stub::new(201, r#"{"media_id":"m_1"}"#);
    let content: Vec<u8> = (0..=255).collect();
    let file = MultipartFile::from(content.clone())
        .with_file_name("a.png")
        .with_content_type("image/png");
    let media = stub
        .client()
        .upload_media(UploadMediaRequest::new(file))
        .await
        .unwrap();
    assert_eq!(media.media_id, "m_1");

    let request = stub.request();
    assert!(
        request
            .content_type
            .starts_with("multipart/form-data; boundary=")
    );
    assert!(request.body.windows(256).any(|part| part == content));
    let text = String::from_utf8_lossy(&request.body);
    assert!(text.contains(r#"name="file"; filename="a.png""#), "{text}");
    assert!(text.contains("image/png"), "{text}");
}

#[tokio::test]
async fn a_write_answered_503_is_sent_once() {
    let stub = Stub::new(
        503,
        r#"{"error":{"code":"unavailable","message":"Try later"},"request_id":"req_1"}"#,
    );
    let mut update = UpdatePostRequest::default();
    update.text = Some("new text".into());
    let error = stub.client().update_post("p_1", update).await.unwrap_err();
    assert_eq!(error.api().unwrap().status, 503);
    stub.request(); // fails on a second request
}

#[tokio::test]
async fn a_silent_server_ends_in_a_timeout() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = client_with_timeout("sapi_key_test", Duration::from_millis(100))
        .unwrap()
        .with_base_url(format!("http://{}/v1", silent.local_addr().unwrap()));
    let error = client.list_brands().await.unwrap_err();
    assert!(format!("{error:?}").contains("TimedOut"), "{error:?}");
}

#[tokio::test]
async fn the_response_size_limit_can_be_set() {
    let stub = Stub::new(200, POST);
    let client = stub.client().with_max_response_body_bytes(10);
    let error = client.get_post("p_1").await.unwrap_err();
    assert!(matches!(
        error,
        ApiOpError::Transport(HttpError::ResponseTooLarge { limit: 10 })
    ));
}
