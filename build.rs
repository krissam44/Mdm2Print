fn main() {
    // Icône et informations de version intégrées à md2print.exe.
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=packaging/md2print.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/md2print.ico");
        res.set("FileDescription", "md2print - Markdown vers HTML / PDF");
        res.set("ProductName", "md2print");
        res.set("LegalCopyright", "Copyright Via-Software");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône non intégrée : {e}");
        }
    }
}
