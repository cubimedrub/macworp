use http::{Method, StatusCode};
use macworp_core::{
    entities::Role,
    workflow_configuration::{
        WorkflowConfiguration,
        exchange::{ExportedWorkflow, MAX_FILE_BYTES},
        source::{LocalSource, RemoteSource, Source},
    },
};
use serde_json::{Value, json};

use crate::{authorization::Principal, configuration::LocalWorkflowPolicy, test_support::TestApp};

/// Request path of the import endpoint.
const IMPORT: &str = "/workflow-integrations/import";

/// An export file of a remote workflow.
///
/// # Arguments
/// * `mutate` - changes the JSON of the file before it is serialized
fn export_file(mutate: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut configuration = WorkflowConfiguration::default();
    *configuration.source_mut() = Source::Remote(RemoteSource::new(
        "https://github.com/a/b".into(),
        Some("v1".into()),
        None,
    ));
    let exported = ExportedWorkflow::export("Imported", "d", &configuration);
    let mut value = serde_json::to_value(exported).unwrap();
    mutate(&mut value);
    value.to_string().into_bytes()
}

/// Saves `configuration` as the configuration of the workflow `id`, as its owner.
///
/// # Arguments
/// * `app` - the test app
/// * `owner` - owner of the workflow
/// * `id` - workflow id
/// * `name` - name to store
/// * `configuration` - what to store
async fn store(
    app: &TestApp,
    owner: &crate::models::User,
    id: i64,
    name: &str,
    configuration: &WorkflowConfiguration,
) {
    let (status, body) = app
        .post(
            owner,
            &format!("/workflow-integrations/update/{id}"),
            Some(json!({"name": name, "description": "", "configuration": configuration})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// Viewers and above can export, an outsider gets 404 and an anonymous request is refused; the
/// answer is a JSON attachment without the local location.
#[tokio::test]
async fn export_needs_the_viewer_role_and_hides_the_location() {
    let app = TestApp::new().await;
    let owner = app.user("owner").await;
    let viewer = app.user("viewer").await;
    let outsider = app.user("outsider").await;
    let workflow = app.workflow(&owner, "Flow One").await;
    let mut configuration = WorkflowConfiguration::default();
    *configuration.source_mut() = Source::Local(LocalSource::new(
        "/home/me/private".into(),
        "main.nf".into(),
    ));
    store(&app, &owner, workflow.id, "Flow One", &configuration).await;
    app.share::<crate::models::WorkflowIntegration>(
        workflow.id,
        Principal::User(viewer.id),
        Role::Viewer,
    )
    .await;
    let uri = format!("/workflow-integrations/export/{}", workflow.id);

    let (status, headers, body) = app.get_raw(Some(&viewer), &uri).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/json");
    assert_eq!(
        headers["content-disposition"],
        "attachment; filename=\"Flow One.macworp-wf-integration.json\""
    );
    let text = String::from_utf8(body).unwrap();
    assert!(!text.contains("private"), "{text}");
    assert_eq!(
        ExportedWorkflow::from_json(text.as_bytes()).unwrap().name,
        "Flow One"
    );

    let (status, _, _) = app.get_raw(Some(&outsider), &uri).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = app.get_raw(None, &uri).await;
    assert!(
        matches!(status, StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED),
        "{status}"
    );
}

/// An import creates a private workflow owned by the importer, equal to what was exported.
#[tokio::test]
async fn import_creates_a_private_workflow_owned_by_the_importer() {
    let app = TestApp::new().await;
    let importer = app.user("importer").await;
    let other = app.user("other").await;

    let (status, body) = app
        .send_bytes(&importer, Method::POST, IMPORT, export_file(|_| {}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["needs_location"], false);
    assert_eq!(body["workflow"]["name"], "Imported");
    assert_eq!(body["workflow"]["my_role"], "Owner");
    assert_eq!(body["workflow"]["owner_username"], "importer");
    let id = body["workflow"]["id"].as_i64().unwrap();

    let (status, _) = app
        .get(&other, &format!("/workflow-integrations/edit/{id}"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, list) = app.get(&importer, "/workflow-integrations/index").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);

    // export of the import equals the file
    let (_, _, again) = app
        .get_raw(
            Some(&importer),
            &format!("/workflow-integrations/export/{id}"),
        )
        .await;
    assert_eq!(
        serde_json::from_slice::<Value>(&again).unwrap(),
        serde_json::from_slice::<Value>(&export_file(|_| {})).unwrap()
    );
}

/// A local source asks for a location, and only users who may create local workflows can import it.
#[tokio::test]
async fn local_source_needs_location_and_permission() {
    let app =
        TestApp::new_with(|c| *c.permit_local_workflows_mut() = LocalWorkflowPolicy::No).await;
    let user = app.user("user").await;
    let local = export_file(|v| {
        v["configuration"]["source"] = json!({"Local": {"location": "x", "script": "main.nf"}});
    });
    let (status, body) = app
        .send_bytes(&user, Method::POST, IMPORT, local.clone())
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    let app = TestApp::new().await;
    let user = app.user("user").await;
    let (status, body) = app.send_bytes(&user, Method::POST, IMPORT, local).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["needs_location"], true);
}

/// Hostile and broken files are refused before anything is stored.
#[tokio::test]
async fn hostile_files_are_refused() {
    let app = TestApp::new().await;
    let user = app.user("user").await;
    let cases: Vec<(&str, Vec<u8>, StatusCode)> = vec![
        ("not json", b"nope".to_vec(), StatusCode::BAD_REQUEST),
        (
            "other version",
            export_file(|v| v["format_version"] = json!(9)),
            StatusCode::BAD_REQUEST,
        ),
        (
            "unknown field",
            export_file(|v| v["owner_id"] = json!(1)),
            StatusCode::BAD_REQUEST,
        ),
        (
            "blank name",
            export_file(|v| v["name"] = json!("  ")),
            StatusCode::BAD_REQUEST,
        ),
        (
            "script leaves the workflow",
            export_file(|v| {
                v["configuration"]["source"]["Remote"]["script"] = json!("../../etc/x");
            }),
            StatusCode::BAD_REQUEST,
        ),
        (
            "flag injection in a parameter name",
            export_file(|v| {
                v["configuration"]["engine_parameters"] = json!([{"name": "-evil", "value": ""}]);
            }),
            StatusCode::BAD_REQUEST,
        ),
        (
            "engine cannot run the source",
            export_file(|v| {
                v["configuration"]["engine"] = json!("Container");
            }),
            StatusCode::BAD_REQUEST,
        ),
        (
            "build on a remote source",
            export_file(|v| {
                v["configuration"]["images"] = json!([{"dockerfile": "Dockerfile", "name": "a/b"}]);
            }),
            StatusCode::BAD_REQUEST,
        ),
        (
            "mapping together with no image pull",
            export_file(|v| v["configuration"]["no_image_pull"] = json!(true)),
            StatusCode::OK,
        ),
        (
            "too large",
            vec![b' '; MAX_FILE_BYTES + 1],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            "far too large for the body limit",
            vec![b' '; MAX_FILE_BYTES + 5000],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
    ];
    for (label, body, expected) in cases {
        let (status, response) = app.send_bytes(&user, Method::POST, IMPORT, body).await;
        assert_eq!(status, expected, "{label}: {response}");
    }
    let (_, list) = app.get(&user, "/workflow-integrations/index").await;
    // only the accepted "no image pull" case was stored
    assert_eq!(list.as_array().unwrap().len(), 1);
}

/// An anonymous export is refused.
#[tokio::test]
async fn anonymous_export_is_refused() {
    let app = TestApp::new().await;
    let (status, _, _) = app.get_raw(None, "/workflow-integrations/export/1").await;
    assert!(
        matches!(status, StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED),
        "{status}"
    );
}

/// The contact survives export and import, and a bad address is refused both when saving a
/// workflow and when importing one.
#[tokio::test]
async fn contact_is_kept_and_validated() {
    let app = TestApp::new().await;
    let user = app.user("user").await;
    let with_contact = export_file(|v| {
        v["configuration"]["contact_email"] = json!("help@lab.example.org");
        v["configuration"]["contact_name"] = json!("Lab Group");
    });
    let (status, body) = app
        .send_bytes(&user, Method::POST, IMPORT, with_contact)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["workflow"]["configuration"]["contact_email"],
        "help@lab.example.org"
    );
    let id = body["workflow"]["id"].as_i64().unwrap();
    let (_, _, exported) = app
        .get_raw(Some(&user), &format!("/workflow-integrations/export/{id}"))
        .await;
    let exported: Value = serde_json::from_slice(&exported).unwrap();
    assert_eq!(exported["configuration"]["contact_name"], "Lab Group");

    let bad = export_file(|v| v["configuration"]["contact_email"] = json!("Name <a@b.de>"));
    let (status, _) = app.send_bytes(&user, Method::POST, IMPORT, bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let mut configuration: WorkflowConfiguration =
        serde_json::from_value(body["workflow"]["configuration"].clone()).unwrap();
    *configuration.contact_email_mut() = Some("nope".into());
    let (status, _) = app
        .post(
            &user,
            &format!("/workflow-integrations/update/{id}"),
            Some(json!({"name": "w", "description": "", "configuration": configuration})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Surrounding spaces typed in the editor are not stored
    *configuration.contact_email_mut() = Some(" help@lab.example.org ".into());
    *configuration.contact_name_mut() = Some(" Lab Group ".into());
    let (status, saved) = app
        .post(
            &user,
            &format!("/workflow-integrations/update/{id}"),
            Some(json!({"name": "w", "description": "", "configuration": configuration})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["configuration"]["contact_name"], "Lab Group");
    assert_eq!(
        saved["configuration"]["contact_email"],
        "help@lab.example.org"
    );
}
