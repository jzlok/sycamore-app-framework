mod app;
mod dialogs;
mod log;
mod source;
mod tabs;

use app::App;

fn main() {
    console_error_panic_hook::set_once();
    sycamore::render(App);
}