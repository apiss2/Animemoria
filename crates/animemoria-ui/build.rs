fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/animemoria.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../../assets/animemoria.ico")
        .set("FileDescription", "Animemoria")
        .set("ProductName", "Animemoria")
        .compile()?;
    Ok(())
}
