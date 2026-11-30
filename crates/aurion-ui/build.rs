//! Builds the app: for Windows, embeds its icon as icon resource 1, which the window, the
//! taskbar and Alt+Tab take, and which Explorer shows for the executable.

/// Embeds `assets/aurion.ico` through `assets/aurion.rc` when building for Windows; on any
/// other platform it does nothing.
///
/// # Errors
///
/// The resource compiler's own words when it failed or could not be run.
fn main() -> Result<(), String> {
    println!("cargo:rerun-if-changed=assets/aurion.rc");
    println!("cargo:rerun-if-changed=assets/aurion.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    embed_resource::compile(
        "assets/aurion.rc",
        embed_resource::ParamsIncludeDirs(["assets"]),
    )
    .manifest_required()
    .map_err(|failed| format!("the app icon was not embedded: {failed}"))
}
