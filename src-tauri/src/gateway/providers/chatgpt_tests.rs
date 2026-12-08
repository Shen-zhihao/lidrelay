use super::chatgpt::{Account, ChatgptEndpoints, ChatgptModel, ChatgptService, PLAN_SCOPE, Tokens};
use crate::gateway::credentials::MemoryCredentialStore;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn account(client: &str, subject: &str) -> Account {
    Account::new(
        "http://test-issuer",
        subject,
        client,
        "same@example.com",
        "plus",
    )
}

fn tokens(scope: &str, expires_at: u64) -> Tokens {
    Tokens {
        access: "old-access".into(),
        refresh: "old-refresh".into(),
        id_token: "".into(),
        expires_at,
        scopes: scope.split_whitespace().map(str::to_owned).collect(),
        models: vec![ChatgptModel {
            slug: "fixture-model".into(),
            name: "Fixture".into(),
        }],
        expired: false,
    }
}

async fn service(router: Router) -> (Arc<ChatgptService>, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let endpoints = ChatgptEndpoints {
        issuer: base.clone(),
        authorize_url: format!("{base}/authorize"),
        token_url: format!("{base}/token"),
        api: base,
    };
    (
        Arc::new(ChatgptService::new(
            Arc::new(MemoryCredentialStore::default()),
            endpoints,
            reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap(),
        )),
        task,
    )
}

#[tokio::test]
async fn two_registrations_with_the_same_email_have_distinct_accounts() {
    let service = ChatgptService::new(
        Arc::new(MemoryCredentialStore::default()),
        ChatgptEndpoints::default(),
        reqwest::Client::new(),
    );
    let first = account("first", "same-sub");
    let second = account("second", "same-sub");
    assert_ne!(first.id, second.id);
    service
        .install(first.clone(), Some(tokens(PLAN_SCOPE, u64::MAX)))
        .await
        .unwrap();
    service.install(second.clone(), None).await.unwrap();
    let info = service.view().unwrap();
    assert_eq!(info.account.unwrap().id, first.id);
    assert_eq!(info.accounts.len(), 2);
    assert!(service.select(&second.id).is_err());
    assert_eq!(service.selected().unwrap().unwrap().id, first.id);
}

#[tokio::test]
async fn concurrent_refresh_saves_only_the_rotated_credentials() {
    let hits = Arc::new(AtomicUsize::new(0));
    let observed = hits.clone();
    let (service, task) = service(Router::new().route("/token", post(move |body: String| async move {
        assert!(body.contains("client_id=first"));
        assert!(body.contains("refresh_token=old-refresh"));
        observed.fetch_add(1, Ordering::SeqCst);
        Json(json!({"access_token":"new-access","refresh_token":"new-refresh","expires_in":3600}))
    }))).await;
    let registered = account("first", "sub");
    service
        .install(registered.clone(), Some(tokens(PLAN_SCOPE, 0)))
        .await
        .unwrap();
    let (first, second) = tokio::join!(
        service.ensure_access(&registered.id),
        service.ensure_access(&registered.id)
    );
    assert_eq!(first.unwrap().access, "new-access");
    assert_eq!(second.unwrap().refresh, "new-refresh");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    task.abort();
}

#[tokio::test]
async fn sign_out_uses_the_latest_refresh_token_and_keeps_the_issued_client() {
    let (started, dispatched) = tokio::sync::oneshot::channel();
    let (release, wait) = tokio::sync::oneshot::channel();
    let barrier = Arc::new(std::sync::Mutex::new(Some((started, wait))));
    let (service, task) = service(Router::new()
        .route("/token", post(move || async move {
            let (started, wait) = barrier.lock().unwrap().take().unwrap();
            started.send(()).unwrap();
            wait.await.unwrap();
            Json(json!({"access_token":"new-access","refresh_token":"new-refresh","expires_in":3600}))
        }))
        .route("/.well-known/openid-configuration", get(|headers: axum::http::HeaderMap| async move { Json(json!({"revocation_endpoint":format!("http://{}/revoke",headers["host"].to_str().unwrap())})) }))
        .route("/revoke", post(|form: String| async move { assert!(form.contains("token=new-refresh")); StatusCode::OK }))
    ).await;
    let registered = account("first", "sub");
    service
        .install(registered.clone(), Some(tokens(PLAN_SCOPE, 0)))
        .await
        .unwrap();
    let refreshing = service.clone();
    let id = registered.id.clone();
    let refresh = tokio::spawn(async move { refreshing.ensure_access(&id).await });
    tokio::time::timeout(std::time::Duration::from_secs(2), dispatched)
        .await
        .unwrap()
        .unwrap();
    let sign_out = service.sign_out(&registered.id);
    tokio::pin!(sign_out);
    tokio::select! {
        biased;
        _ = &mut sign_out => panic!("sign-out passed the refresh lock"),
        () = std::future::ready(()) => {}
    }
    release.send(()).unwrap();
    assert_eq!(refresh.await.unwrap().unwrap().refresh, "new-refresh");
    assert!(sign_out.await.unwrap().revoked);
    assert!(service.ensure_access(&registered.id).await.is_err());
    let metadata = service.account(&registered.id).unwrap();
    assert_eq!(metadata.client_id, "first");
    assert!(metadata.tokens.is_none());
    task.abort();
}

