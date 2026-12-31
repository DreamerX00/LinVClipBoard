//! The IPC server: answers requests from the overlay UI and `clipctl`.

use crate::clipboard::Handle;
use crate::{config_snapshot, SharedClipboard, SharedConfig};
use shared::config::AppConfig;
use shared::db::Database;
use shared::ipc::{recv_message, send_message, Listener};
use shared::models::{ContentType, IpcRequest, IpcResponse};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

/// Everything a request handler needs.
#[derive(Clone)]
struct Context {
    db: Arc<Database>,
    config: SharedConfig,
    start_time: Instant,
    /// The process-wide clipboard handle. Long-lived: on X11 and Wayland
    /// pasted content only stays available while its owner lives.
    clipboard: SharedClipboard,
    cancel: CancellationToken,
}

pub async fn run(
    mut listener: Listener,
    db: Arc<Database>,
    config: SharedConfig,
    clipboard: SharedClipboard,
    start_time: Instant,
    cancel: CancellationToken,
) {
    let ctx = Context {
        db,
        config,
        start_time,
        clipboard,
        cancel: cancel.clone(),
    };
    let semaphore = Arc::new(Semaphore::new(16));

    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(mut stream) => {
                    let ctx = ctx.clone();
                    let semaphore = Arc::clone(&semaphore);
                    tokio::spawn(async move {
                        let Ok(_permit) = semaphore.acquire().await else { return };
                        let response = match recv_message::<_, IpcRequest>(&mut stream).await {
                            // Database and clipboard calls block, so they run
                            // off the async workers.
                            Ok(request) => tokio::task::spawn_blocking(move || handle_request(&ctx, request))
                                .await
                                .unwrap_or_else(|e| IpcResponse::Error {
                                    message: format!("Request handler crashed: {}", e),
                                }),
                            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                                // A client that connected and left without
                                // sending anything (liveness probe).
                                return;
                            }
                            Err(e) => IpcResponse::Error {
                                message: format!("Invalid request: {}", e),
                            },
                        };
                        match send_message(&mut stream, &response).await {
                            Ok(()) => shared::ipc::linger(&mut stream).await,
                            Err(e) => tracing::debug!("Failed to send response: {}", e),
                        }
                    });
                }
                Err(e) => {
                    tracing::error!("Accept error: {}", e);
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                }
            },
            _ = cancel.cancelled() => break,
        }
    }
    tracing::info!("IPC server stopped");
}

fn ok(message: impl Into<String>) -> IpcResponse {
    IpcResponse::Ok {
        message: message.into(),
    }
}

fn fail(what: &str, e: impl std::fmt::Display) -> IpcResponse {
    IpcResponse::Error {
        message: format!("{}: {}", what, e),
    }
}

/// Replace the item ID in single-item requests by the full ID it resolves
/// to, so `clipctl paste 3f2a91bc` works with the short IDs `clipctl list`
/// prints.
fn resolve_ids(db: &Database, request: IpcRequest) -> Result<IpcRequest, String> {
    let resolve = |id: String| db.resolve_id(&id).map_err(|e| e.to_string());
    Ok(match request {
        IpcRequest::Get { id } => IpcRequest::Get { id: resolve(id)? },
        IpcRequest::Delete { id } => IpcRequest::Delete { id: resolve(id)? },
        IpcRequest::TogglePin { id } => IpcRequest::TogglePin { id: resolve(id)? },
        IpcRequest::Paste { id } => IpcRequest::Paste { id: resolve(id)? },
        IpcRequest::AddTag { id, tag } => IpcRequest::AddTag {
            id: resolve(id)?,
            tag,
        },
        IpcRequest::RemoveTag { id, tag } => IpcRequest::RemoveTag {
            id: resolve(id)?,
            tag,
        },
        IpcRequest::UpdatePreviewText { id, preview_text } => IpcRequest::UpdatePreviewText {
            id: resolve(id)?,
            preview_text,
        },
        other => other,
    })
}

