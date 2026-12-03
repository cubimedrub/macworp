use std::io::{Cursor, Read};

use http::{StatusCode, header};
use macworp_core::entities::Role;

use crate::{authorization::Principal, models::Project, test_support::TestApp};

/// Names and contents of every file in a zip archive, sorted by name, plus its folder entries.
///
/// # Arguments
/// * `bytes` - The archive
fn archive_entries(bytes: &[u8]) -> (Vec<(String, String)>, Vec<String>) {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("valid zip archive");
    let mut files = Vec::new();
    let mut folders = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        if entry.is_dir() {
            folders.push(entry.name().unwrap().to_string());
        } else {
            let mut content = String::new();
            entry.read_to_string(&mut content).unwrap();
            files.push((entry.name().unwrap().to_string(), content));
        }
    }
    files.sort();
    folders.sort();
    (files, folders)
}

/// A project `p` in storage with `a.txt`, `data/b.txt` and an empty folder `data/empty`.
///
/// # Arguments
/// * `app` - The test application
/// * `owner` - Owner of the project
async fn project_with_files(app: &TestApp, owner: &crate::models::User) -> Project {
    let project = app.project_in_storage(owner, "p").await;
    let root = app.state.config().projects_directory().join("p");
    std::fs::create_dir_all(root.join("data/empty")).unwrap();
    std::fs::write(root.join("a.txt"), "alpha").unwrap();
    std::fs::write(root.join("data/b.txt"), "beta").unwrap();
    project
}

/// A file is sent as it is, with length and a download file name.
#[tokio::test]
async fn file_is_downloaded_as_it_is() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = project_with_files(&app, &alice).await;

    let (status, headers, body) = app
        .get_raw(
            Some(&alice),
            &format!("/projects/download/{}?path=data/b.txt", project.id),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"beta");
    assert_eq!(headers[header::CONTENT_LENGTH], "4");
    assert!(
        headers[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .starts_with("attachment; filename=\"b.txt\"")
    );
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
}

/// A folder is zipped below its own name, empty folders included.
#[tokio::test]
async fn folder_is_zipped_on_demand() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = project_with_files(&app, &alice).await;

    let (status, headers, body) = app
        .get_raw(
            Some(&alice),
            &format!("/projects/download/{}?path=data", project.id),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/zip");
    assert!(
        headers[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .contains("filename=\"data.zip\"")
    );
    let (files, folders) = archive_entries(&body);
    assert_eq!(files, [("data/b.txt".to_string(), "beta".to_string())]);
    assert_eq!(folders, ["data/", "data/empty/"]);
}

/// Without a path the whole project is zipped, below the project name; unfinished uploads and
/// a real folder named like the virtual reference folder are left out.
#[tokio::test]
async fn whole_project_is_zipped() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = project_with_files(&app, &alice).await;
    let root = app.state.config().projects_directory().join("p");
    std::fs::write(root.join(".big.macworp_partial_upload"), "x").unwrap();
    std::fs::create_dir(root.join(macworp_core::paths::REFERENCE_PREFIX)).unwrap();
    std::fs::write(
        root.join(macworp_core::paths::REFERENCE_PREFIX)
            .join("hidden"),
        "x",
    )
    .unwrap();

    let (status, _, body) = app
        .get_raw(Some(&alice), &format!("/projects/download/{}", project.id))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (files, _) = archive_entries(&body);
    let names: Vec<_> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["p/a.txt", "p/data/b.txt"]);
}

/// A folder big enough to need many chunks arrives complete.
#[tokio::test]
async fn large_folder_streams_completely() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = app.project_in_storage(&alice, "p").await;
    let root = app.state.config().projects_directory().join("p");
    let content = "0123456789abcdef".repeat(1024 * 1024);
    std::fs::write(root.join("big.txt"), &content).unwrap();

    let (status, _, body) = app
        .get_raw(Some(&alice), &format!("/projects/download/{}", project.id))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (files, _) = archive_entries(&body);
    assert_eq!(files.len(), 1);
    assert!(files[0].1 == content);
}

/// Viewers may download, outsiders do not see the project, anonymous requests are rejected.
#[tokio::test]
async fn roles_are_enforced() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let bob = app.user("bob").await;
    let project = project_with_files(&app, &alice).await;
    let uri = format!("/projects/download/{}?path=a.txt", project.id);

    assert_eq!(app.get_raw(Some(&bob), &uri).await.0, StatusCode::NOT_FOUND);
    assert_eq!(app.get_raw(None, &uri).await.0, StatusCode::BAD_REQUEST);
    app.share::<Project>(project.id, Principal::User(bob.id), Role::Viewer)
        .await;
    assert_eq!(app.get_raw(Some(&bob), &uri).await.0, StatusCode::OK);
}

