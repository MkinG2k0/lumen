#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn configure_webview2_args() {
    let mut args = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default();
    for flag in ["--process-per-site", "--renderer-process-limit=2"] {
        if !args.split_whitespace().any(|existing| existing == flag) {
            if !args.is_empty() {
                args.push(' ');
            }
            args.push_str(flag);
        }
    }
    std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", args);
}

fn main() {
    if lumen_lib::maybe_run_guardian() {
        return;
    }
    configure_webview2_args();
    lumen_lib::run();
}
