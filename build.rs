fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    embed_local_cloud_config();
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/icon.ico")
            .set("ProductName", "VS Calc")
            .set("FileDescription", "VS Calc");
        if let Err(e) = resource.compile() {
            println!("cargo:warning=executable icon not embedded: {e}");
        }
    }
}

/// Local builds read the cloud project from `.env.local`, which git ignores. The release workflow
/// sets the `VS_CALC_BUILTIN_*` variables instead, and those win.
fn embed_local_cloud_config() {
    println!("cargo:rerun-if-env-changed=VS_CALC_BUILTIN_SUPABASE_URL");
    println!("cargo:rerun-if-env-changed=VS_CALC_BUILTIN_SUPABASE_KEY");
    let path = std::path::Path::new(".env.local");
    if std::env::var_os("VS_CALC_BUILTIN_SUPABASE_URL").is_some() || !path.exists() {
        return;
    }
    println!("cargo:rerun-if-changed=.env.local");
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let value = |name: &str| {
        text.lines()
            .filter_map(|line| line.trim().split_once('='))
            .find(|(key, _)| key.trim() == name)
            .map(|(_, value)| value.trim().trim_matches(['"', '\'']).to_string())
            .filter(|value| !value.is_empty())
    };
    let (Some(url), Some(key)) = (value("VS_CALC_SUPABASE_URL"), value("VS_CALC_SUPABASE_KEY")) else {
        println!("cargo:warning=.env.local is incomplete: this build has no posts or accounts");
        return;
    };
    // The key ends up readable inside the executable, so only the public kind is accepted.
    assert!(
        key.starts_with("sb_publishable_"),
        "VS_CALC_SUPABASE_KEY in .env.local must be the publishable key (sb_publishable_...)"
    );
    println!("cargo:rustc-env=VS_CALC_BUILTIN_SUPABASE_URL={url}");
    println!("cargo:rustc-env=VS_CALC_BUILTIN_SUPABASE_KEY={key}");
}