/// `inline=true` sends displayable files with their media type and `inline` disposition, SVG and
/// HTML sandboxed; other files and folders stay attachments.
#[tokio::test]
async fn inline_serves_displayable_files_for_display() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = project_with_files(&app, &alice).await;
    let root = app.state.config().projects_directory().join("p");
    std::fs::write(root.join("plot.PNG"), b"png").unwrap();
    std::fs::write(root.join("figure.svg"), "<svg/>").unwrap();
    std::fs::write(root.join("page.html"), "<script>1</script>").unwrap();
    std::fs::write(root.join("tool.exe"), b"MZ").unwrap();
    std::fs::write(root.join("paper.pdf"), b"%PDF-1.7").unwrap();
    let uri = |path: &str| format!("/projects/download/{}?path={path}&inline=true", project.id);

    let (status, headers, body) = app.get_raw(Some(&alice), &uri("plot.PNG")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"png");
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(headers[header::CONTENT_DISPOSITION], "inline");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert!(!headers.contains_key(header::CONTENT_SECURITY_POLICY));

    let (_, headers, _) = app.get_raw(Some(&alice), &uri("figure.svg")).await;
    assert_eq!(headers[header::CONTENT_TYPE], "image/svg+xml");
    let sandbox = "sandbox allow-scripts allow-popups allow-downloads";
    assert_eq!(headers[header::CONTENT_SECURITY_POLICY], sandbox);

    // A PDF is shown by the browser's viewer: media type and inline, no sandbox (it would
    // disable the viewer)
    let (_, headers, _) = app.get_raw(Some(&alice), &uri("paper.pdf")).await;
    assert_eq!(headers[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(headers[header::CONTENT_DISPOSITION], "inline");
    assert!(!headers.contains_key(header::CONTENT_SECURITY_POLICY));

    // HTML is displayable, but never in the origin of the backend
    let (_, headers, _) = app.get_raw(Some(&alice), &uri("page.html")).await;
    assert_eq!(headers[header::CONTENT_TYPE], "text/html; charset=utf-8");
    assert_eq!(headers[header::CONTENT_DISPOSITION], "inline");
    assert_eq!(headers[header::CONTENT_SECURITY_POLICY], sandbox);

    // Unknown types stay attachments
    let (_, headers, _) = app.get_raw(Some(&alice), &uri("tool.exe")).await;
    assert_eq!(headers[header::CONTENT_TYPE], "application/octet-stream");
    assert!(
        headers[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .starts_with("attachment")
    );

    // A folder is still zipped
    let (_, headers, _) = app.get_raw(Some(&alice), &uri("data")).await;
    assert_eq!(headers[header::CONTENT_TYPE], "application/zip");
}

/// The file size endpoint reports the size (Viewer), 404 for folders and missing
/// files, and follows the reference prefix.
#[tokio::test]
async fn file_size_reports_size() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let bob = app.user("bob").await;
    let project = project_with_files(&app, &alice).await;
    let uri = |path: &str| format!("/projects/file-size/{}?path={path}", project.id);

    let (status, body) = app.get(&alice, &uri("data/b.txt")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["size"], 4);
    assert_eq!(app.get(&alice, &uri("data")).await.0, StatusCode::NOT_FOUND);
    assert_eq!(app.get(&alice, &uri("nope")).await.0, StatusCode::NOT_FOUND);
    assert_eq!(app.get(&bob, &uri("a.txt")).await.0, StatusCode::NOT_FOUND);
    app.share::<Project>(project.id, Principal::User(bob.id), Role::Viewer)
        .await;
    assert_eq!(app.get(&bob, &uri("a.txt")).await.0, StatusCode::OK);
}

/// An HTML document shown inline gets the storage shim behind its `<head>` tag and a matching
/// length, also when it is bigger than the part searched for the tag; the same file as a
/// download stays byte for byte.
#[tokio::test]
async fn inline_html_gets_the_storage_shim_but_downloads_do_not() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = project_with_files(&app, &alice).await;
    let root = app.state.config().projects_directory().join("p");
    let rest = "x".repeat(100_000);
    let document =
        format!("<!DOCTYPE html><html><head><title>t</title></head><body>{rest}</body></html>");
    std::fs::write(root.join("report.html"), &document).unwrap();
    let uri = |extra: &str| format!("/projects/download/{}?path=report.html{extra}", project.id);

    let (status, headers, body) = app.get_raw(Some(&alice), &uri("&inline=true")).await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8(body.clone()).unwrap();
    assert!(
        text.starts_with("<!DOCTYPE html><html><head><script>"),
        "{}",
        &text[..80]
    );
    assert!(text.contains("</script><title>t</title>"));
    assert!(text.ends_with(&format!("{rest}</body></html>")));
    assert_eq!(headers[header::CONTENT_LENGTH], body.len().to_string());

    let (_, headers, body) = app.get_raw(Some(&alice), &uri("")).await;
    assert_eq!(body, document.as_bytes());
    assert_eq!(headers[header::CONTENT_LENGTH], document.len().to_string());
}

