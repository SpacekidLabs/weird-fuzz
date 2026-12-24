//! Dev only (`--features demo`): WEIRD FUZZ as a standalone app, for screenshots.
fn main() {
    nih_plug::nih_export_standalone::<weird_fuzz::WeirdFuzz>();
}
