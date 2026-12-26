// SPDX-License-Identifier: GPL-3.0-or-later
fn main() {
    // Debug info lets the headless tests find elements (ElementHandle);
    // release builds leave it out.
    let debug = std::env::var("PROFILE").as_deref() == Ok("debug");
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent-dark".into())
        .with_debug_info(debug);
    slint_build::compile_with_config("ui/app.slint", config).expect("Slint build failed");
}
