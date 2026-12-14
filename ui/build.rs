fn main() {
    // Elementnamen braucht nur der Klicktest (cargo test); sie kosten ein paar KB.
    let config = slint_build::CompilerConfiguration::new().with_debug_info(true);
    slint_build::compile_with_config("ui/windows.slint", config).expect("Oberfläche konnte nicht übersetzt werden");
}
