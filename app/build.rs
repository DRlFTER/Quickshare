fn main() {
    slint_build::compile_with_config(
        "ui/app.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent".into()),
    )
    .expect("Slint UI failed to compile");

    // The icon Explorer, the taskbar and the Start menu show for the .exe
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("icons/icon.ico");
    resource.set("ProductName", "Tidedrop");
    resource.set("FileDescription", "Tidedrop");
    if let Err(e) = resource.compile() {
        println!("cargo:warning=Couldn't embed the exe icon: {e}");
    }
}
