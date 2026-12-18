#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use std::{env, fs, path::PathBuf};

    println!("cargo:rerun-if-changed=../../packaging/Mogu.ico");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let rc = out.join("mogu.rc");
    fs::copy("../../packaging/Mogu.ico", out.join("Mogu.ico")).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let numbers = concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ",",
        env!("CARGO_PKG_VERSION_MINOR"),
        ",",
        env!("CARGO_PKG_VERSION_PATCH")
    );
    // GPUI supplies the application manifest. Only add icon and version resources.
    fs::write(
        &rc,
        format!(
            r#"1 ICON "Mogu.ico"
1 VERSIONINFO
 FILEVERSION {numbers},0
 PRODUCTVERSION {numbers},0
 FILEOS 0x40004
 FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Mogu\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "ProductName", "Mogu\0"
   VALUE "ProductVersion", "{version}\0"
   VALUE "OriginalFilename", "mogu.exe\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#
        ),
    )
    .unwrap();
    embed_resource::compile_for(rc, ["mogu"], embed_resource::NONE)
        .manifest_required()
        .expect("could not compile Mogu resources");
}
