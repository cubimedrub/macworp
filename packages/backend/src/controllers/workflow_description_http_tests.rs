use http::{Method, StatusCode};
use macworp_core::workflow_configuration::WorkflowConfiguration;
use serde_json::{Value, json};

use crate::{markdown::MAX_DESCRIPTION_BYTES, test_support::TestApp};

/// Body of an update request that only sets the description.
///
/// # Arguments
/// * `description` - Markdown description to send
fn update_body(description: &str) -> Value {
    json!({
        "name": "w",
        "description": description,
        "configuration": WorkflowConfiguration::default(),
    })
}

/// A saved description comes back as sanitized HTML next to the Markdown source, in the single
/// workflow response and in the list.
#[tokio::test]
async fn saved_description_is_returned_as_sanitized_html() {
    let app = TestApp::new().await;
    let owner = app.user("owner").await;
    let workflow = app.workflow(&owner, "w").await;
    let source = "# Title\n\n<script>alert(1)</script>[x](javascript:alert(1))";

    let (status, body) = app
        .post(
            &owner,
            &format!("/workflow-integrations/update/{}", workflow.id),
            Some(update_body(source)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["description"], source);
    let html = body["description_html"].as_str().unwrap();
    assert!(html.contains("<h1>Title</h1>"), "{html}");
    assert!(
        !html.contains("script") && !html.contains("javascript"),
        "{html}"
    );

    let (status, list) = app.get(&owner, "/workflow-integrations/index").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list[0]["description_html"], body["description_html"]);
}

/// A description over the limit is refused when saving.
#[tokio::test]
async fn oversized_description_is_refused() {
    let app = TestApp::new().await;
    let owner = app.user("owner").await;
    let workflow = app.workflow(&owner, "w").await;

    let (status, _) = app
        .post(
            &owner,
            &format!("/workflow-integrations/update/{}", workflow.id),
            Some(update_body(&"a".repeat(MAX_DESCRIPTION_BYTES + 1))),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// The preview renders for any signed-in user, refuses anonymous callers and oversized text.
#[tokio::test]
async fn preview_renders_for_signed_in_users_only() {
    let app = TestApp::new().await;
    let user = app.user("user").await;
    let uri = "/workflow-integrations/preview-description";

    let (status, body) = app
        .post(
            &user,
            uri,
            Some(json!({"description": "**bold** <b onclick=x>"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let html = body["html"].as_str().unwrap();
    assert!(
        html.contains("<strong>bold</strong>") && !html.contains("onclick"),
        "{html}"
    );

    let (status, _) = app
        .send(None, Method::POST, uri, Some(json!({"description": "x"})))
        .await;
    assert!(
        status == StatusCode::BAD_REQUEST || status == StatusCode::UNAUTHORIZED,
        "anonymous got {status}"
    );

    let (status, _) = app
        .post(
            &user,
            uri,
            Some(json!({"description": "a".repeat(MAX_DESCRIPTION_BYTES + 1)})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
