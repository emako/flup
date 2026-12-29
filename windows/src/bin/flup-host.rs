#![windows_subsystem = "windows"]
#[used]
#[unsafe(link_section = ".flup")]
static STUB: [u8; flup::pe::SECTION] = flup::pe::stub(b"FLUPBIN2");
fn main() {
    std::hint::black_box(&STUB);
    let code = if flup::runtime::quiet() {
        flup::runtime::entry()
    } else {
        xdialog::XDialogBuilder::new().run_i32(flup::runtime::entry)
    };
    std::process::exit(code);
}