fn handle_request(ctx: &Context, request: IpcRequest) -> IpcResponse {
    let db = &ctx.db;
    let request = match resolve_ids(db, request) {
        Ok(request) => request,
        Err(message) => return IpcResponse::Error { message },
    };
    match request {
        IpcRequest::List { offset, limit } => match db.list(offset, limit) {
            Ok((items, total)) => IpcResponse::Items { items, total },
            Err(e) => fail("List failed", e),
        },
        IpcRequest::Search {
            query,
            limit,
            offset,
        } => match db.search(&query, limit, offset) {
            Ok((items, total)) => IpcResponse::Items { items, total },
            Err(e) => fail("Search failed", e),
        },
        IpcRequest::SearchRegex {
            pattern,
            limit,
            offset,
        } => match db.search_regex(&pattern, limit, offset) {
            Ok((items, total)) => IpcResponse::Items { items, total },
            Err(e) => fail("Regex search failed", e),
        },
        IpcRequest::Get { id } => match db.get(&id) {
            Ok(item) => IpcResponse::Item(item),
            Err(e) => fail("Get failed", e),
        },
        IpcRequest::Delete { id } => match db.delete(&id) {
            Ok(()) => ok(format!("Deleted item {}", id)),
            Err(e) => fail("Delete failed", e),
        },
        IpcRequest::BulkDelete { ids } => match db.bulk_delete(&ids) {
            Ok(count) => ok(format!("Deleted {} items", count)),
            Err(e) => fail("Bulk delete failed", e),
        },
        IpcRequest::BulkPin { ids, pinned } => match db.bulk_pin(&ids, pinned) {
            Ok(count) => ok(format!(
                "{} {} items",
                if pinned { "Pinned" } else { "Unpinned" },
                count
            )),
            Err(e) => fail("Bulk pin failed", e),
        },
        IpcRequest::TogglePin { id } => match db.toggle_pin(&id) {
            Ok(item) => IpcResponse::Item(item),
            Err(e) => fail("Toggle pin failed", e),
        },
        IpcRequest::Paste { id } => match paste(ctx, &id) {
            Ok(message) => ok(message),
            Err(e) => fail("Paste failed", e),
        },
        IpcRequest::SetText { text } => match with_clipboard(ctx, |clip| clip.set_text(&text)) {
            Ok(()) => ok("Copied to clipboard"),
            Err(e) => fail("Clipboard set failed", e),
        },
        IpcRequest::Clear => match db.clear_unpinned() {
            Ok(count) => ok(format!("Cleared {} items (pinned items kept)", count)),
            Err(e) => fail("Clear failed", e),
        },
        IpcRequest::Status => IpcResponse::Status {
            uptime_secs: ctx.start_time.elapsed().as_secs(),
            total_items: db.total_items().unwrap_or(0),
            db_size_bytes: db.db_size().unwrap_or(0),
            revision: db.revision().unwrap_or_default(),
        },
        IpcRequest::AddTag { id, tag } => match db.add_tag(&id, &tag) {
            Ok(item) => IpcResponse::Item(item),
            Err(e) => fail("Add tag failed", e),
        },
        IpcRequest::RemoveTag { id, tag } => match db.remove_tag(&id, &tag) {
            Ok(item) => IpcResponse::Item(item),
            Err(e) => fail("Remove tag failed", e),
        },
        IpcRequest::GetConfig => IpcResponse::Config(config_snapshot(&ctx.config)),
        IpcRequest::SaveConfig { config: new_config } => save_config(ctx, *new_config),
        IpcRequest::ListSnippets { folder } => match db.list_snippets(folder.as_deref()) {
            Ok(snippets) => IpcResponse::Snippets(snippets),
            Err(e) => fail("List snippets failed", e),
        },
        IpcRequest::SearchSnippets { query } => match db.search_snippets(&query) {
            Ok(snippets) => IpcResponse::Snippets(snippets),
            Err(e) => fail("Search snippets failed", e),
        },
        IpcRequest::GetSnippet { id } => match db.get_snippet(&id) {
            Ok(snippet) => IpcResponse::Snippet(snippet),
            Err(e) => fail("Get snippet failed", e),
        },
        IpcRequest::CreateSnippet {
            name,
            content,
            folder,
            abbreviation,
            variables,
        } => {
            let snippet =
                shared::models::Snippet::new(name, content, folder, abbreviation, variables);
            match db.create_snippet(&snippet) {
                Ok(()) => IpcResponse::Snippet(snippet),
                Err(e) => fail("Create snippet failed", e),
            }
        }
        IpcRequest::UpdateSnippet {
            id,
            name,
            content,
            folder,
            abbreviation,
            variables,
        } => match db.update_snippet(&id, &name, &content, &folder, &abbreviation, &variables) {
            Ok(snippet) => IpcResponse::Snippet(snippet),
            Err(e) => fail("Update snippet failed", e),
        },
        IpcRequest::DeleteSnippet { id } => match db.delete_snippet(&id) {
            Ok(()) => ok("Snippet deleted"),
            Err(e) => fail("Delete snippet failed", e),
        },
        IpcRequest::UpdatePreviewText { id, preview_text } => {
            match db.update_preview_text(&id, &preview_text) {
                Ok(item) => IpcResponse::Item(item),
                Err(e) => fail("Update preview text failed", e),
            }
        }
        IpcRequest::UseSnippet { id, variables } => match db.get_snippet(&id) {
            Ok(snippet) => {
                let rendered = shared::models::render_template(&snippet.content, &variables);
                match with_clipboard(ctx, |clip| clip.set_text(&rendered)) {
                    Ok(()) => {
                        let _ = db.increment_snippet_use(&id);
                        ok(rendered)
                    }
                    Err(e) => fail("Clipboard set failed", e),
                }
            }
            Err(e) => fail("Snippet not found", e),
        },
        IpcRequest::Shutdown => {
            ctx.cancel.cancel();
            ok("Shutting down")
        }
    }
}

