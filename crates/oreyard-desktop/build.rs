//! Gives the Windows program its icon, and the details Windows shows about it.

fn main() {
    println!("cargo::rerun-if-changed=assets/windows/oreyard.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/windows/oreyard.ico")
            .set("ProductName", "Oreyard")
            // What the Task Manager and the firewall's question call it.
            .set("FileDescription", "Oreyard")
            .compile()
            .expect("the Windows icon goes into the program");
    }
}
