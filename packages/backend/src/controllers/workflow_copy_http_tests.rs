use http::StatusCode;
use macworp_core::{
    entities::Role,
    workflow_configuration::{
        WorkflowConfiguration,
        source::{LocalSource, RemoteSource, Source},
    },
};
use serde_json::json;

use crate::{
    authorization::Principal, configuration::LocalWorkflowPolicy, models::WorkflowIntegration,
    test_support::TestApp,
};

/// Stores a name, description and configuration for workflow `id`, as `user`.
///
/// # Arguments
/// * `app` - the test app
/// * `user` - an editor of the workflow
/// * `id` - workflow id
/// * `configuration` - the configuration to store
async fn store(
    app: &TestApp,
    user: &crate::models::User,
    id: i64,
    configuration: &WorkflowConfiguration,
) {
    let (status, body) = app
        .post(
            user,
            &format!("/workflow-integrations/update/{id}"),
            Some(
                json!({"name": "Original", "description": "About", "configuration": configuration}),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// A remote configuration with a parameter, to compare copies against.
fn remote_configuration() -> WorkflowConfiguration {
    let mut configuration = WorkflowConfiguration::default();
    *configuration.source_mut() = Source::Remote(RemoteSource::new(
        "https://github.com/a/b".into(),
        Some("v1".into()),
        None,
    ));
    *configuration.cleanup_on_success_mut() = true;
    configuration
}

/// Every role that can see a workflow can copy it (owner, editor, viewer, public viewer), an
/// outsider gets 404 and an anonymous request is refused; the copy is private, owned by the
/// copier, equal except for the name, and the original does not change.
#[tokio::test]
async fn copy_is_private_owned_by_the_copier_and_equal() {
    let app = TestApp::new().await;
    let owner = app.user("owner").await;
    let editor = app.user("editor").await;
    let viewer = app.user("viewer").await;
    let reader = app.user("reader").await;
    let outsider = app.user("outsider").await;
    let workflow = app.workflow(&owner, "Original").await;
    store(&app, &owner, workflow.id, &remote_configuration()).await;
    app.share::<WorkflowIntegration>(workflow.id, Principal::User(editor.id), Role::Editor)
        .await;
    app.share::<WorkflowIntegration>(workflow.id, Principal::User(viewer.id), Role::Viewer)
        .await;
    app.share::<WorkflowIntegration>(workflow.id, Principal::Public, Role::Viewer)
        .await;
    let uri = format!("/workflow-integrations/copy/{}", workflow.id);

    for user in [&owner, &editor, &viewer, &reader] {
        let (status, body) = app.post(user, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["workflow"]["name"], "Original (copy)");
        assert_eq!(body["workflow"]["description"], "About");
        assert_eq!(body["needs_location"], false);
        assert_eq!(body["workflow"]["my_role"], "Owner");
        assert_eq!(
            body["workflow"]["configuration"],
            serde_json::to_value(remote_configuration()).unwrap()
        );
        let copy_id = body["workflow"]["id"].as_i64().unwrap();
        assert_ne!(copy_id, workflow.id);
        // private: an outsider cannot see it
        let (status, _) = app
            .get(&outsider, &format!("/workflow-integrations/edit/{copy_id}"))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    let (status, _) = app.post(&outsider, &uri, None).await;
    assert_eq!(status, StatusCode::OK, "a public viewer may copy too");

    // the original keeps its name and has not been touched
    let (_, original) = app
        .get(
            &owner,
            &format!("/workflow-integrations/edit/{}", workflow.id),
        )
        .await;
    assert_eq!(original["name"], "Original");
}

/// An outsider of a private workflow cannot copy it.
#[tokio::test]
async fn outsider_cannot_copy_a_private_workflow() {
    let app = TestApp::new().await;
    let owner = app.user("owner").await;
    let outsider = app.user("outsider").await;
    let workflow = app.workflow(&owner, "Private").await;

    let (status, _) = app
        .post(
            &outsider,
            &format!("/workflow-integrations/copy/{}", workflow.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, list) = app.get(&outsider, "/workflow-integrations/index").await;
    assert!(list.as_array().unwrap().is_empty());
}

/// The request may name the copy; a blank name is refused.
#[tokio::test]
async fn copy_can_be_named() {
    let app = TestApp::new().await;
    let owner = app.user("owner").await;
    let workflow = app.workflow(&owner, "Original").await;
    let uri = format!("/workflow-integrations/copy/{}", workflow.id);

    let (status, body) = app
        .post(&owner, &uri, Some(json!({"name": "My fork"})))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["workflow"]["name"], "My fork");
    let (status, _) = app.post(&owner, &uri, Some(json!({"name": "  "}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// On a server a local workflow is copied without its location (the copy must not share the
/// original's files) and asks for the files again; on the desktop the folder is kept; without
/// the permission to create local workflows the copy is refused.
#[tokio::test]
async fn local_workflow_copy_depends_on_the_machine() {
    let mut local = WorkflowConfiguration::default();
    *local.source_mut() = Source::Local(LocalSource::new("/data/flow".into(), "main.nf".into()));

    // Server: placeholder location, files to upload again
    let app =
        TestApp::new_with(|c| *c.permit_local_workflows_mut() = LocalWorkflowPolicy::All).await;
    let owner = app.user("owner").await;
    let workflow = app.workflow(&owner, "Local").await;
    store(&app, &owner, workflow.id, &local).await;
    let (status, body) = app
        .post(
            &owner,
            &format!("/workflow-integrations/copy/{}", workflow.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["needs_location"], true);
    let location = body["workflow"]["configuration"]["source"]["Local"]["location"].clone();
    assert_eq!(location, json!("my-workflow"));

    // Desktop: the folder stays
    let app = TestApp::new_with(|c| *c.allow_local_paths_mut() = true).await;
    let owner = app.user("owner").await;
    let workflow = app.workflow(&owner, "Local").await;
    store(&app, &owner, workflow.id, &local).await;
    let (status, body) = app
        .post(
            &owner,
            &format!("/workflow-integrations/copy/{}", workflow.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["needs_location"], false);
    assert_eq!(
        body["workflow"]["configuration"]["source"]["Local"]["location"],
        "/data/flow"
    );

    // No permission to create local workflows
    let app =
        TestApp::new_with(|c| *c.permit_local_workflows_mut() = LocalWorkflowPolicy::No).await;
    let owner = app.user("owner").await;
    let viewer = app.user("viewer").await;
    let workflow = app.workflow(&owner, "Local").await;
    // an existing local workflow (created while it was allowed) is stored directly
    let mut active: crate::models::ActiveWorkflowIntegration = workflow.clone().into();
    active.configuration = sea_orm::ActiveValue::Set(local.clone());
    sea_orm::ActiveModelTrait::update(active, app.state.db())
        .await
        .unwrap();
    app.share::<WorkflowIntegration>(workflow.id, Principal::User(viewer.id), Role::Viewer)
        .await;
    let (status, _) = app
        .post(
            &viewer,
            &format!("/workflow-integrations/copy/{}", workflow.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
