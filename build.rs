//! Gives the exe its icon, and the name Windows shows for it.
fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    winresource::WindowsResource::new()
        .set_icon("icon.ico")
        .set("FileDescription", "Deadlock FOV")
        .set("ProductName", "Deadlock FOV")
        .compile()
        .expect("couldn't add the icon to the exe");
}