/// The metadata endpoint reads the `.mmdata` sidecar (Viewer), falls back to the path, answers
/// 404 for a missing file or a lone sidecar, and the sidecar is hidden from the listing.
#[tokio::test]
async fn metadata_comes_from_hidden_sidecar() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let bob = app.user("bob").await;
    let project = project_with_files(&app, &alice).await;
    let root = app.state.config().projects_directory().join("p");
    std::fs::write(
        root.join("data/b.txt.mmdata"),
        r#"{"header": "Beta", "description": "Second letter"}"#,
    )
    .unwrap();
    std::fs::write(root.join("lonely.png.mmdata"), r#"{"header": "x"}"#).unwrap();
    let metadata = |path: &str| format!("/projects/metadata/{}?path={path}", project.id);

    let (status, body) = app.get(&alice, &metadata("data/b.txt")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["header"], "Beta");
    assert_eq!(body["description"], "Second letter");

    let (status, body) = app.get(&alice, &metadata("a.txt")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["header"], "a.txt");
    assert!(body["description"].is_null());

    assert_eq!(
        app.get(&alice, &metadata("nope")).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.get(&alice, &metadata("lonely.png")).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.get(&bob, &metadata("a.txt")).await.0,
        StatusCode::NOT_FOUND
    );
    app.share::<Project>(project.id, Principal::User(bob.id), Role::Viewer)
        .await;
    assert_eq!(app.get(&bob, &metadata("a.txt")).await.0, StatusCode::OK);

    // Sidecars are not listed, the files they label are
    let (_, listing) = app
        .get(
            &alice,
            &format!("/projects/edit/{}?subpath=data", project.id),
        )
        .await;
    assert_eq!(listing["files"], serde_json::json!(["b.txt"]));
    let (_, listing) = app
        .get(&alice, &format!("/projects/edit/{}?subpath=", project.id))
        .await;
    assert_eq!(listing["files"], serde_json::json!(["a.txt"]));
}

/// A folder with a sidecar `<folder>.mmdata` naming a viewer is reported in the listing with its
/// header and description; the sidecar itself stays hidden, and folders without a usable sidecar
/// are not reported.
#[tokio::test]
async fn folder_sidecar_selects_a_viewer_in_the_listing() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = project_with_files(&app, &alice).await;
    let root = app.state.config().projects_directory().join("p");
    for name in ["plots", "plain", "broken"] {
        std::fs::create_dir(root.join(name)).unwrap();
    }
    std::fs::write(
        root.join("plots.mmdata"),
        r#"{"viewer": "multi-plot", "header": "Coverage", "description": "Per sample"}"#,
    )
    .unwrap();
    std::fs::write(root.join("plain.mmdata"), r#"{"header": "no viewer"}"#).unwrap();
    std::fs::write(root.join("broken.mmdata"), "not json").unwrap();

    let (_, listing) = app
        .get(&alice, &format!("/projects/edit/{}?subpath=", project.id))
        .await;
    assert_eq!(
        listing["directory_viewers"],
        serde_json::json!({
            "plots": {"viewer": "multi-plot", "header": "Coverage", "description": "Per sample"}
        })
    );
    assert_eq!(listing["files"], serde_json::json!(["a.txt"]));
}