#[tokio::test]
async fn id_token_must_have_a_valid_signature_audience_and_nonce() {
    use super::chatgpt_oauth::verify_id_token;
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    use rsa::{
        RsaPrivateKey,
        pkcs8::{EncodePrivateKey, LineEnding},
        traits::PublicKeyParts,
    };
    let private_key = RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048).unwrap();
    let modulus = URL_SAFE_NO_PAD.encode(private_key.n().to_bytes_be());
    let exponent = URL_SAFE_NO_PAD.encode(private_key.e().to_bytes_be());
    let pem = private_key.to_pkcs8_pem(LineEnding::LF).unwrap();
    let key = EncodingKey::from_rsa_pem(pem.as_bytes()).unwrap();
    let (service, task) = service(Router::new()
        .route("/.well-known/openid-configuration", get(|headers: axum::http::HeaderMap| async move {
            Json(json!({"jwks_uri":format!("http://{}/keys", headers["host"].to_str().unwrap())}))
        }))
        .route("/keys", get(move || async move { Json(json!({"keys":[{"kty":"RSA","kid":"fixture","alg":"RS256","n":modulus,"e":exponent}]})) })))
        .await;
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("fixture".into());
    let claims = json!({"iss":service.endpoints.issuer,"sub":"fixture-subject","aud":"issued-client","exp":super::chatgpt::now()+60,"nonce":"nonce-fixture"});
    let token = encode(&header, &claims, &key).unwrap();
    let validated = verify_id_token(
        &service.client,
        &service.endpoints,
        &token,
        "issued-client",
        Some("nonce-fixture"),
    )
    .await
    .unwrap();
    assert_eq!(validated.subject, "fixture-subject");
    assert!(
        verify_id_token(
            &service.client,
            &service.endpoints,
            &token,
            "other-client",
            Some("nonce-fixture")
        )
        .await
        .is_err()
    );
    assert!(
        verify_id_token(
            &service.client,
            &service.endpoints,
            &token,
            "issued-client",
            Some("other-nonce")
        )
        .await
        .is_err()
    );
    let (payload, signature) = token.rsplit_once('.').unwrap();
    let mut bytes = URL_SAFE_NO_PAD.decode(signature).unwrap();
    bytes[0] ^= 1;
    let modified = format!("{payload}.{}", URL_SAFE_NO_PAD.encode(bytes));
    assert!(
        verify_id_token(
            &service.client,
            &service.endpoints,
            &modified,
            "issued-client",
            Some("nonce-fixture")
        )
        .await
        .is_err()
    );
    task.abort();
}

#[tokio::test]
async fn a_redirect_does_not_confirm_sign_out() {
    let (service, task) = service(Router::new()
        .route("/.well-known/openid-configuration", get(|headers: axum::http::HeaderMap| async move {
            Json(json!({"revocation_endpoint":format!("http://{}/revoke", headers["host"].to_str().unwrap())}))
        }))
        .route("/revoke", post(|| async { (StatusCode::TEMPORARY_REDIRECT, [("location", "/unexpected")]) }))
    ).await;
    let account = account("first", "sub");
    service
        .install(account.clone(), Some(tokens(PLAN_SCOPE, u64::MAX)))
        .await
        .unwrap();
    assert!(!service.sign_out(&account.id).await.unwrap().revoked);
    assert!(service.account(&account.id).unwrap().tokens.is_none());
    task.abort();
}