/// Run `f` with the paste clipboard. A failure drops the connection so the
/// next request reconnects (the display server may have restarted).
fn with_clipboard<T>(
    ctx: &Context,
    f: impl FnOnce(&mut Handle) -> Result<T, String>,
) -> Result<T, String> {
    let mut clip = ctx.clipboard.lock().unwrap_or_else(|e| e.into_inner());
    let result = f(&mut clip);
    if result.is_err() {
        clip.reset();
    }
    result
}

/// Put history item `id` back on the clipboard in its original format.
fn paste(ctx: &Context, id: &str) -> Result<String, String> {
    let item = ctx.db.get(id).map_err(|e| e.to_string())?;
    with_clipboard(ctx, |clip| match item.content_type {
        ContentType::Html => {
            let plain = html2text::from_read(item.content.as_bytes(), usize::MAX / 4)
                .unwrap_or_default()
                .trim_end()
                .to_string();
            clip.set_html(&item.content, &plain)
                .or_else(|_| clip.set_text(&plain))?;
            Ok("Copied HTML to clipboard".to_string())
        }
        ContentType::Files => {
            let paths: Vec<String> = serde_json::from_str(&item.content).unwrap_or_default();
            if paths.is_empty() {
                return Err("The file list is empty".to_string());
            }
            clip.set_files(&paths)
                .or_else(|_| clip.set_text(&paths.join("\n")))?;
            Ok("Copied files to clipboard".to_string())
        }
        ContentType::PlainText | ContentType::RichText | ContentType::Uri => {
            clip.set_text(&item.content)?;
            Ok("Copied to clipboard".to_string())
        }
        ContentType::Image => {
            let path = std::path::Path::new(&item.content);
            if !path.exists() {
                return Err(format!("Image file not found: {}", item.content));
            }
            clip.set_image_file(path)?;
            Ok("Copied image to clipboard".to_string())
        }
    })
}

/// Validate, persist and apply a new configuration.
fn save_config(ctx: &Context, mut new_config: AppConfig) -> IpcResponse {
    new_config.daemon.poll_interval_ms = new_config.daemon.poll_interval_ms.clamp(50, 5_000);
    new_config.ui.zoom = new_config.ui.zoom.clamp(50, 200);
    new_config.ui.tray_items = new_config.ui.tray_items.clamp(3, 15);
    new_config.ui.config_version = shared::config::CONFIG_VERSION;
    if new_config.ui.shortcut.trim().is_empty() {
        new_config.ui.shortcut = shared::config::default_shortcut();
    }

    if let Err(e) = new_config.save() {
        return fail("Failed to write config", e);
    }
    *ctx.config.write().unwrap_or_else(|e| e.into_inner()) = new_config;
    ok("Config saved")
}