/// The table endpoint pages and sorts CSV/TSV (Viewer), 404 for a missing file, 422 for other
/// formats and for outsiders 404.
#[tokio::test]
async fn table_endpoint_pages_sorts_and_checks_access() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let bob = app.user("bob").await;
    let project = project_with_files(&app, &alice).await;
    let root = app.state.config().projects_directory().join("p");
    std::fs::write(root.join("t.csv"), "n,s\n10,b\n2,a\n7,c\n").unwrap();
    std::fs::write(root.join("t.tsv"), "n\ts\n1\tx\n").unwrap();
    let table = |query: &str| format!("/projects/table/{}?{query}", project.id);

    let (status, body) = app.get(&alice, &table("path=t.csv&limit=2&sort=0")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["columns"], serde_json::json!(["n", "s"]));
    assert_eq!(body["rows"], serde_json::json!([[2, "a"], [7, "c"]]));
    assert_eq!(body["total_rows"], 3);

    let (_, body) = app
        .get(
            &alice,
            &table("path=t.csv&offset=1&limit=5&sort=0&desc=true"),
        )
        .await;
    assert_eq!(body["rows"], serde_json::json!([[7, "c"], [2, "a"]]));

    let (_, body) = app.get(&alice, &table("path=t.tsv")).await;
    assert_eq!(body["rows"], serde_json::json!([[1, "x"]]));

    assert_eq!(
        app.get(&alice, &table("path=nope.csv")).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.get(&alice, &table("path=a.txt")).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        app.get(&bob, &table("path=t.csv")).await.0,
        StatusCode::NOT_FOUND
    );
    app.share::<Project>(project.id, Principal::User(bob.id), Role::Viewer)
        .await;
    assert_eq!(app.get(&bob, &table("path=t.csv")).await.0, StatusCode::OK);
}

/// Editor leftovers (`~$book.xlsx`, `.~lock.book.ods#`, `._book.xlsx`) are not listed but stay in
/// a zip of the folder.
#[tokio::test]
async fn editor_leftovers_are_hidden_from_listings() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = project_with_files(&app, &alice).await;
    let root = app.state.config().projects_directory().join("p");
    for name in [
        "book.xlsx",
        "~$book.xlsx",
        ".~lock.book.ods#",
        "._book.xlsx",
    ] {
        std::fs::write(root.join("data").join(name), "x").unwrap();
    }
    let (_, listing) = app
        .get(
            &alice,
            &format!("/projects/edit/{}?subpath=data", project.id),
        )
        .await;
    assert_eq!(listing["files"], serde_json::json!(["b.txt", "book.xlsx"]));
}

/// Spreadsheets: sheet names, a page of a named sheet, 422 for an unknown sheet, a broken file and
/// a sheet list of a CSV, outsiders 404.
#[tokio::test]
async fn spreadsheet_endpoints_list_sheets_and_page() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let bob = app.user("bob").await;
    let project = project_with_files(&app, &alice).await;
    let root = app.state.config().projects_directory().join("p");
    std::fs::write(
        root.join("book.xlsx"),
        crate::filesystems::table::tests::xlsx(),
    )
    .unwrap();
    std::fs::write(root.join("broken.xlsx"), "not a zip").unwrap();
    std::fs::write(root.join("t.csv"), "a\n1\n").unwrap();
    let sheets = |path: &str| format!("/projects/table-sheets/{}?path={path}", project.id);
    let table = |query: &str| format!("/projects/table/{}?{query}", project.id);

    let (status, body) = app.get(&alice, &sheets("book.xlsx")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["sheets"], serde_json::json!(["Samples", "Empty"]));

    let (status, body) = app.get(&alice, &table("path=book.xlsx")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["columns"],
        serde_json::json!(["name", "count", "ratio", "day"])
    );
    assert_eq!(
        body["rows"],
        serde_json::json!([["alpha", 3, 1.5, "2023-03-15"]])
    );
    let (_, body) = app.get(&alice, &table("path=book.xlsx&sheet=Empty")).await;
    assert_eq!(body["total_rows"], 0);

    for (uri, expected) in [
        (
            table("path=book.xlsx&sheet=Nope"),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (table("path=broken.xlsx"), StatusCode::UNPROCESSABLE_ENTITY),
        (sheets("broken.xlsx"), StatusCode::UNPROCESSABLE_ENTITY),
        (sheets("t.csv"), StatusCode::UNPROCESSABLE_ENTITY),
        (sheets("nope.xlsx"), StatusCode::NOT_FOUND),
    ] {
        assert_eq!(app.get(&alice, &uri).await.0, expected, "{uri}");
    }
    assert_eq!(
        app.get(&bob, &sheets("book.xlsx")).await.0,
        StatusCode::NOT_FOUND
    );
    app.share::<Project>(project.id, Principal::User(bob.id), Role::Viewer)
        .await;
    assert_eq!(app.get(&bob, &sheets("book.xlsx")).await.0, StatusCode::OK);
}