#[tokio::test]
async fn plan_and_api_key_aliases_share_the_listener_and_keep_auth_separate() {
    use crate::gateway::config::{GatewayConfig, ModelRoute, Protocol, Provider, ProviderKind};
    use crate::gateway::{GatewayController, LOCAL_TOKEN_REF};
    use axum::body::Body;
    use axum::http::{HeaderMap, header};
    use axum::response::IntoResponse;
    let plan_calls = Arc::new(AtomicUsize::new(0));
    let counted = plan_calls.clone();
    let fake = Router::new()
        .route("/plan/responses", post(move |headers: HeaderMap, Json(body): Json<serde_json::Value>| async move {
            assert_eq!(headers[header::AUTHORIZATION], "Bearer old-access");
            assert_eq!(body["model"], "fixture-model");
            assert_eq!(body["stream"], true);
            assert_eq!(body["store"], false);
            assert_eq!(body["input"][0]["content"][0]["text"], "hello");
            counted.fetch_add(1, Ordering::SeqCst);
            ([(header::CONTENT_TYPE, "text/event-stream")], Body::from("data: {\"type\":\"response.completed\",\"response\":{\"id\":\"fixture\",\"output\":[]}}\n\n")).into_response()
        }))
        .route("/key/responses", post(|headers: HeaderMap, Json(body): Json<serde_json::Value>| async move {
            assert_eq!(headers[header::AUTHORIZATION], "Bearer fixture-upstream");
            assert_eq!(body["model"], "actual-key-model");
            assert_eq!(body["input"], "hello");
            Json(json!({"status":"completed","id":"key-fixture"}))
        }));
    let (service, task) = service(fake).await;
    let directory = tempfile::tempdir().unwrap();
    let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = reserve.local_addr().unwrap().port();
    drop(reserve);
    let store = Arc::new(MemoryCredentialStore::new([
        (LOCAL_TOKEN_REF.into(), "local-fixture-token".into()),
        ("provider/key".into(), "fixture-upstream".into()),
    ]));
    let mut endpoints = service.endpoints.clone();
    let upstream = endpoints.api.clone();
    endpoints.api = format!("{upstream}/plan");
    let controller = GatewayController::with_options(
        directory.path().join("gateway.json"),
        store,
        endpoints,
        Arc::new(|_| Ok(())),
    );
    controller
        .save_config(GatewayConfig {
            listen_port: port,
            providers: vec![Provider {
                id: "key".into(),
                name: "Fixture API".into(),
                kind: ProviderKind::ApiKey,
                protocol: Protocol::Responses,
                base_url: format!("{upstream}/key"),
                credential_ref: "provider/key".into(),
                auth: crate::gateway::config::ProviderAuth::Auto,
                endpoints: crate::gateway::config::ProviderEndpoints::default(),
                models: Vec::new(),
            }],
            routes: vec![ModelRoute {
                alias: "work/key".into(),
                provider_id: "key".into(),
                upstream_model: "actual-key-model".into(),
                ..ModelRoute::default()
            }],
            ..GatewayConfig::default()
        })
        .unwrap();
    let account = account("fixture-client", "fixture-subject");
    let authorized = tokens(PLAN_SCOPE, u64::MAX);
    controller
        .inner
        .chatgpt
        .install(account, Some(authorized.clone()))
        .await
        .unwrap();
    controller
        .inner
        .configure_chatgpt_routes(&authorized.models)
        .await
        .unwrap();
    let mut invalid = controller.config();
    invalid.routes.push(ModelRoute {
        alias: "group/cost".into(),
        members: vec!["chatgpt/fixture-model".into(), "work/key".into()],
        ..ModelRoute::default()
    });
    assert!(invalid.validate().is_err());
    controller.start().await.unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let origin = format!("http://127.0.0.1:{port}/v1");
    let listed: serde_json::Value = client
        .get(format!("{origin}/models"))
        .bearer_auth("local-fixture-token")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(listed["data"].as_array().unwrap().len(), 2);
    for (alias, id) in [
        ("work/key", "key-fixture"),
        ("chatgpt/fixture-model", "fixture"),
    ] {
        let response: serde_json::Value = client
            .post(format!("{origin}/responses"))
            .bearer_auth("local-fixture-token")
            .json(&json!({"model":alias,"input":"hello","stream":false}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(response["id"], id);
    }
    assert_eq!(plan_calls.load(Ordering::SeqCst), 1);
    assert_eq!(controller.view().usage.billing.len(), 2);
    controller.stop().await.unwrap();
    task.abort();
}
