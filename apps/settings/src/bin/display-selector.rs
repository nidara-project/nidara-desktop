// SPDX-License-Identifier: GPL-3.0-or-later
fn main() {
    if let Err(error) = nidara_settings::display::selector::run() {
        eprintln!("DISPLAY_SELECTOR_ERROR {error}");
        std::process::exit(1);
    }
}