/// Missing path 404, `..` stays inside the project, symlinks are refused and left out of archives.
#[cfg(unix)]
#[tokio::test]
async fn paths_stay_confined() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = project_with_files(&app, &alice).await;
    let root = app.state.config().projects_directory().join("p");
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret"), "secret").unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("link")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret"), root.join("file-link")).unwrap();
    let download = |path: &str| format!("/projects/download/{}?path={path}", project.id);

    assert_eq!(
        app.get_raw(Some(&alice), &download("nope")).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.get_raw(Some(&alice), &download("link/secret")).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.get_raw(Some(&alice), &download("file-link")).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.get_raw(Some(&alice), &download("../../../etc/passwd"))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (_, _, body) = app
        .get_raw(Some(&alice), &format!("/projects/download/{}", project.id))
        .await;
    let (files, _) = archive_entries(&body);
    assert!(files.iter().all(|(name, _)| !name.contains("link")));
}

/// The virtual reference folder inside a project is served from the reference data.
#[tokio::test]
async fn reference_folder_of_project_serves_reference_data() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = project_with_files(&app, &alice).await;
    std::fs::write(
        app.state.reference_directory().get().join("genome.fa"),
        "ACGT",
    )
    .unwrap();

    let (status, _, body) = app
        .get_raw(
            Some(&alice),
            &format!(
                "/projects/download/{}?path={}/genome.fa",
                project.id,
                macworp_core::paths::REFERENCE_PREFIX
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"ACGT");
}

/// A one-time token replaces the header once and only for downloads of its user's resources.
#[tokio::test]
async fn one_time_token_authenticates_a_single_download() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let bob = app.user("bob").await;
    let project = project_with_files(&app, &alice).await;
    let uri = |token: &str| {
        format!(
            "/projects/download/{}?path=a.txt&one-time-token={token}",
            project.id
        )
    };

    let token = app.one_time_token(&alice).await;
    let (status, _, body) = app.get_raw(None, &uri(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"alpha");
    // Used up
    assert_eq!(
        app.get_raw(None, &uri(&token)).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.get_raw(None, &uri("made-up")).await.0,
        StatusCode::UNAUTHORIZED
    );
    // Authorization still applies to the user the token was issued for
    let bobs = app.one_time_token(&bob).await;
    assert_eq!(
        app.get_raw(None, &uri(&bobs)).await.0,
        StatusCode::NOT_FOUND
    );
}

/// A token does not work on endpoints that do not opt in, and issuing needs a login.
#[tokio::test]
async fn one_time_token_is_limited_to_downloads() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let project = project_with_files(&app, &alice).await;

    let token = app.one_time_token(&alice).await;
    let (status, _) = app
        .send(
            None,
            http::Method::GET,
            &format!(
                "/projects/read-text/{}?path=a.txt&one-time-token={token}",
                project.id
            ),
            None,
        )
        .await;
    assert!(status == StatusCode::BAD_REQUEST || status == StatusCode::UNAUTHORIZED);
    let (status, _) = app
        .send(None, http::Method::POST, "/user/one-time-token", None)
        .await;
    assert!(status == StatusCode::BAD_REQUEST || status == StatusCode::UNAUTHORIZED);
}

/// Reference data downloads work for every user, as file and as folder.
#[tokio::test]
async fn reference_data_can_be_downloaded() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let reference = app.state.reference_directory().get();
    std::fs::create_dir_all(reference.join("hg38")).unwrap();
    std::fs::write(reference.join("hg38/genome.fa"), "ACGT").unwrap();

    let (status, _, body) = app
        .get_raw(Some(&alice), "/reference/download/1?path=hg38/genome.fa")
        .await;
    assert_eq!((status, body.as_slice()), (StatusCode::OK, &b"ACGT"[..]));

    let token = app.one_time_token(&alice).await;
    let (status, _, body) = app
        .get_raw(
            None,
            &format!("/reference/download/1?path=hg38&one-time-token={token}"),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (files, _) = archive_entries(&body);
    assert_eq!(files, [("hg38/genome.fa".to_string(), "ACGT".to_string())]);
    assert_eq!(
        app.get_raw(Some(&alice), "/reference/download/1?path=nope")
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}
